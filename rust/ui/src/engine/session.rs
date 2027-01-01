//! The accounts and their connections. Every account has an engine of its own and they work next to each other; the account on screen only decides whose
//! data the pages show. The rules are those of src/backend/accounts.js, connectionstate.js and profile.js.

use crate::accounts::{self, Account};
use crate::host::{AppHandle, Manager};
use crate::log::Level;
use crate::{App, data, emit, jobs, now_ms, window};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use steam_core::Error;
use steam_core::engine::{Engine, Event, Options, Status, token_dead};
use steam_core::network::Network;

const NEEDS_LOGIN: &str = "Bu hesabın Steam oturumu kapandı; yeniden giriş yap.";
const LOCKED: &str = "Bu hesabın oturumu başka bir Windows kullanıcısı ya da bilgisayar için şifrelenmiş; yeniden giriş yapman gerekiyor.";
const NOT_CONNECTED: &str = "Bağlı değil.";
const BAD_PROXY: &str = "Vekil adresi geçersiz. Biçim: http://sunucu:port, https://sunucu:port ya da socks5://sunucu:port.";
const NO_ACCOUNT: &str = "Hesap bulunamadı.";

/// What runs for one account.
#[derive(Default)]
pub struct Slot {
    engine: Option<Arc<Engine>>,
    // An engine that was replaced still has things to say; nobody listens
    number: u64,
    needs_login: bool,
    connected_at: Option<u64>,
    dropped_at: Option<u64>,
    last_attempt: u32,
    status: Value,
    // one logon at a time: Steam ends the first of two sessions of an account
    gate: Arc<tokio::sync::Mutex<()>>,
}

pub type Slots = Mutex<HashMap<String, Slot>>;

impl Slot {
    fn ready(&self) -> bool {
        self.engine.as_ref().is_some_and(|e| e.connected())
    }
}

impl App {
    /// The account on screen; empty when nobody is signed in.
    pub fn active(&self) -> String {
        let mut active = self.active.lock().unwrap();
        if active.is_empty()
            && let Some(saved) = accounts::active(&self.storage)
        {
            *active = saved.steam_id;
        }
        active.clone()
    }

    fn set_active(&self, id: &str) {
        *self.active.lock().unwrap() = id.to_owned();
        if let Some(app) = crate::APP.get() {
            crate::proxy::route(app);
        }
    }

    fn with_slot<R>(&self, id: &str, work: impl FnOnce(&mut Slot) -> R) -> R {
        work(self.slots.lock().unwrap().entry(id.to_owned()).or_default())
    }

    /// The engine of an account, only while it is connected. A named account never falls through to another one.
    pub fn engine(&self, id: &str) -> Option<Arc<Engine>> {
        self.slots.lock().unwrap().get(id).and_then(|s| s.engine.clone()).filter(|e| e.connected())
    }

    fn engines(&self) -> Vec<(String, Arc<Engine>)> {
        let slots = self.slots.lock().unwrap();
        slots.iter().filter_map(|(id, s)| Some((id.clone(), s.engine.clone()?))).collect()
    }

    /// "Reconnect if the connection drops": `None` without end, `Some(0)` off.
    fn reconnect_limit(&self) -> Option<u32> {
        match self.settings.lock().unwrap().text("reconnectPolicy") {
            "off" => Some(0),
            other => other.parse().ok().filter(|n| *n > 0),
        }
    }

    pub fn account(&self, id: &str) -> Option<Account> {
        accounts::list(&self.storage)
            .into_iter()
            .find(|a| a.steam_id == id)
            .or_else(|| accounts::active(&self.storage).filter(|a| a.steam_id == id))
    }

    /// The engine of an account, connected or not: a job keeps telling it its games.
    pub fn session_engine(&self, id: &str) -> Option<Arc<Engine>> {
        self.slots.lock().unwrap().get(id).and_then(|s| s.engine.clone())
    }

