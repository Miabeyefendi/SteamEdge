//! One account's session, kept alive: the first logon, what breaks it, the way back, and what it shows as being played.
//!
//! A single task owns the connection. Everything the app wants is noted in `State` and sent by that task, so a game, a visibility and a
//! reconnect can never cross each other.

use crate::achievements::{self, List, NO_SCHEMA, PROTECTED};
use crate::client::{Client, Happened, MAX_GAMES, Persona, Profile};
use crate::library::{self, Badges, Owned};
use crate::network::Network;
use crate::stats::GameStats;
use crate::web::{Web, currency_name, xml_text};
use crate::{Error, Result};
use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

const FIRST_LIMIT: Duration = Duration::from_secs(25);
/// An attempt that has not logged on by then is thrown away.
const ATTEMPT_LIMIT: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// After the quick attempts the settings allow: one every five minutes, never given up.
const SLOW_WAIT: Duration = Duration::from_secs(300);
/// While it waits: how often it looks whether Steam answers again.
const PROBE: Duration = Duration::from_secs(15);
const PULSE: Duration = Duration::from_secs(60);
/// How long a session that was told nothing about the other device waits before it tries its games again.
const PLAYING_WAIT: Duration = Duration::from_secs(120);
/// The access token of the web pages lasts a day.
// the schema does not change and the values are kept in step with our own writes
const STATS_LIFE: Duration = Duration::from_secs(300);
const WEB_LIFE: Duration = Duration::from_secs(12 * 3600);

const LOGGED_IN_ELSEWHERE: i32 = 6;
// InvalidPassword, AccessDenied, Revoked, Expired: only a new sign-in helps
const TOKEN_DEAD: [i32; 4] = [5, 15, 26, 27];
// LogonSessionReplaced: two programs would throw each other out in turn
const REPLACED: i32 = 34;

pub fn token_dead(eresult: Option<i32>) -> bool {
    eresult.is_some_and(|e| TOKEN_DEAD.contains(&e))
}

fn permanent(eresult: Option<i32>) -> bool {
    token_dead(eresult) || eresult == Some(REPLACED)
}

/// The jobs that open games, most important first: when more than 32 are wanted, the later ones wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    /// A game opened only while an achievement of it is written: some games take a write only while they look played.
    Writing,
    Realistic,
    Card,
    Hours,
    Sequential,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Connected { first: bool, games: usize },
    Dropped { cause: String, eresult: Option<i32> },
    Waiting { attempt: u32, wait: Duration, slow: bool, last_failure: Option<String> },
    Trying { attempt: u32, limit: Duration },
    Abandoned { permanent: bool, attempts: u32, cause: String, eresult: Option<i32> },
}

/// What the app is told.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Status(Status),
    /// A game of the account is open on another device; ours wait until it ends.
    Playing {
        blocked: bool,
        app_id: Option<u32>,
    },
    /// A change worth a line in the event log. Never a token, a password or an address.
    Note(&'static str, String),
    /// A friend wrote; `replied`: the automatic reply went out to them.
    Message {
        from: u64,
        persona: Option<String>,
        text: String,
        replied: bool,
    },
}

/// What an account keeps for its connection.
#[derive(Default, Clone)]
pub struct Options {
    pub persona: Persona,
    pub hide_game: bool,
    pub parental_pin: String,
    /// Attempts after a drop: `None` without end, `Some(0)` none.
    pub limit: Option<u32>,
}

#[derive(Debug)]
enum Wake {
    /// The user pressed "Reconnect"
    Manual,
    /// The limit in the settings changed
    Settings,
    /// The computer woke up
    Resumed,
}

/// What Steam tells about the account itself; a part that did not come is left out.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Details {
    pub country: Option<String>,
    pub authed_computers: Option<i32>,
    pub limited: Option<bool>,
    pub friends: Option<usize>,
    pub groups: Option<usize>,
    pub member_since: Option<String>,
    pub real_name: Option<String>,
    pub location: Option<String>,
    pub privacy: Option<String>,
    pub hours_two_weeks: Option<f64>,
}

#[derive(Default)]
struct State {
    options: Options,
    client: Option<Arc<Client>>,
    connected: bool,
    gave_up: bool,
    web: Option<(Arc<Web>, Instant)>,
    owners: BTreeMap<Owner, Vec<u32>>,
    playing: Vec<u32>,
    blocked: bool,
    // Steam said so in this session; after LoggedInElsewhere it may never do
    blocked_told: bool,
    persona_name: String,
    currency: Option<&'static str>,
    limited: Option<bool>,
    friends: Option<HashMap<u64, u32>>,
    profile_xml: Option<String>,
    licenses: Vec<(u32, u32, u64)>,
    // a job sent its games: they go to Steam even when the list is the same (fast mode drops cards on it)
    resend: bool,
    stats: HashMap<u32, (Instant, GameStats)>,
    noted: HashMap<&'static str, String>,
    // the automatic reply to a message and how long one person waits for the next
    auto_reply: Option<(String, Duration)>,
    replied: HashMap<u64, Instant>,
    // the names of friends the chat page has read
    people: HashMap<u64, String>,
    // friends' last state and game Steam pushed
    presence: HashMap<u64, (u32, Option<String>)>,
}

