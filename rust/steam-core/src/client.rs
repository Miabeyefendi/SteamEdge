//! One account's connection to Steam.

use crate::network::Network;
use crate::stats::GameStats;
use crate::web::Web;
use crate::{Error, Result, auth};
use futures_util::future::ready;
use futures_util::stream::{self, BoxStream, StreamExt};
use std::collections::{BTreeMap, HashMap, HashSet};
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
    CMsgClientPurchaseResponse, CMsgClientRegisterKey, CMsgClientRequestFreeLicense, CMsgClientRequestFreeLicenseResponse,
};
use steam_vent_proto::steammessages_clientserver_appinfo::{
    CMsgClientPICSProductInfoRequest, CMsgClientPICSProductInfoResponse, cmsg_client_picsproduct_info_request::PackageInfo,
};
use steam_vent_proto::steammessages_clientserver_friends::{
    CMsgClientChangeStatus, CMsgClientFriendsList, CMsgClientPersonaState, CMsgClientRequestFriendData,
};
use steam_vent_proto::steammessages_clientserver_login::{CMsgClientAccountInfo, CMsgClientLogOff, CMsgClientLoggedOff};
use steam_vent_proto::steammessages_clientserver_userstats::*;
use steam_vent_proto::steammessages_friendmessages_steamclient::{
    CFriendMessages_AckMessage_Notification, CFriendMessages_GetRecentMessages_Request, CFriendMessages_IncomingMessage_Notification,
    CFriendMessages_SendMessage_Request, CFriendsMessages_GetActiveMessageSessions_Request,
};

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
    /// Friends' states and games as Steam tells them when they change
    Presence(Vec<(u64, u32, Option<String>)>),
    /// The packages of the account: number, when it was got (Unix seconds), its access token
    Licenses(Vec<(u32, u32, u64)>),
    /// A friend wrote to the account (not an echo of what it sent itself, not "typing")
    Message {
        from: u64,
        text: String,
    },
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
            // The states of the friends come only in these: an answer to a request for a person leaves the state out (steam-user keeps them the same way)
            told(&waiting, |m: CMsgClientPersonaState| {
                let seen: Vec<_> = m
                    .friends
                    .iter()
                    .filter(|f| f.persona_state.is_some())
                    .map(|f| (f.friendid(), f.persona_state(), f.game_name.clone().filter(|g| !g.is_empty())))
                    .collect();
                (!seen.is_empty()).then_some(Happened::Presence(seen))
            }),
            told(&waiting, |m: CMsgClientLicenseList| {
                Some(Happened::Licenses(m.licenses.iter().map(|l| (l.package_id(), l.time_created(), l.access_token())).collect()))
            }),
        ];
        let messages = waiting
            .on_notification::<CFriendMessages_IncomingMessage_Notification>()
            .filter_map(|m| {
                let said = m.ok().filter(|m| m.chat_entry_type() == 1 && !m.local_echo()).map(|m| {
                    let text = m.message_no_bbcode.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| m.message().to_owned());
                    Happened::Message { from: m.steamid_friend(), text }
                });
                ready(said)
            })
            .boxed();
        let events: Vec<BoxStream<'static, Happened>> = events.into_iter().chain([messages]).collect();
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
        Ok(Web::new(self.network.http().clone(), self.network.still().clone(), self.steam_id, answer.access_token().to_owned()))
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

    /// Redeems a product key. Every answer Steam gives comes back, the refusals too (their reason is `detail`, an EPurchaseResultDetail); only a
    /// missing answer is an error, so the caller keeps the key in its queue instead of marking it used.
    pub async fn redeem_key(&self, key: &str) -> Result<Redeemed> {
        let mut request = CMsgClientRegisterKey::new();
        request.set_key(key.to_owned());
        let answer: CMsgClientPurchaseResponse = self.connection.job(request).await?;
        Ok(Redeemed {
            ok: answer.eresult() == 1,
            detail: answer.purchase_result_details(),
            packages: receipt_packages(answer.purchase_receipt_info()),
            granted: false,
        })
    }

    /// Asks for the free license of an app (the "Add to account" button of a free game). `granted` is false when Steam answered without giving
    /// anything: the account has it already or the app is not free.
    pub async fn claim_free_app(&self, app_id: u32) -> Result<Redeemed> {
        let mut request = CMsgClientRequestFreeLicense::new();
        request.appids = vec![app_id];
        let answer: CMsgClientRequestFreeLicenseResponse =
            tokio::time::timeout(Duration::from_secs(30), self.connection.job(request)).await.map_err(|_| Error::Deadline)??;
        let code = answer.eresult() as i32;
        if code != 1 {
            return Ok(Redeemed { ok: false, detail: code, packages: Vec::new(), granted: false });
        }
        let granted = !answer.granted_appids.is_empty() || !answer.granted_packageids.is_empty();
        Ok(Redeemed { ok: true, detail: code, packages: answer.granted_packageids.iter().map(u32::to_string).collect(), granted })
    }

    /// Name, picture, state and game of these accounts, as a friends list shows them; one that does not answer in time is left out.
    pub async fn people(&self, ids: &[u64]) -> HashMap<u64, Person> {
        const ALL: u32 = 0x7fff;
        let mut out = HashMap::new();
        // Steam answers every person in a message of its own, and steam-vent keeps 16 messages of a kind for a listener: with more in one
        // request the rest were dropped (a lagged stream) and the whole list came without names or states
        for group in ids.chunks(10) {
            let mut answers = Box::pin(self.connection.on::<CMsgClientPersonaState>());
            let mut request = CMsgClientRequestFriendData::new();
            request.set_persona_state_requested(ALL);
            request.friends = group.to_vec();
            if self.connection.send(request).await.is_err() {
                continue;
            }
            let wanted: HashSet<u64> = group.iter().copied().collect();
            let found = async {
                while let Some(answer) = answers.next().await {
                    for f in answer.map(|a| a.friends).unwrap_or_default() {
                        // the state is mostly left out here; the engine fills it in from what Steam pushed
                        if wanted.contains(&f.friendid()) && (f.persona_state.is_some() || f.player_name.is_some()) {
                            let person = Person {
                                name: f.player_name.clone().filter(|n| !n.is_empty()),
                                avatar: f.avatar_hash.as_deref().map(|h| avatar_url(h).replace("_full.jpg", "_medium.jpg")),
                                state: f.persona_state,
                                game: f.game_name.clone().filter(|g| !g.is_empty()),
                            };
                            out.insert(f.friendid(), person);
                        }
                    }
                    if wanted.iter().all(|id| out.contains_key(id)) {
                        break;
                    }
                }
            };
            let _ = tokio::time::timeout(Duration::from_secs(10), found).await;
        }
        out
    }

    /// The recent conversations: who, the last message (Unix seconds), how many unread.
    pub async fn message_sessions(&self) -> Result<Vec<(u64, u32, u32)>> {
        let answer = self.connection.service_method(CFriendsMessages_GetActiveMessageSessions_Request::new()).await?;
        Ok(answer
            .message_sessions
            .iter()
            .filter(|s| s.accountid_friend() != 0)
            .map(|s| (INDIVIDUAL + u64::from(s.accountid_friend()), s.last_message(), s.unread_message_count()))
            .collect())
    }

    /// A conversation with one friend, newest first as Steam gives it: (sender, Unix seconds, text), and whether there is more.
    pub async fn recent_messages(&self, friend: u64, count: u32) -> Result<(Vec<(u64, u32, String)>, bool)> {
        let mut request = CFriendMessages_GetRecentMessages_Request::new();
        request.set_steamid1(self.steam_id);
        request.set_steamid2(friend);
        request.set_count(count);
        request.set_most_recent_conversation(false);
        request.set_bbcode_format(true);
        let answer = self.connection.service_method(request).await?;
        let list = answer.messages.iter().map(|m| (INDIVIDUAL + u64::from(m.accountid()), m.timestamp(), m.message().to_owned())).collect();
        Ok((list, answer.more_available()))
    }

    /// A message to a friend; `typing` sends the "is typing" sign instead.
    pub async fn send_message(&self, friend: u64, text: &str, typing: bool) -> Result<()> {
        let mut request = CFriendMessages_SendMessage_Request::new();
        request.set_steamid(friend);
        request.set_chat_entry_type(if typing { 2 } else { 1 });
        request.set_message(text.to_owned());
        request.set_contains_bbcode(true);
        self.connection.service_method(request).await?;
        Ok(())
    }

    /// Marks a conversation read, so Steam does not notify about it again elsewhere.
    pub async fn ack_messages(&self, friend: u64, unix_seconds: u32) -> Result<()> {
        let mut note = CFriendMessages_AckMessage_Notification::new();
        note.set_steamid_partner(friend);
        note.set_timestamp(unix_seconds);
        Ok(self.connection.send_notification(note).await?)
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

/// The base of an individual account's 64-bit number: the account number is added to it.
pub const INDIVIDUAL: u64 = 76_561_197_960_265_728;

/// A friend as the friends list shows them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Person {
    pub name: Option<String>,
    pub avatar: Option<String>,
    /// 0 offline, 1 online, the others busy, away and the rest; `None` when the answer did not say
    pub state: Option<u32>,
    pub game: Option<String>,
}