    /// The name of an account for the log.
    pub fn account_label(&self, id: &str) -> String {
        self.account_name(id)
    }

    fn account_name(&self, id: &str) -> String {
        self.account(id).map_or_else(|| id.to_owned(), |a| a.account_name)
    }

    pub fn reconnect_limit_changed(&self) {
        let limit = self.reconnect_limit();
        self.engines().iter().for_each(|(_, e)| e.set_limit(limit));
    }

    pub fn apply_privacy(&self, id: &str) {
        let (persona, hide) = self.privacy(id);
        if let Some(engine) = self.engines().into_iter().find_map(|(own, e)| (own == id).then_some(e)) {
            engine.set_privacy(persona, hide);
        }
        self.log.event(id, "settings.visibility", &format!("persona={persona:?} hideGame={hide}"));
    }

    pub fn apply_parental_pin(&self, id: &str) {
        let pin = self.data_text(id, "parentalPin");
        if let Some(engine) = self.engines().into_iter().find_map(|(own, e)| (own == id).then_some(e)) {
            crate::host::async_runtime::spawn(async move { engine.set_parental_pin(pin).await });
        }
    }

    /// An error of the Steam part in the language of the interface.
    pub fn explain(&self, e: &Error) -> String {
        use steam_core::Error::*;
        let network = || self.t("Sunucuya ulaşılamadı. İnternet bağlantın kesilmiş olabilir.");
        let place = |text: String| format!("Steam: {text}");
        match e {
            At(place, inner) => {
                let text = match &**inner {
                    Http(429) => self.t("İstek sınırı aşıldı. Bir dakika bekleyip tekrar dene."),
                    Http(401 | 403) => self.t("Oturum geçersiz. Çıkış yapıp yeniden giriş yap."),
                    Http(500..) => self.t("Steam sunucusu şu an yanıt veremiyor."),
                    Request(e) if e.is_timeout() => self.t("İstek zaman aşımına uğradı. Bağlantını kontrol et."),
                    Request(e) if e.is_connect() => network(),
                    Request(e) if !e.is_decode() => self.t("Bağlantı koptu. Birazdan tekrar dene."),
                    other => self.explain(other),
                };
                format!("{}: {text}", self.t(place))
            }
            NotConnected => self.t(NOT_CONNECTED),
            Deadline => self.t("Steam sunucusuna giriş zaman aşımına uğradı"),
            ParentalPin => self.t("Aile Görünümü PIN'i reddedildi"),
            BadProxy => self.t(BAD_PROXY),
            Said(text) => self.t(text),
            Steam(84) => place(self.t("İstek sınırı aşıldı. Bir dakika bekleyip tekrar dene.")),
            Request(_) | Servers(_) | Io(_) | Network(_) if e.eresult().is_none() => place(network()),
            Connection(_) if e.eresult().is_none() => place(network()),
            other => other.to_string(),
        }
    }
}

fn refused(text: &str) -> Value {
    json!({ "ok": false, "error": text })
}

fn asks_login(text: &str) -> Value {
    json!({ "ok": false, "needsLogin": true, "error": text })
}

// ---- connecting ----

