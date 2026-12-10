//! One account's connection to Steam.

use crate::network::Network;
use crate::stats::GameStats;
use crate::web::Web;
use crate::{Error, Result, auth};
use futures_util::future::ready;
use futures_util::stream::{self, BoxStream, StreamExt};
use std::collections::BTreeMap;
use std::time::Duration;
use steam_vent::connection::UnAuthenticatedConnection;
use steam_vent::{Connection, ConnectionTrait, NetMessage, ReadonlyConnection};
use steam_vent_proto::enums_clientserver::EMsg;
use steam_vent_proto::steammessages_auth_steamclient::CAuthentication_AccessToken_GenerateForApp_Request;
use steam_vent_proto::steammessages_clientserver::{
    CMsgClientGamesPlayed, CMsgClientIsLimitedAccount, CMsgClientLicenseList, CMsgClientWalletInfoUpdate,
    cmsg_client_games_played::GamePlayed,
};
use steam_vent_proto::steammessages_clientserver_2::{
    CMsgClientFSGetFriendsSteamLevels, CMsgClientFSGetFriendsSteamLevelsResponse, CMsgClientPlayingSessionState,
};
use steam_vent_proto::steammessages_clientserver_appinfo::{
    CMsgClientPICSProductInfoRequest, CMsgClientPICSProductInfoResponse, cmsg_client_picsproduct_info_request::PackageInfo,
};
use steam_vent_proto::steammessages_clientserver_friends::{
    CMsgClientChangeStatus, CMsgClientFriendsList, CMsgClientPersonaState, CMsgClientRequestFriendData,
};
use steam_vent_proto::steammessages_clientserver_login::{CMsgClientAccountInfo, CMsgClientLogOff, CMsgClientLoggedOff};
use steam_vent_proto::steammessages_clientserver_userstats::*;

/// Steam counts the time of at most this many games at once.
pub const MAX_GAMES: usize = 32;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Persona {
    #[default]
    Online = 1,
    Away = 3,
    Invisible = 7,
}

/// What Steam tells without being asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Happened {
    LoggedOff(i32),
    Closed,
    /// Another session of the account plays (`true`: ours has to wait), and which game.
    PlayingElsewhere(bool, u32),
    Wallet(i32),
    Limited(bool),
    /// Friends and groups with their relationship; `true`: only the changes.
    Friends(bool, Vec<(u64, u32)>),
    /// The account's own state and game, as others get it.
    Own {
        state: u32,
        game: u64,
    },
    /// The packages of the account: number, when it was got (Unix seconds), its access token
    Licenses(Vec<(u32, u32, u64)>),
}

/// The name, picture and level of an account.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Profile {
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub level: Option<u32>,
}

pub struct Client {
    connection: Connection,
    network: Network,
    refresh_token: String,
    pub steam_id: u64,
    pub persona_name: String,
    pub country: String,
    pub authed_computers: Option<i32>,
}

fn told<M: NetMessage + 'static>(
    from: &UnAuthenticatedConnection,
    what: impl Fn(M) -> Option<Happened> + Send + 'static,
) -> BoxStream<'static, Happened> {
    from.on::<M>().filter_map(move |m| ready(m.ok().and_then(&what))).boxed()
}