// What a logon gives. Without a client (the tests) nothing is sent.
struct Live {
    client: Option<Arc<Client>>,
    events: BoxStream<'static, Happened>,
}

type Dial = Box<dyn Fn() -> BoxFuture<'static, Result<Live>> + Send + Sync>;
type Probe = Box<dyn Fn() -> BoxFuture<'static, bool> + Send + Sync>;
type Tell = Box<dyn Fn(Event) + Send + Sync>;
type Wakes = mpsc::UnboundedReceiver<Wake>;

fn recount(s: &mut State) {
    let mut seen = HashSet::new();
    s.playing = s.owners.values().flatten().copied().filter(|id| seen.insert(*id)).take(MAX_GAMES).collect();
    s.resend = true;
}

pub struct Engine {
    pub steam_id: u64,
    state: Mutex<State>,
    changed: Notify,
    wake: mpsc::UnboundedSender<Wake>,
    tell: Tell,
    dial: Dial,
    probe: Probe,
    runtime: Handle,
    task: Mutex<Option<JoinHandle<()>>>,
    web_gate: tokio::sync::Mutex<()>,
}

impl Engine {
    /// Logs on (three tries, one when reconnecting is off). When they fail for a passing reason the engine goes on trying in the
    /// background; `Engine::ended` says whether it does. The engine is handed out at once, `First` waits for the logon.
    pub fn start(network: Network, refresh_token: String, options: Options, tell: Tell) -> (Arc<Self>, First) {
        let steam_id = crate::auth::steam_id_of(&refresh_token).unwrap_or_default();
        let probe_network = network.clone();
        let dial: Dial = Box::new(move || {
            let (network, token) = (network.clone(), refresh_token.clone());
            Box::pin(async move {
                let (client, events) = Client::log_on(&network, &token).await?;
                Ok(Live { client: Some(Arc::new(client)), events })
            })
        });
        let probe: Probe = Box::new(move || {
            let network = probe_network.clone();
            Box::pin(async move { network.steam_answers().await })
        });
        Self::launch(steam_id, options, tell, dial, probe)
    }