pub async fn connect(app: &AppHandle, id: &str) -> Value {
    let state = app.state::<App>();
    let Some(entry) = state.account(id) else { return refused(NO_ACCOUNT) };
    let gate = state.with_slot(id, |s| Arc::clone(&s.gate));
    let _one = gate.lock().await;
    let Some(token) = entry.token() else { return asks_login(LOCKED) };
    // Steam refused this token before: no attempt until the user signs in again. More of them only end in RateLimitExceeded.
    if entry.needs_login {
        state.with_slot(id, |s| s.needs_login = true);
        return asks_login(NEEDS_LOGIN);
    }
    if let Some(old) = state.with_slot(id, |s| s.engine.clone()) {
        if old.connected() {
            return json!({ "ok": true, "persona": old.persona_name(), "steamID": id });
        }
        // it comes back by itself; a second one next to it would fight it
        if old.reconnecting() {
            return refused(NOT_CONNECTED);
        }
        old.log_off();
    }
    let network = match Network::new(&state.data_text(id, "proxyUrl")) {
        Ok(n) => n,
        Err(e) => {
            state.log.write(Level::Error, &format!("[{}] proxy not used, connection stopped", entry.account_name));
            return refused(&state.explain(&e));
        }
    };
    let (persona, hide_game) = state.privacy(id);
    let options = Options { persona, hide_game, parental_pin: state.data_text(id, "parentalPin"), limit: state.reconnect_limit() };
    let first = state.with_slot(id, |s| {
        s.number += 1;
        (s.needs_login, s.status) = (false, Value::Null);
        let (app, id, number) = (app.clone(), id.to_owned(), s.number);
        let (engine, first) = Engine::start(network, token, options, Box::new(move |event| told(&app, &id, number, event)));
        crate::chat::apply(state, &engine);
        s.engine = Some(engine);
        first
    });
    match first.wait().await {
        Ok(()) => {
            let persona = state.engine(id).and_then(|e| e.persona_name());
            json!({ "ok": true, "persona": persona, "steamID": id })
        }
        Err(e) if token_dead(e.eresult()) => {
            needs_login(app, id, e.eresult());
            asks_login(NEEDS_LOGIN)
        }
        Err(e) => {
            state.log.write(Level::Error, &format!("[{}] first logon failed: {e}", entry.account_name));
            refused(&state.explain(&e))
        }
    }
}

/// Steam does not take the saved token any more. The account is marked, nothing tries it again, and the pages offer a sign-in for it.
fn needs_login(app: &AppHandle, id: &str, eresult: Option<i32>) {
    let state = app.state::<App>();
    let Some(entry) = state.account(id) else { return };
    // its jobs stop and wait for the next login, as after a restart
    if state.with_jobs(id, |j| j.running() || j.waiting.is_some()) {
        if state.settings.lock().unwrap().value("resumeJobs") != false {
            crate::resume::keep(app, id);
        }
        jobs::stop_all(app, id);
    }
    let engine = state.with_slot(id, |s| {
        s.needs_login = true;
        s.engine.take()
    });
    if let Some(engine) = engine {
        engine.log_off();
    }
    if entry.needs_login {
        return;
    }
    let seal = state.settings.lock().unwrap().on("protectTokens");
    let _ = accounts::mark_needs_login(&state.storage, id, seal);
    state.log.write(
        Level::Warn,
        &format!("[{}] Steam does not take the saved login any more (EResult {})", entry.account_name, eresult.unwrap_or_default()),
    );
    state.log.connection(id, "needsLogin", &[], None);
    let feed = json!({ "kind": "error", "title": "Steam Bağlantısı", "text": "Oturum kapandı, yeniden giriş yap.", "status": "Hata" });
    account_event(app, id, json!({ "typeName": "needsLogin", "feedEntry": feed }));
    let active = state.active() == id;
    emit(app, "accounts:needsLogin", json!({ "steamID": id, "accountName": entry.account_name, "activeIds": active }));
}

/// Something the user should hear about. The page shows it; for an account in the background it also goes into that account's own feed.
pub fn account_event(app: &AppHandle, id: &str, mut event: Value) {
    let state = app.state::<App>();
    let active = state.active() == id;
    if !active && event["feedEntry"].is_object() {
        add_feed(app, id, event["feedEntry"].clone());
    }
    event["steamID"] = id.into();
    event["accountRef"] = state.account_name(id).into();
    event["activeIds"] = active.into();
    emit(app, "account:event", event);
}