impl Client {
    /// Connects and logs on with the token of an earlier sign-in. The messages Steam sends from then on come in the second part, with
    /// `Happened::Closed` as the last one.
    pub async fn log_on(network: &Network, refresh_token: &str) -> Result<(Self, BoxStream<'static, Happened>)> {
        let steam_id = auth::steam_id_of(refresh_token)?;
        let waiting = network.connect().await?;
        // Steam sends most of these right after the logon: listen before it
        let events = [
            told(&waiting, |m: CMsgClientLoggedOff| Some(Happened::LoggedOff(m.eresult()))),
            told(&waiting, |m: CMsgClientPlayingSessionState| Some(Happened::PlayingElsewhere(m.playing_blocked(), m.playing_app()))),
            told(&waiting, |m: CMsgClientWalletInfoUpdate| m.has_wallet().then(|| Happened::Wallet(m.currency()))),
            told(&waiting, |m: CMsgClientIsLimitedAccount| Some(Happened::Limited(m.bis_limited_account()))),
            told(&waiting, |m: CMsgClientFriendsList| {
                let all = m.friends.iter().map(|f| (f.ulfriendid(), f.efriendrelationship())).collect();
                Some(Happened::Friends(m.bincremental(), all))
            }),
            told(&waiting, move |m: CMsgClientPersonaState| {
                let own = m.friends.iter().find(|f| f.friendid() == steam_id && f.persona_state.is_some())?;
                Some(Happened::Own { state: own.persona_state(), game: own.gameid() })
            }),
            told(&waiting, |m: CMsgClientLicenseList| {
                Some(Happened::Licenses(m.licenses.iter().map(|l| (l.package_id(), l.time_created(), l.access_token())).collect()))
            }),
        ];
        let info = waiting.one::<CMsgClientAccountInfo>();
        // no account name: the token says which account it is
        let connection = waiting.access("", refresh_token).await?;
        let info = tokio::time::timeout(Duration::from_secs(10), info).await.ok().and_then(Result::ok).unwrap_or_default();
        // a moment later, so that the reason Steam gave is read first
        let closed = connection.closed();
        let closed = stream::once(async move {
            closed.await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            Happened::Closed
        });
        let client = Client {
            connection,
            network: network.clone(),
            refresh_token: refresh_token.to_owned(),
            steam_id,
            persona_name: info.persona_name().to_owned(),
            country: info.ip_country().to_owned(),
            authed_computers: info.count_authed_computers,
        };
        Ok((client, stream::select(stream::select_all(events), closed).boxed()))
    }

    pub async fn log_off(&self) -> Result<()> {
        Ok(self.connection.send(CMsgClientLogOff::new()).await?)
    }

    /// What friends see. Until it is sent, a game counts time but nobody sees it being played.
    pub async fn set_persona(&self, persona: Persona) -> Result<()> {
        let mut message = CMsgClientChangeStatus::new();
        message.set_persona_state(persona as u32);
        Ok(self.connection.send(message).await?)
    }

    /// The games shown as being played, replacing the earlier ones. An empty list stops all.
    pub async fn play(&self, app_ids: &[u32]) -> Result<()> {
        let mut message = CMsgClientGamesPlayed::new();
        message.games_played = app_ids
            .iter()
            .take(MAX_GAMES)
            .map(|id| {
                let mut game = GamePlayed::new();
                game.set_game_id(u64::from(*id));
                game
            })
            .collect();
        Ok(self.connection.send_with_kind(message, EMsg::k_EMsgClientGamesPlayedWithDataBlob).await?)
    }

    /// A fresh session for the community and store pages.
    pub async fn web(&self) -> Result<Web> {
        let mut request = CAuthentication_AccessToken_GenerateForApp_Request::new();
        request.set_refresh_token(self.refresh_token.clone());
        request.set_steamid(self.steam_id);
        let answer = self.connection.service_method(request).await?;
        Ok(Web::new(self.network.http().clone(), self.steam_id, answer.access_token().to_owned()))
    }

    /// A part Steam does not answer is left out.
    pub async fn profile(&self) -> Profile {
        let (person, level) = tokio::join!(self.person(), self.level());
        let (name, avatar) = person.unwrap_or_default();
        let name = name.unwrap_or_else(|| self.persona_name.clone());
        Profile { name: Some(name).filter(|n| !n.is_empty()), avatar, level: level.ok().flatten() }
    }

    async fn person(&self) -> Option<(Option<String>, Option<String>)> {
        // status, name, presence and the rest of what a friends list shows
        const ALL: u32 = 0x7fff;
        let mut answers = Box::pin(self.connection.on::<CMsgClientPersonaState>());
        let mut request = CMsgClientRequestFriendData::new();
        request.set_persona_state_requested(ALL);
        request.friends = vec![self.steam_id];
        self.connection.send(request).await.ok()?;
        let found = async {
            while let Some(answer) = answers.next().await {
                let people = answer.ok().map(|a| a.friends).unwrap_or_default();
                if let Some(me) = people.into_iter().find(|f| f.friendid() == self.steam_id && f.player_name.is_some()) {
                    return Some((me.player_name.clone(), me.avatar_hash.as_deref().map(avatar_url)));
                }
            }
            None
        };
        tokio::time::timeout(Duration::from_secs(10), found).await.ok()?
    }