    // Inside a Tokio runtime
    fn launch(steam_id: u64, options: Options, tell: Tell, dial: Dial, probe: Probe) -> (Arc<Self>, First) {
        let (wake, wakes) = mpsc::unbounded_channel();
        let engine = Arc::new(Engine {
            steam_id,
            state: Mutex::new(State { options, ..State::default() }),
            changed: Notify::new(),
            wake,
            tell,
            dial,
            probe,
            runtime: Handle::current(),
            task: Mutex::default(),
            web_gate: tokio::sync::Mutex::default(),
        });
        let (first, logged_on) = oneshot::channel();
        *engine.task.lock().unwrap() = Some(tokio::spawn(Arc::clone(&engine).run(first, wakes)));
        (engine, First(logged_on))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    // ---- what the app asks ----

    pub fn connected(&self) -> bool {
        self.state().connected
    }

    /// Neither connected nor trying to be: a new engine has to be made.
    pub fn ended(&self) -> bool {
        self.task.lock().unwrap().as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// It brings the session back by itself.
    pub fn reconnecting(&self) -> bool {
        let settled = {
            let s = self.state();
            s.connected || s.gave_up
        };
        !settled && !self.ended()
    }

    pub fn persona_name(&self) -> Option<String> {
        Some(self.state().persona_name.clone()).filter(|n| !n.is_empty())
    }

    /// The account's own currency; `None` while it is not known.
    pub fn currency(&self) -> Option<&'static str> {
        self.state().currency
    }

    pub fn playing_blocked(&self) -> bool {
        self.state().blocked
    }

    pub fn limit(&self) -> Option<u32> {
        self.state().options.limit
    }

    pub fn client(&self) -> Result<Arc<Client>> {
        self.state().client.clone().ok_or(Error::NotConnected)
    }

    /// The games a job really has open: wanted by it and within the 32.
    pub fn open_games(&self, owner: Owner) -> Vec<u32> {
        let s = self.state();
        s.owners.get(&owner).into_iter().flatten().copied().filter(|id| s.playing.contains(id)).collect()
    }

    // ---- what the app wants ----

    /// The games of one job, replacing its earlier ones. An empty list closes them.
    pub fn play(&self, owner: Owner, app_ids: &[u32]) {
        self.change(|s| {
            if app_ids.is_empty() {
                s.owners.remove(&owner);
            } else {
                s.owners.insert(owner, app_ids.to_vec());
            }
            recount(s);
        });
    }

    /// Sent again even when nothing changed: what Steam shows can differ from what was chosen.
    pub fn set_privacy(&self, persona: Persona, hide_game: bool) {
        self.change(|s| (s.options.persona, s.options.hide_game) = (persona, hide_game));
    }

    fn change(&self, how: impl FnOnce(&mut State)) {
        how(&mut self.state());
        self.changed.notify_one();
    }

    pub fn set_limit(&self, limit: Option<u32>) {
        let old = std::mem::replace(&mut self.state().options.limit, limit);
        if old != limit {
            let _ = self.wake.send(Wake::Settings);
        }
    }

    /// "Reconnect": tries at once, also after an end that is normally left alone.
    pub fn reconnect(&self) {
        let _ = self.wake.send(Wake::Manual);
    }

    /// The network is usually back when the computer wakes up; a wait or an attempt from before only delays it.
    pub fn computer_woke(&self) {
        let _ = self.wake.send(Wake::Resumed);
    }

    /// Ends the session for good.
    pub fn log_off(&self) {
        if let Some(task) = self.task.lock().unwrap().take() {
            task.abort();
        }
        let client = {
            let mut s = self.state();
            (s.connected, s.web) = (false, None);
            s.client.take()
        };
        if let Some(client) = client {
            self.runtime.spawn(async move {
                let _ = timeout(Duration::from_secs(5), client.log_off()).await;
                // Steam closes the connection itself; dropping it at once could lose the message
                sleep(Duration::from_secs(1)).await;
            });
        }
    }

    // ---- the web pages ----

    /// The web session, made on first use and again before it runs out.
    pub async fn web(&self) -> Result<Arc<Web>> {
        if let Some(web) = self.kept_web() {
            return Ok(web);
        }
        // one at a time: whoever waited finds the one just made
        let _gate = self.web_gate.lock().await;
        if let Some(web) = self.kept_web() {
            return Ok(web);
        }
        let client = self.client()?;
        let web = Arc::new(client.web().await?);
        let pin = self.state().options.parental_pin.clone();
        if !pin.is_empty() {
            self.unlock(&web, &pin).await;
        }
        let mut s = self.state();
        // the session may have ended meanwhile; the next one gets its own
        if s.client.as_ref().is_some_and(|now| Arc::ptr_eq(now, &client)) {
            s.web = Some((Arc::clone(&web), Instant::now()));
        }
        Ok(web)
    }

    fn kept_web(&self) -> Option<Arc<Web>> {
        self.state().web.as_ref().filter(|(_, made)| made.elapsed() < WEB_LIFE).map(|(web, _)| Arc::clone(web))
    }

    pub async fn set_parental_pin(&self, pin: String) {
        self.state().options.parental_pin.clone_from(&pin);
        if let Some(web) = self.kept_web().filter(|_| !pin.is_empty()) {
            self.unlock(&web, &pin).await;
        }
    }

    async fn unlock(&self, web: &Web, pin: &str) {
        let result = web.unlock_parental(pin).await;
        self.note("parental", if result.is_ok() { "unlocked" } else { "rejected" }.to_owned());
    }

    /// The games that still drop cards. A page that came as a visitor's makes a new web session for the next read.
    pub async fn badges(&self) -> Result<Badges> {
        let web = self.web().await?;
        let read = library::badges(&web, self.steam_id).await;
        if matches!(read, Err(Error::Said(_))) {
            let mut s = self.state();
            if s.web.as_ref().is_some_and(|(kept, _)| Arc::ptr_eq(kept, &web)) {
                s.web = None;
            }
        }
        let read = read?;
        let sign = format!(
            "games={} finished={} pages={}{}",
            read.games.len(),
            read.finished.len(),
            read.pages,
            if read.complete { "" } else { " incomplete" }
        );
        self.note("badges.read", sign);
        Ok(read)
    }

    // ---- achievements ----

    async fn stats(&self, app_id: u32) -> Result<Option<GameStats>> {
        if let Some((_, kept)) = self.state().stats.get(&app_id).filter(|(at, _)| at.elapsed() < STATS_LIFE) {
            return Ok(Some(kept.clone()));
        }
        let read = self.client()?.game_stats(app_id).await?;
        if let Some(stats) = &read {
            self.state().stats.insert(app_id, (Instant::now(), stats.clone()));
        }
        Ok(read)
    }

    /// `None`: all games, after a change made somewhere else.
    pub fn forget_stats(&self, app_id: Option<u32>) {
        let mut s = self.state();
        match app_id {
            Some(id) => drop(s.stats.remove(&id)),
            None => s.stats.clear(),
        }
    }

    /// The achievements with their state, rarity and unlock time; `None` when the game has none.
    pub async fn achievements(&self, app_id: u32, fresh: bool) -> Result<Option<List>> {
        if fresh {
            self.forget_stats(Some(app_id));
        }
        let Some(stats) = self.stats(app_id).await?.filter(|s| !s.achievements.is_empty()) else { return Ok(None) };
        let web = self.web().await.ok();
        let times = async {
            match &web {
                Some(w) => achievements::unlock_times(w, self.steam_id, app_id).await,
                None => HashMap::new(),
            }
        };
        let ((rarity, rarity_ok), times) = futures_util::join!(achievements::rarity(web.as_deref(), app_id), times);
        Ok(Some(List { achievements: achievements::shown(&stats, &rarity, &times), rarity_ok }))
    }

    /// Unlocks (true) or locks achievements by their api names; the number sent. Protected ones are left out: Steam refuses them with EResult 8.
    pub async fn set_achievements(&self, app_id: u32, changes: &[(String, bool)]) -> Result<usize> {
        let opened = self.hold_open(app_id);
        if opened {
            // Steam needs a moment to take the game as played
            sleep(Duration::from_millis(1200)).await;
        }
        let result = self.write_achievements(app_id, changes).await;
        if opened {
            self.change(|s| {
                if let Some(list) = s.owners.get_mut(&Owner::Writing) {
                    if let Some(i) = list.iter().position(|id| *id == app_id) {
                        list.remove(i);
                    }
                    if list.is_empty() {
                        s.owners.remove(&Owner::Writing);
                    }
                }
                recount(s);
            });
        }
        result
    }

    // false when the game is already open, or a game of the account plays on another device (opening one would take that session)
    fn hold_open(&self, app_id: u32) -> bool {
        let mut s = self.state();
        if s.blocked || s.playing.contains(&app_id) {
            return false;
        }
        s.owners.entry(Owner::Writing).or_default().push(app_id);
        recount(&mut s);
        drop(s);
        self.changed.notify_one();
        true
    }

    // Steam checks every write against the crc it holds. A refusal on a crc read before someone else's write is tried once more on a fresh read.
    async fn write_achievements(&self, app_id: u32, changes: &[(String, bool)]) -> Result<usize> {
        for attempt in 0..2 {
            let Some(mut stats) = self.stats(app_id).await? else { return Err(Error::Said(NO_SCHEMA)) };
            let is_protected = |name: &str| stats.achievements.iter().any(|a| a.api_name == name && a.protected);
            if !changes.is_empty() && changes.iter().all(|(name, _)| is_protected(name)) {
                return Err(Error::Said(PROTECTED));
            }
            let wanted: Vec<(&str, bool)> = changes.iter().map(|(n, u)| (n.as_str(), *u)).collect();
            let values = stats.changed_values(&wanted);
            if values.is_empty() {
                return Ok(0);
            }
            match self.client()?.store_stats(&mut stats, values).await {
                Ok(()) => {
                    if let Some(kept) = self.state().stats.get_mut(&app_id) {
                        kept.1 = stats;
                    }
                    return Ok(changes.len());
                }
                Err(e @ Error::Steam(code)) => {
                    self.forget_stats(Some(app_id));
                    if code != 8 || attempt > 0 {
                        return Err(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Err(Error::Steam(8))
    }

    pub async fn owned_games(&self) -> Result<Vec<Owned>> {
        library::owned(&*self.web().await?, self.steam_id).await
    }

    /// The apps of the packages got in the last `days` days: such a game can still be refunded.
    pub async fn recent_app_ids(&self, days: u32) -> Result<HashSet<u32>> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let since = now.saturating_sub(u64::from(days) * 86_400);
        let packages: Vec<(u32, u64)> =
            self.state().licenses.iter().filter(|(_, at, _)| u64::from(*at) >= since).map(|(id, _, token)| (*id, *token)).collect();
        if packages.is_empty() {
            return Ok(HashSet::new());
        }
        Ok(self.client()?.package_apps(&packages).await?.into_iter().collect())
    }

    pub async fn profile(&self) -> Result<Profile> {
        Ok(self.client()?.profile().await)
    }

    // Kept for the session: the custom address and the details both read it
    async fn profile_xml(&self) -> Result<String> {
        let kept = self.state().profile_xml.clone();
        if let Some(xml) = kept {
            return Ok(xml);
        }
        let xml = self.web().await?.profile_xml().await?;
        self.state().profile_xml = Some(xml.clone());
        Ok(xml)
    }

    /// The name in steamcommunity.com/id/<name>, when the account has one.
    pub async fn vanity(&self) -> Option<String> {
        xml_text(&self.profile_xml().await.ok()?, "customURL").map(str::to_owned)
    }

    pub async fn details(&self) -> Result<Details> {
        let client = self.client()?;
        let mut out = {
            let s = self.state();
            // an account has the type 1 in its number, a group 7
            let count = |kind: u64| s.friends.as_ref().map(|f| f.iter().filter(|(id, r)| **r == 3 && (**id >> 52) & 0xf == kind).count());
            Details {
                country: Some(client.country.clone()).filter(|c| !c.is_empty()),
                authed_computers: client.authed_computers,
                limited: s.limited,
                friends: count(1),
                groups: count(7),
                ..Details::default()
            }
        };
        if let Ok(xml) = self.profile_xml().await {
            let text = |name| xml_text(&xml, name).map(str::to_owned);
            out.member_since = text("memberSince");
            out.real_name = text("realname");
            out.location = text("location");
            out.privacy = text("privacyState");
            out.hours_two_weeks = text("hoursPlayed2Wk").and_then(|h| h.parse().ok());
            out.limited = out.limited.or_else(|| text("isLimitedAccount").map(|l| l == "1"));
        }
        Ok(out)
    }

    // ---- the task ----

    fn report(&self, status: Status) {
        (self.tell)(Event::Status(status));
    }

    // Many of these repeat every minute; the log gets the changes
    fn note(&self, name: &'static str, detail: String) {
        let before = self.state().noted.insert(name, detail.clone());
        if before.as_ref() != Some(&detail) {
            (self.tell)(Event::Note(name, detail));
        }
    }

    async fn attempt(&self, limit: Duration) -> Result<Live> {
        timeout(limit, (self.dial)()).await.unwrap_or(Err(Error::Deadline))
    }

    async fn first_logon(&self) -> Result<Live> {
        let tries = if self.limit() == Some(0) { 1 } else { 3 };
        let mut tried = 0;
        loop {
            let result = self.attempt(FIRST_LIMIT).await;
            tried += 1;
            match &result {
                Err(e) if tried < tries && !token_dead(e.eresult()) => sleep(Duration::from_secs(1 << tried)).await,
                _ => return result,
            }
        }
    }

    async fn run(self: Arc<Self>, first: oneshot::Sender<Result<()>>, mut wakes: Wakes) {
        let mut attempt = 0;
        let mut first = Some(first);
        let mut outcome = self.first_logon().await;
        if let Err(e) = outcome {
            // reconnecting is off, or the token is dead: this engine is over
            let over = token_dead(e.eresult()) || self.limit() == Some(0);
            let cause = e.to_string();
            self.state().gave_up = over;
            let _ = first.take().map(|f| f.send(Err(e)));
            if over {
                return;
            }
            outcome = self.next(&mut attempt, cause, &mut wakes).await;
        }
        let mut ever = false;
        loop {
            let (cause, eresult, was_up) = match outcome {
                Ok(live) => {
                    attempt = 0;
                    let games = self.up(&live);
                    self.report(Status::Connected { first: !ever, games });
                    ever = true;
                    let _ = first.take().map(|f| f.send(Ok(())));
                    let (cause, eresult) = self.serve(live).await;
                    self.down();
                    (cause, eresult, true)
                }
                Err(e) => (e.to_string(), e.eresult(), false),
            };
            if permanent(eresult) {
                self.state().gave_up = true;
                self.report(Status::Abandoned { permanent: true, attempts: attempt, cause, eresult });
                while !matches!(wakes.recv().await, Some(Wake::Manual)) {}
                attempt = 1;
                outcome = self.try_now(&mut attempt, &mut wakes).await;
                continue;
            }
            // the user opened a game in the Steam client: the connection comes back, the games wait for it
            if eresult == Some(LOGGED_IN_ELSEWHERE) {
                self.set_blocked(true, None);
            }
            if was_up {
                self.report(Status::Dropped { cause: cause.clone(), eresult });
            }
            outcome = self.next(&mut attempt, cause, &mut wakes).await;
        }
    }

    fn up(self: &Arc<Self>, live: &Live) -> usize {
        let mut s = self.state();
        (s.connected, s.gave_up, s.blocked_told) = (true, false, false);
        s.client.clone_from(&live.client);
        if let Some(client) = &live.client {
            s.persona_name.clone_from(&client.persona_name);
            let engine = Arc::clone(self);
            tokio::spawn(async move {
                // the wallet message does not come for every account, and not always in time
                if let Ok(web) = engine.web().await
                    && let Ok(Some(currency)) = web.market_currency().await
                {
                    engine.state().currency = Some(currency);
                }
            });
        }
        s.playing.len()
    }

    // A friend wrote: the automatic reply when it is on and this person did not get one within the waiting time, then the page is told
    fn message(&self, client: Option<Arc<Client>>, from: u64, text: String) {
        let (reply, persona) = {
            let mut s = self.state();
            let reply = s.auto_reply.clone().filter(|(_, wait)| s.replied.get(&from).is_none_or(|at| at.elapsed() >= *wait));
            if reply.is_some() {
                s.replied.insert(from, Instant::now());
            }
            (reply.map(|(text, _)| text), s.people.get(&from).cloned())
        };
        let replied = match (reply, client) {
            (Some(answer), Some(client)) => {
                tokio::spawn(async move {
                    let _ = client.send_message(from, &answer, false).await;
                });
                true
            }
            _ => false,
        };
        (self.tell)(Event::Message { from, persona, text, replied });
    }

    /// The automatic reply: the text and the minutes one person waits before getting it again; `None` turns it off.
    pub fn set_auto_reply(&self, reply: Option<(String, f64)>) {
        let reply = reply.filter(|(text, _)| !text.trim().is_empty()).map(|(text, minutes)| {
            let minutes = if minutes.is_nan() || minutes == 0.0 { 60.0 } else { minutes.max(1.0) };
            (text.trim().to_owned(), Duration::from_secs_f64(minutes * 60.0))
        });
        self.state().auto_reply = reply;
    }

    /// The account's friends (mutual, people only) with their name, picture, state and game.
    pub async fn friends_people(&self) -> Result<Vec<(u64, crate::client::Person)>> {
        let client = self.client()?;
        let ids: Vec<u64> = {
            let s = self.state();
            let mut ids: Vec<u64> =
                s.friends.iter().flatten().filter(|(id, r)| **r == 3 && (**id >> 52) & 0xf == 1).map(|(id, _)| *id).collect();
            ids.sort_unstable();
            ids
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = client.people(&ids).await;
        let mut s = self.state();
        let list = ids
            .into_iter()
            .map(|id| {
                let mut person = found.remove(&id).unwrap_or_default();
                if let Some(name) = &person.name {
                    s.people.insert(id, name.clone());
                }
                // the answer left the state out: what Steam pushed, and offline when it pushed nothing since the logon
                if person.state.is_none() {
                    let (state, game) = s.presence.get(&id).cloned().unwrap_or_default();
                    (person.state, person.game) = (Some(state), person.game.take().or(game));
                }
                (id, person)
            })
            .collect();
        Ok(list)
    }

    fn down(&self) {
        let mut s = self.state();
        (s.connected, s.client, s.web) = (false, None, None);
    }

    /// Looks after a working session until it breaks; returns why.
    async fn serve(&self, mut live: Live) -> (String, Option<i32>) {
        let since = Instant::now();
        let mut pulse = tokio::time::interval_at(since + PULSE, PULSE);
        // the games Steam has; None when they have to be sent whatever they are
        let mut sent = Some(Vec::new());
        self.changed.notify_one();
        loop {
            tokio::select! {
                happened = live.events.next() => match happened.unwrap_or(Happened::Closed) {
                    Happened::LoggedOff(code) => return (format!("EResult {code}"), Some(code)),
                    Happened::Closed => return ("connection closed".into(), None),
                    Happened::PlayingElsewhere(blocked, app) => {
                        self.state().blocked_told = true;
                        if self.set_blocked(blocked, Some(app).filter(|a| *a != 0)) && !blocked {
                            sent = None;
                        }
                    }
                    Happened::Wallet(code) => {
                        let mut s = self.state();
                        s.currency = currency_name(code).or(s.currency);
                        continue;
                    }
                    Happened::Limited(limited) => {
                        self.state().limited = Some(limited);
                        continue;
                    }
                    Happened::Friends(changes, list) => {
                        let mut s = self.state();
                        let known = s.friends.get_or_insert_default();
                        if !changes {
                            known.clear();
                        }
                        known.extend(list);
                        continue;
                    }
                    Happened::Presence(seen) => {
                        self.state().presence.extend(seen.into_iter().map(|(id, state, game)| (id, (state, game))));
                        continue;
                    }
                    Happened::Licenses(list) => {
                        self.state().licenses = list;
                        continue;
                    }
                    Happened::Own { state, game } => {
                        self.note("steam.own", format!("state={state} game={game}"));
                        continue;
                    }
                    Happened::Message { from, text } => {
                        self.message(live.client.clone(), from, text);
                        continue;
                    }
                },
                () = self.changed.notified() => {}
                _ = pulse.tick() => {
                    // no word from Steam about the other device: try the games again, it says so if that one still plays
                    let silent = {
                        let s = self.state();
                        s.blocked && !s.blocked_told
                    };
                    if silent && since.elapsed() > PLAYING_WAIT {
                        self.set_blocked(false, None);
                    }
                    // and everything again, in case Steam's side moved
                    sent = None;
                }
            }
            if let Err(e) = self.send(live.client.as_deref(), &mut sent).await {
                return (e.to_string(), e.eresult());
            }
        }
    }

    async fn send(&self, client: Option<&Client>, sent: &mut Option<Vec<u32>>) -> Result<()> {
        let (games, blocked, persona, hide, owners, resend) = {
            let mut s = self.state();
            let owners: Vec<_> = s.owners.keys().copied().collect();
            let resend = std::mem::take(&mut s.resend);
            (s.playing.clone(), s.blocked, s.options.persona, s.options.hide_game, owners, resend)
        };
        let shown = if hide && !games.is_empty() { Persona::Invisible } else { persona };
        let ids: Vec<String> = games.iter().take(12).map(u32::to_string).collect();
        let held = if blocked { " blocked" } else { "" };
        self.note("games.send", format!("count={} ids={} owners={owners:?}{held}", games.len(), ids.join(",")));
        self.note("persona.send", format!("{shown:?} choice={persona:?} hideGame={hide} playing={}", games.len()));
        let Some(client) = client else { return Ok(()) };
        // an account that plays nothing is not told so every minute
        let needed = resend || sent.as_ref().map_or(!games.is_empty(), |s| *s != games);
        if !blocked && needed {
            client.play(&games).await?;
            *sent = Some(games);
        }
        client.set_persona(shown).await
    }

    fn set_blocked(&self, blocked: bool, app_id: Option<u32>) -> bool {
        let changed = std::mem::replace(&mut self.state().blocked, blocked) != blocked;
        if changed {
            (self.tell)(Event::Playing { blocked, app_id });
        }
        changed
    }

    /// Waits for the next attempt and makes it.
    async fn next(&self, attempt: &mut u32, failure: String, wakes: &mut Wakes) -> Result<Live> {
        // what was asked for while it was connected is settled
        while wakes.try_recv().is_ok() {}
        if self.limit() == Some(0) {
            self.state().gave_up = true;
            self.report(Status::Abandoned { permanent: false, attempts: *attempt, cause: String::new(), eresult: None });
            loop {
                match wakes.recv().await {
                    Some(Wake::Manual) => break,
                    Some(Wake::Settings) if self.limit() != Some(0) => break,
                    _ => {}
                }
            }
            *attempt = 1;
            return self.try_now(attempt, wakes).await;
        }
        let slow = self.limit().is_some_and(|most| *attempt >= most);
        *attempt += 1;
        let wait = if slow { SLOW_WAIT } else { LONGEST_WAIT.min(Duration::from_secs(5 << (*attempt - 1).min(6))) };
        self.report(Status::Waiting { attempt: *attempt, wait, slow, last_failure: Some(failure) });
        tokio::select! {
            () = sleep(wait) => {}
            _ = wakes.recv() => *attempt = 1,
            () = self.network_back() => {}
        }
        self.try_now(attempt, wakes).await
    }

    /// Ends when Steam answers again after it did not. A Steam that answered all along is not pressed.
    async fn network_back(&self) {
        let mut was_down = false;
        loop {
            sleep(PROBE).await;
            match (self.probe)().await {
                true if was_down => return,
                up => was_down |= !up,
            }
        }
    }

    async fn try_now(&self, attempt: &mut u32, wakes: &mut Wakes) -> Result<Live> {
        self.state().gave_up = false;
        loop {
            self.report(Status::Trying { attempt: *attempt, limit: ATTEMPT_LIMIT });
            tokio::select! {
                result = self.attempt(ATTEMPT_LIMIT) => return result,
                // an attempt from before the sleep never gets its answer
                _ = wakes.recv() => *attempt = 1,
            }
        }
    }
}

/// The first logon of an engine.
pub struct First(oneshot::Receiver<Result<()>>);

impl First {
    pub async fn wait(self) -> Result<()> {
        self.0.await.unwrap_or(Err(Error::NotConnected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};

    enum Answer {
        Up(BoxStream<'static, Happened>),
        Refused(i32),
        Down,
        Silent,
    }

    // A session and Steam's side of it: what is sent there arrives as an event
    fn session() -> (mpsc::UnboundedSender<Happened>, Answer) {
        let (steam, receive) = mpsc::unbounded_channel();
        (steam, Answer::Up(stream::unfold(receive, |mut r| async { Some((r.recv().await?, r)) }).boxed()))
    }

    struct Bench {
        engine: Arc<Engine>,
        first: Result<()>,
        told: Arc<Mutex<Vec<Event>>>,
        online: Arc<AtomicBool>,
    }

    impl Bench {
        async fn new(limit: Option<u32>, answers: Vec<Answer>) -> Self {
            let told = Arc::new(Mutex::new(Vec::new()));
            let online = Arc::new(AtomicBool::new(true));
            let (log, net) = (Arc::clone(&told), Arc::clone(&online));
            let answers = Mutex::new(VecDeque::from(answers));
            let dial: Dial = Box::new(move || {
                let next = answers.lock().unwrap().pop_front().unwrap_or(Answer::Down);
                Box::pin(async move {
                    match next {
                        Answer::Up(events) => Ok(Live { client: None, events }),
                        Answer::Refused(code) => Err(Error::Steam(code)),
                        Answer::Down => Err(Error::NotConnected),
                        Answer::Silent => std::future::pending().await,
                    }
                })
            });
            let probe: Probe = Box::new(move || {
                let up = net.load(Ordering::Relaxed);
                Box::pin(async move { up })
            });
            let options = Options { limit, ..Options::default() };
            let tell: Tell = Box::new(move |e| log.lock().unwrap().push(e));
            let (engine, first) = Engine::launch(1, options, tell, dial, probe);
            Bench { engine, first: first.wait().await, told, online }
        }

        fn statuses(&self) -> Vec<Status> {
            let only = |e| if let Event::Status(s) = e { Some(s) } else { None };
            self.told.lock().unwrap().drain(..).filter_map(only).collect()
        }

        fn last_note(&self, name: &str) -> String {
            let find = |e: &Event| if let Event::Note(n, d) = e { (*n == name).then(|| d.clone()) } else { None };
            self.told.lock().unwrap().iter().rev().find_map(find).unwrap()
        }
    }

    async fn pass(seconds: u64) {
        sleep(Duration::from_secs(seconds)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_drop_comes_back_with_its_games() {
        let ((steam, one), (_keep, two)) = (session(), session());
        let b = Bench::new(None, vec![one, Answer::Down, two]).await;
        assert!(b.first.is_ok() && b.engine.connected());
        b.engine.play(Owner::Hours, &[10, 20]);
        steam.send(Happened::Closed).unwrap();
        pass(1).await;
        assert!(!b.engine.connected() && b.engine.reconnecting());
        pass(20).await;
        assert!(b.engine.connected());
        let seen = b.statuses();
        assert_eq!(seen[0], Status::Connected { first: true, games: 0 });
        assert!(matches!(&seen[1], Status::Dropped { eresult: None, .. }));
        let wait = |s: &Status| if let Status::Waiting { wait, .. } = s { Some(wait.as_secs()) } else { None };
        assert_eq!(seen.iter().filter_map(wait).collect::<Vec<_>>(), [5, 10]);
        assert_eq!(seen.last(), Some(&Status::Connected { first: false, games: 2 }));
        assert_eq!(seen.iter().filter(|s| matches!(s, Status::Dropped { .. })).count(), 1, "a failed attempt is not a second drop");
    }

    #[tokio::test(start_paused = true)]
    async fn a_dead_token_is_not_tried_again() {
        let b = Bench::new(None, vec![Answer::Refused(5)]).await;
        assert!(token_dead(b.first.as_ref().unwrap_err().eresult()));
        pass(1).await;
        assert!(b.engine.ended() && !b.engine.reconnecting());
    }

    #[tokio::test(start_paused = true)]
    async fn a_replaced_session_waits_for_the_user() {
        let ((steam, one), (_keep, two)) = (session(), session());
        let b = Bench::new(None, vec![one, two]).await;
        steam.send(Happened::LoggedOff(REPLACED)).unwrap();
        pass(4000).await;
        assert!(matches!(b.statuses().last(), Some(Status::Abandoned { permanent: true, eresult: Some(REPLACED), .. })));
        b.engine.computer_woke();
        pass(100).await;
        assert!(!b.engine.connected() && !b.engine.reconnecting());
        b.engine.reconnect();
        pass(1).await;
        assert!(b.engine.connected());
    }

    #[tokio::test(start_paused = true)]
    async fn no_network_at_the_start() {
        let (_keep, up) = session();
        let b = Bench::new(None, vec![Answer::Down, Answer::Down, Answer::Down, up]).await;
        assert!(b.first.is_err() && b.engine.reconnecting());
        pass(6).await;
        assert_eq!(b.statuses().last(), Some(&Status::Connected { first: true, games: 0 }));

        let b = Bench::new(Some(0), vec![Answer::Down]).await;
        assert!(b.first.is_err());
        pass(1).await;
        assert!(b.engine.ended(), "reconnecting is off");
    }

    #[tokio::test(start_paused = true)]
    async fn after_the_limit_it_goes_on_slowly_and_at_once_when_the_network_is_back() {
        let ((steam, one), (_keep, two)) = (session(), session());
        let b = Bench::new(Some(3), vec![one, Answer::Down, Answer::Down, Answer::Down, two]).await;
        b.online.store(false, Ordering::Relaxed);
        steam.send(Happened::Closed).unwrap();
        pass(70).await;
        assert!(matches!(b.statuses().last(), Some(Status::Waiting { slow: true, attempt: 4, .. })));
        b.online.store(true, Ordering::Relaxed);
        pass(16).await;
        assert!(b.engine.connected(), "not after five minutes");
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_without_an_answer_ends() {
        let ((steam, one), (_keep, two)) = (session(), session());
        let b = Bench::new(None, vec![one, Answer::Silent, two]).await;
        steam.send(Happened::Closed).unwrap();
        pass(60).await;
        assert!(!b.engine.connected());
        pass(20).await;
        assert!(b.engine.connected());
    }

    #[tokio::test(start_paused = true)]
    async fn off_means_off_until_the_setting_changes() {
        let ((steam, one), (_keep, two)) = (session(), session());
        let b = Bench::new(Some(0), vec![one, two]).await;
        steam.send(Happened::Closed).unwrap();
        pass(4000).await;
        assert!(matches!(b.statuses().last(), Some(Status::Abandoned { permanent: false, .. })));
        b.engine.set_limit(Some(3));
        pass(1).await;
        assert!(b.engine.connected());
    }

    #[tokio::test(start_paused = true)]
    async fn games_wait_for_the_other_device() {
        let (steam, up) = session();
        let b = Bench::new(None, vec![up]).await;
        b.engine.play(Owner::Card, &[10]);
        steam.send(Happened::PlayingElsewhere(true, 730)).unwrap();
        pass(600).await;
        assert!(b.engine.playing_blocked(), "Steam said so: only Steam ends it");
        assert!(b.told.lock().unwrap().contains(&Event::Playing { blocked: true, app_id: Some(730) }));
        assert!(b.last_note("games.send").ends_with("blocked"));
        steam.send(Happened::PlayingElsewhere(false, 0)).unwrap();
        pass(1).await;
        assert!(!b.engine.playing_blocked());
        assert_eq!(b.last_note("games.send"), "count=1 ids=10 owners=[Card]");
    }

    #[tokio::test(start_paused = true)]
    async fn logged_in_elsewhere_without_a_word_is_tried_again() {
        let ((steam, one), (_keep, two)) = (session(), session());
        let b = Bench::new(None, vec![one, two]).await;
        steam.send(Happened::LoggedOff(LOGGED_IN_ELSEWHERE)).unwrap();
        pass(10).await;
        assert!(b.engine.connected() && b.engine.playing_blocked());
        pass(200).await;
        assert!(!b.engine.playing_blocked());
    }

    #[tokio::test(start_paused = true)]
    async fn jobs_share_the_32_games_and_the_visibility() {
        let (_keep, up) = session();
        let b = Bench::new(None, vec![up]).await;
        b.engine.play(Owner::Hours, &(1..=32).collect::<Vec<_>>());
        b.engine.play(Owner::Card, &[100, 5]);
        assert_eq!(b.engine.open_games(Owner::Card), [100, 5]);
        assert_eq!(b.engine.open_games(Owner::Hours).len(), 31, "game 5 is shared, the last one waits");
        b.engine.play(Owner::Card, &[]);
        assert_eq!(b.engine.open_games(Owner::Hours).len(), 32);
        b.engine.set_privacy(Persona::Away, true);
        pass(1).await;
        assert!(b.last_note("persona.send").starts_with("Invisible choice=Away"));
        b.engine.play(Owner::Hours, &[]);
        pass(1).await;
        assert!(b.last_note("persona.send").starts_with("Away"));
    }

    #[tokio::test(start_paused = true)]
    async fn log_off_is_the_end() {
        let (_keep, up) = session();
        let b = Bench::new(None, vec![up]).await;
        b.engine.log_off();
        pass(4000).await;
        assert!(b.engine.ended() && !b.engine.connected());
        assert_eq!(b.statuses().len(), 1);
        assert!(matches!(b.engine.web().await, Err(Error::NotConnected)));
    }
}