/// A line in the activity feed of an account that is not on screen; the page shows it when that account is opened.
pub fn add_feed(app: &AppHandle, id: &str, mut entry: Value) {
    const FEED: &str = "activityFeed";
    entry["ts"] = now_ms().into();
    app.state::<App>().with_data(id, |r| {
        let mut list = r["entries"][FEED]["v"].as_array().cloned().unwrap_or_default();
        list.insert(0, entry);
        list.truncate(30);
        r["entries"][FEED] = json!({ "v": list, "ts": now_ms() });
    });
    data::save_soon(app, id);
}

// ---- what an engine tells ----

fn told(app: &AppHandle, id: &str, number: u64, event: Event) {
    let state = app.state::<App>();
    if state.with_slot(id, |s| s.number != number) {
        return;
    }
    match event {
        Event::Note(name, detail) => state.log.event(id, name, &detail),
        Event::Playing { blocked, app_id } => {
            let fields: Vec<_> = app_id.iter().map(|a| ("appid", a.to_string())).collect();
            state.log.connection(id, if blocked { "blocked" } else { "unblocked" }, &fields, None);
            let active = state.active() == id;
            emit(app, "engine:playing", json!({ "steamID": id, "blocked": blocked, "appid": app_id, "activeIds": active }));
            jobs::playing_elsewhere(app, id, blocked);
        }
        Event::Status(status) => status_changed(app, state, id, &status),
        Event::Message { from, persona, text, replied } => crate::chat::incoming(app, id, from, persona, text, replied),
    }
}

fn status_changed(app: &AppHandle, state: &App, id: &str, status: &Status) {
    let now = now_ms();
    let millis = |d: &Duration| d.as_millis() as u64;
    let mut out = match status {
        Status::Connected { first, games } => {
            json!({ "condition": "connected", "reconnected": !first, "first": first, "gameEntries": games })
        }
        Status::Dropped { cause, eresult } => json!({ "condition": "dropped", "cause": cause, "eresult": eresult }),
        Status::Waiting { attempt, wait, slow, last_failure } => json!({
            "condition": "connecting", "attemptCount": attempt, "waitMs": millis(wait), "nextAt": now + millis(wait), "slow": slow, "lastFailure": last_failure,
        }),
        Status::Trying { attempt, limit } => {
            json!({ "condition": "connecting", "attemptCount": attempt, "trying": true, "deadlineMs": millis(limit) })
        }
        Status::Abandoned { permanent, attempts, cause, eresult } => json!({
            "condition": "abandoned", "permanent": permanent, "attemptCount": attempts, "cause": cause, "eresult": eresult, "tokenInvalid": token_dead(*eresult),
        }),
    };
    out["ts"] = now.into();
    let (was_down, attempts) = state.with_slot(id, |s| {
        let before = (s.dropped_at, s.last_attempt);
        match status {
            Status::Connected { .. } => (s.connected_at, s.dropped_at, s.last_attempt) = (Some(now), None, 0),
            Status::Dropped { .. } => (s.dropped_at, s.last_attempt) = (Some(now), 0),
            Status::Trying { attempt, .. } => s.last_attempt = *attempt,
            _ => {}
        }
        s.status = out.clone();
        before
    });

    let field = |name: &'static str, value: u64| (name, value.to_string());
    let line = |event: &str, fields: &[(&str, String)], cause: Option<&str>| state.log.connection(id, event, fields, cause);
    match status {
        Status::Connected { first: true, .. } => line("connected", &[], None),
        Status::Connected { games, .. } => {
            let mut fields = vec![field("attempts", attempts.into()), field("games", *games as u64)];
            fields.extend(was_down.map(|at| field("downMs", now.saturating_sub(at))));
            line("reconnected", &fields, None);
        }
        Status::Dropped { cause, .. } => line("dropped", &[], Some(cause)),
        Status::Waiting { attempt, wait, last_failure, .. } => {
            line("waiting", &[field("attempt", (*attempt).into()), field("nextMs", millis(wait))], last_failure.as_deref());
        }
        Status::Trying { attempt, limit } => {
            line("attempt", &[field("attempt", (*attempt).into()), field("deadlineMs", millis(limit))], None)
        }
        Status::Abandoned { permanent, attempts, cause, .. } => {
            line("abandoned", &[field("attempts", (*attempts).into()), field("permanent", (*permanent).into())], Some(cause));
        }
    }
    let level = if matches!(status, Status::Dropped { .. } | Status::Abandoned { .. }) { Level::Warn } else { Level::Info };
    state.log.write(level, &format!("[{id}] {status:?}"));

    out["steamID"] = id.into();
    out["activeIds"] = (state.active() == id).into();
    out["limitValue"] = state.reconnect_limit().into();
    emit(app, "engine:status", out);
    if let Status::Connected { .. } = status {
        jobs::connection_changed(app, id);
    }

    if let Status::Abandoned { permanent, attempts, cause, eresult } = status {
        if token_dead(*eresult) {
            needs_login(app, id, *eresult);
            return;
        }
        let text = if *permanent { "Steam oturumu kapandı, yeniden bağlanılmıyor." } else { "Yeniden bağlanma denemeleri bitti." };
        let feed = json!({ "kind": "error", "title": "Steam Bağlantısı", "text": text, "status": "Hata" });
        let event = json!({ "typeName": "connectionAbandoned", "permanent": permanent, "attemptCount": attempts, "cause": cause, "feedEntry": feed });
        account_event(app, id, event);
    }
}