    async fn level(&self) -> Result<Option<u32>> {
        // the lower half of the number is the account
        let account = self.steam_id as u32;
        let mut request = CMsgClientFSGetFriendsSteamLevels::new();
        request.accountids = vec![account];
        let answer: CMsgClientFSGetFriendsSteamLevelsResponse = self.connection.job(request).await?;
        Ok(answer.friends.iter().find(|f| f.accountid() == account).map(|f| f.level()))
    }

    /// The achievements of a game and their state. `None` when it has none.
    pub async fn game_stats(&self, app_id: u32) -> Result<Option<GameStats>> {
        let mut request = CMsgClientGetUserStats::new();
        request.set_game_id(u64::from(app_id));
        request.set_crc_stats(0);
        request.set_schema_local_version(0);
        request.set_steam_id_for_user(self.steam_id);
        let answer: CMsgClientGetUserStatsResponse = self.connection.job(request).await?;
        Ok(GameStats::from_response(app_id, &answer))
    }

    /// The apps of these packages (number, access token).
    pub async fn package_apps(&self, packages: &[(u32, u64)]) -> Result<Vec<u32>> {
        let mut request = CMsgClientPICSProductInfoRequest::new();
        request.packages = packages
            .iter()
            .map(|(id, token)| {
                let mut p = PackageInfo::new();
                p.set_packageid(*id);
                p.set_access_token(*token);
                p
            })
            .collect();
        request.set_meta_data_only(false);
        let mut answers = Box::pin(self.connection.job_multi::<_, CMsgClientPICSProductInfoResponse>(request));
        let mut apps = Vec::new();
        while let Some(answer) = answers.next().await {
            apps.extend(answer?.packages.iter().flat_map(|p| crate::library::package_apps(p.buffer())));
        }
        Ok(apps)
    }

    /// Writes statistics and keeps `stats` in step with what Steam now holds.
    pub async fn store_stats(&self, stats: &mut GameStats, values: BTreeMap<u32, u32>) -> Result<()> {
        if values.is_empty() {
            return Ok(());
        }
        let mut request = CMsgClientStoreUserStats2::new();
        request.set_game_id(u64::from(stats.app_id));
        request.set_settor_steam_id(self.steam_id);
        request.set_settee_steam_id(self.steam_id);
        request.set_crc_stats(stats.crc);
        request.set_explicit_reset(false);
        request.stats = values
            .iter()
            .map(|(id, value)| {
                let mut s = cmsg_client_store_user_stats2::Stats::new();
                s.set_stat_id(*id);
                s.set_stat_value(*value);
                s
            })
            .collect();
        let answer: CMsgClientStoreUserStatsResponse = self.connection.job(request).await?;
        if answer.eresult() != 1 {
            return Err(Error::Steam(answer.eresult()));
        }
        stats.values.extend(values);
        // the next write has to carry this one, or Steam refuses it with EResult 8
        stats.crc = answer.crc_stats();
        Ok(())
    }
}

fn avatar_url(hash: &[u8]) -> String {
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    // no picture chosen: Steam's question mark
    let hash = if hash.bytes().all(|b| b == b'0') { "fef49e7fa7e1997310d705b2a6158ff8dc1cdfeb" } else { &hash };
    format!("https://steamcdn-a.akamaihd.net/steamcommunity/public/images/avatars/{}/{hash}_full.jpg", &hash[..2])
}

#[cfg(test)]
mod tests {
    #[test]
    fn avatars() {
        assert!(super::avatar_url(&[0xab; 20]).ends_with(&format!("/avatars/ab/{}_full.jpg", "ab".repeat(20))));
        assert!(super::avatar_url(&[0; 20]).ends_with("/fe/fef49e7fa7e1997310d705b2a6158ff8dc1cdfeb_full.jpg"));
        assert!(super::avatar_url(&[]).contains("/fe/"));
    }
}
