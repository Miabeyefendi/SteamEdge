//! One account's connection to Steam.

use crate::auth;
use crate::stats::GameStats;
use crate::{Error, Result};
use futures_util::{Stream, StreamExt};
use std::collections::BTreeMap;
use steam_vent::connection::UnAuthenticatedConnection;
use steam_vent::{Connection, ConnectionTrait, ReadonlyConnection, ServerList};
use steam_vent_proto::enums_clientserver::EMsg;
use steam_vent_proto::steammessages_auth_steamclient::CAuthentication_AccessToken_GenerateForApp_Request;
use steam_vent_proto::steammessages_clientserver::{CMsgClientGamesPlayed, cmsg_client_games_played::GamePlayed};
use steam_vent_proto::steammessages_clientserver_2::CMsgClientPlayingSessionState;
use steam_vent_proto::steammessages_clientserver_friends::CMsgClientChangeStatus;
use steam_vent_proto::steammessages_clientserver_login::CMsgClientAccountInfo;
use steam_vent_proto::steammessages_clientserver_userstats::*;

/// Steam counts the time of at most this many games at once.
pub const MAX_GAMES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Persona {
    Online = 1,
    Away = 3,
    Invisible = 7,
}

pub struct Client {
    connection: Connection,
    refresh_token: String,
    pub steam_id: u64,
    pub persona_name: String,
}

impl Client {
    /// Connects and logs on with the name and token of an earlier sign-in. Steam refuses an empty name (InvalidName).
    pub async fn log_on(account_name: &str, refresh_token: &str) -> Result<Self> {
        let steam_id = auth::steam_id_of(refresh_token)?;
        let servers = ServerList::discover().await?;
        let waiting = UnAuthenticatedConnection::connect(&servers).await?;
        // Steam sends this right after the logon: listen before it
        let info = waiting.one::<CMsgClientAccountInfo>();
        let connection = waiting.access(account_name, refresh_token).await?;
        let info = tokio::time::timeout(std::time::Duration::from_secs(10), info).await;
        let persona_name = match info {
            Ok(Ok(info)) => info.persona_name().to_owned(),
            _ => String::new(),
        };
        Ok(Client { connection, refresh_token: refresh_token.to_owned(), steam_id, persona_name })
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

    /// Whether another session of the account is playing (`true`: ours has to wait), and which game.
    pub fn playing_elsewhere(&self) -> impl Stream<Item = (bool, u32)> + 'static {
        ConnectionTrait::on::<CMsgClientPlayingSessionState>(&self.connection)
            .filter_map(|m| async move { m.ok().map(|m| (m.playing_blocked(), m.playing_app())) })
    }

    /// Fresh cookies for the community and store pages.
    pub async fn web_cookies(&self) -> Result<[String; 2]> {
        let mut request = CAuthentication_AccessToken_GenerateForApp_Request::new();
        request.set_refresh_token(self.refresh_token.clone());
        request.set_steamid(self.steam_id);
        let answer = self.connection.service_method(request).await?;
        Ok(auth::web_cookies(self.steam_id, answer.access_token()))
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