// ---- starting and ending ----

/// The account on screen connects while the page is still being drawn.
pub fn connect_early(app: &AppHandle) {
    let id = app.state::<App>().active();
    if !id.is_empty() {
        let app = app.clone();
        crate::host::async_runtime::spawn(async move { connect(&app, &id).await });
    }
}

/// The network needs a moment after the computer wakes up.
pub fn computer_woke(app: &AppHandle) {
    let app = app.clone();
    crate::host::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        for (_, engine) in app.state::<App>().engines() {
            engine.computer_woke();
        }
    });
}

pub fn disconnect_all(app: &AppHandle) {
    let state = app.state::<App>();
    let ids: Vec<String> = state.slots.lock().unwrap().keys().cloned().collect();
    ids.iter().for_each(|id| jobs::stop_all(app, id));
    let ended: Vec<Slot> = state.slots.lock().unwrap().drain().map(|(_, slot)| slot).collect();
    ended.iter().filter_map(|s| s.engine.as_ref()).for_each(|e| e.log_off());
    state.save_pending();
    state.set_active("");
}

fn end(app: &AppHandle, id: &str) -> bool {
    let state = app.state::<App>();
    jobs::stop_all(app, id);
    let slot = state.slots.lock().unwrap().remove(id);
    let found = slot.is_some();
    if let Some(engine) = slot.and_then(|s| s.engine) {
        engine.log_off();
    }
    found
}

/// After a sign-in for an account whose token was dead.
pub async fn signed_in_again(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let Some(entry) = state.account(id) else { return };
    state.log.connection(id, "signedIn", &[], None);
    // session.json holds the account on screen: a restart would read the dead token
    let seal = state.settings.lock().unwrap().on("protectTokens");
    let active = state.active() == id;
    if active {
        let _ = accounts::set_active(&state.storage, &entry, seal);
    }
    if let Some(engine) = state.with_slot(id, |s| s.engine.take()) {
        engine.log_off();
    }
    let result = connect(app, id).await;
    let out =
        json!({ "steamID": id, "accountName": entry.account_name, "ok": result["ok"], "error": result["error"], "activeIds": active });
    emit(app, "accounts:relogged", out);
}

// ---- the messages of the pages ----