/// What Steam said to a key or a free license.
#[derive(Debug, Clone, PartialEq)]
pub struct Redeemed {
    pub ok: bool,
    pub detail: i32,
    /// the names of the packages in the receipt, in the order of their numbers
    pub packages: Vec<String>,
    pub granted: bool,
}

// The receipt is binary KeyValues: MessageObject > lineitems > { PackageID, ItemDescription }
fn receipt_packages(receipt: &[u8]) -> Vec<String> {
    if receipt.is_empty() {
        return Vec::new();
    }
    let root = crate::keyvalues::parse(receipt);
    let message = root.get("MessageObject").unwrap_or(&root);
    let mut found: BTreeMap<i64, String> = BTreeMap::new();
    for (_, item) in message.get("lineitems").map(|l| l.entries()).unwrap_or_default() {
        let id = ["PackageID", "packageID", "packageid"].iter().find_map(|k| item.get(k)?.int());
        if let Some(id) = id {
            found.insert(id, item.get("ItemDescription").and_then(|d| d.text()).unwrap_or_default());
        }
    }
    found.into_values().collect()
}

#[cfg(test)]
mod receipt_tests {
    use super::*;

    #[test]
    fn packages_of_a_receipt() {
        // binary KeyValues: 0 object, 1 text, 2 int32, 8 end
        let mut kv = Vec::new();
        let open = |kv: &mut Vec<u8>, kind: u8, name: &str| {
            kv.push(kind);
            kv.extend(name.as_bytes());
            kv.push(0);
        };
        open(&mut kv, 0, "MessageObject");
        open(&mut kv, 0, "lineitems");
        for (n, id, text) in [("0", 300u32, "Second"), ("1", 12, "First")] {
            open(&mut kv, 0, n);
            open(&mut kv, 2, "PackageID");
            kv.extend(id.to_le_bytes());
            open(&mut kv, 1, "ItemDescription");
            kv.extend(text.as_bytes());
            kv.push(0);
            kv.push(8);
        }
        kv.extend([8, 8, 8]);
        assert_eq!(receipt_packages(&kv), ["First", "Second"]);
        assert!(receipt_packages(&[]).is_empty());
    }
}