fn list(state: &App) -> Value {
    let active = state.active();
    let ids: Vec<String> = accounts::list(&state.storage).into_iter().map(|a| a.steam_id).collect();
    let running: HashMap<String, (bool, Value, Value, Value)> =
        ids.iter().map(|id| (id.clone(), state.with_jobs(id, |j| (j.running(), j.kinds().into(), j.detail(), j.finished())))).collect();
    let slots = state.slots.lock().unwrap();
    let row = |a: &Account| {
        let slot = slots.get(&a.steam_id);
        let (on, kinds, detail, finished) = running.get(&a.steam_id).cloned().unwrap_or((false, json!([]), json!([]), Value::Null));
        json!({
            "steamID": a.steam_id,
            "accountName": a.account_name,
            "active": active == a.steam_id,
            "connected": slot.is_some_and(Slot::ready),
            "running": on,
            "jobs": kinds,
            "detail": detail,
            "finished": finished,
            "needsLogin": a.needs_login || a.token().is_none(),
        })
    };
    accounts::list(&state.storage).iter().map(row).collect()
}

async fn switch(app: &AppHandle, id: &str) -> Value {
    let state = app.state::<App>();
    let Some(entry) = state.account(id) else { return refused(NO_ACCOUNT) };
    let mine = state.switches.fetch_add(1, Ordering::Relaxed) + 1;
    // the account on screen stays until the new one is connected
    let result = connect(app, id).await;
    if state.switches.load(Ordering::Relaxed) != mine {
        return json!({ "ok": true, "superseded": true, "steamID": id });
    }
    if result["ok"] != true {
        return result;
    }
    show_account(state, &entry);
    // the price queue, its waiting and its request line were the old account's
    crate::market::account_changed(app);
    emit(app, "stats:changed", data::stats(state, id));
    jobs::send_status(app, id);
    json!({ "ok": true, "persona": result["persona"], "steamID": id, "softSwitch": true })
}

// The account on screen is also the one that opens at the next start
fn show_account(state: &App, entry: &Account) {
    state.set_active(&entry.steam_id);
    let seal = state.settings.lock().unwrap().on("protectTokens");
    let _ = accounts::set_active(&state.storage, entry, seal);
}

async fn remove(app: &AppHandle, id: &str) -> Value {
    let state = app.state::<App>();
    let was_active = state.active() == id;
    let seal = state.settings.lock().unwrap().on("protectTokens");
    let Ok(Some(left)) = accounts::remove(&state.storage, id, seal) else { return refused(NO_ACCOUNT) };
    end(app, id);
    crate::resume::forget(id);
    // otherwise the old lists would be back when the account is added again
    state.forget_data(id);
    if !was_active {
        return json!({ "ok": true, "softSwitch": true });
    }
    if let Some(next) = left.first() {
        show_account(state, next);
        connect(app, &next.steam_id).await;
        return json!({ "ok": true, "softSwitch": true });
    }
    crate::sign_out(app);
    json!({ "ok": true, "loggedOut": true })
}

async fn connect_all(app: &AppHandle) -> Value {
    let mut out = Vec::new();
    for a in accounts::list(&app.state::<App>().storage) {
        let r = connect(app, &a.steam_id).await;
        out.push(json!({
            "steamID": a.steam_id, "accountName": a.account_name, "ok": r["ok"], "error": r["error"], "needsLogin": r["needsLogin"] == true,
        }));
    }
    out.into()
}

fn waits_for_login(state: &App, id: &str) -> bool {
    state.with_slot(id, |s| s.needs_login) || state.account(id).is_some_and(|a| a.needs_login || a.token().is_none())
}

fn connection_status(state: &App) -> Value {
    let id = state.active();
    if id.is_empty() {
        return json!({ "condition": "none" });
    }
    if waits_for_login(state, &id) {
        return json!({ "condition": "abandoned", "permanent": true, "tokenInvalid": true, "needsLogin": true });
    }
    state.with_slot(&id, |s| match &s.engine {
        Some(e) if e.connected() => json!({ "condition": "connected", "ts": s.connected_at, "playingBlocked": e.playing_blocked() }),
        Some(e) if e.ended() => json!({ "condition": "none" }),
        Some(_) if s.status.is_object() => s.status.clone(),
        Some(_) => json!({ "condition": "connecting" }),
        None => json!({ "condition": "none" }),
    })
}

fn reconnect(state: &App) -> Value {
    let id = state.active();
    if waits_for_login(state, &id) {
        return asks_login(NEEDS_LOGIN);
    }
    match state.with_slot(&id, |s| s.engine.clone()) {
        Some(e) if e.connected() => json!({ "ok": true, "alreadyConnected": true }),
        Some(e) if !e.ended() => {
            e.reconnect();
            json!({ "ok": true })
        }
        _ => refused(NOT_CONNECTED),
    }
}

// Kept in the account's file: the next start shows it before Steam answers
fn keep_profile(state: &App, id: &str, part: Value) -> Value {
    let all = state.with_data(id, |r| {
        let mut all = r["profileInfo"].as_object().cloned().unwrap_or_default();
        all.extend(part.as_object().cloned().unwrap_or_default());
        r.insert("profileInfo".into(), Value::Object(all.clone()));
        all
    });
    state.save_data(id);
    Value::Object(all)
}

async fn profile(state: &App, what: &str) -> Value {
    let id = state.active();
    let Some(engine) = state.engine(&id) else { return refused(NOT_CONNECTED) };
    match what {
        "vanity" => {
            let vanity = engine.vanity().await;
            keep_profile(state, &id, json!({ "vanity": vanity }));
            json!({ "ok": true, "vanity": vanity })
        }
        "accountDetails" => match engine.details().await {
            Ok(d) => {
                let mut details = json!({
                    "country": d.country, "authedMachines": d.authed_computers, "limited": d.limited, "friends": d.friends, "groups": d.groups,
                    "memberSince": d.member_since, "realName": d.real_name, "location": d.location, "privacy": d.privacy, "hours2Weeks": d.hours_two_weeks,
                });
                // what Steam did not tell is not there at all
                if let Some(all) = details.as_object_mut() {
                    all.retain(|_, v| !v.is_null());
                }
                details["ts"] = now_ms().into();
                keep_profile(state, &id, json!({ "details": details }));
                json!({ "ok": true, "details": details })
            }
            Err(e) => refused(&state.explain(&e)),
        },
        _ => match engine.profile().await {
            Ok(p) => {
                let part = json!({ "steamID": id, "persona": p.name, "avatar": p.avatar, "level": p.level, "ts": now_ms() });
                json!({ "ok": true, "profile": keep_profile(state, &id, part) })
            }
            Err(e) => refused(&state.explain(&e)),
        },
    }
}

/// The messages about accounts and connections; `None` when it is none of them.
pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    let id = arg.as_str().unwrap_or_default();
    Some(match channel {
        "accounts:list" => list(state),
        "accounts:switch" => switch(app, id).await,
        "accounts:connectAll" => connect_all(app).await,
        "accounts:disconnect" if end(app, id) => json!({ "ok": true }),
        "accounts:disconnect" => refused("Hesap bağlı değil."),
        "accounts:remove" => remove(app, id).await,
        "accounts:relogin" => {
            let id = if id.is_empty() { state.active() } else { id.to_owned() };
            match state.account(&id) {
                Some(a) => window::open_relogin(app, &id, &a.account_name),
                None => refused(NO_ACCOUNT),
            }
        }
        "engine:connect" => match state.active() {
            id if id.is_empty() => refused("Oturum yok, tekrar giriş yap."),
            id => connect(app, &id).await,
        },
        "engine:reconnect" => reconnect(state),
        "engine:connectionStatus" => connection_status(state),
        "engine:profile" | "engine:vanity" | "engine:accountDetails" => profile(state, &channel[7..]).await,
        _ => return None,
    })
}

/// The name of a visibility as it is kept.
pub fn persona_name(value: &Value) -> Value {
    value.as_str().filter(|v| ["online", "away", "invisible"].contains(v)).unwrap_or("online").into()
}
