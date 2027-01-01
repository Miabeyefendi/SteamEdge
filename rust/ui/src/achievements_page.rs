//! The Achievements page of src/main/pages/achievements.html and js/achievements.js.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, TimeZone};
use gpui::{Context, Div, Entity, FontWeight, Subscription, Window, deferred, div, prelude::*, svg};
use gpui_component::input::{InputEvent, InputState};
use serde_json::{Value, json};

use crate::confirm::{Ask, Confirm};
use crate::kit::{self, Look, MONO, Room, px};
use crate::overview::fill;
use crate::shell::Shell;
use crate::{backend, images, now_ms};

const TITLE: &str = "Başarımlar";
const GAMES_SHOWN: usize = 200;
const FILTERS: [(&str, &str); 5] = [
    ("all", "Tüm başarımlar"),
    ("unlocked", "Açılanlar"),
    ("locked", "Kilitliler"),
    ("rare", "Nadir ve üstü"),
    ("ultrarare", "Ultra nadir"),
];
const SORTS: [(&str, &str); 4] =
    [("default", "Varsayılan sıra"), ("alpha", "Alfabetik (A-Z)"), ("rarity", "Nadirliğe göre"), ("date", "Tarihe göre")];

/// A bulk run: one achievement at a time, at the interval of the settings.
pub struct Run {
    pub done: usize,
    pub total: usize,
    pub note: String,
    stop: bool,
}

#[derive(Default)]
pub struct Achievements {
    game: Option<u64>,
    data: HashMap<u64, Value>,
    failed: Option<String>,
    loading: bool,
    picking: bool,
    list_view: bool,
    filter: &'static str,
    /// Empty until one is chosen here; the setting decides before that
    sort: &'static str,
    descending: bool,
    selected: Vec<String>,
    detail: Option<String>,
    busy: Vec<String>,
    pub run: Option<Run>,
    /// The heights of the rows as drawn, and what they were drawn for
    heights: Rc<RefCell<(String, Vec<f32>)>>,
    detail_height: Rc<Cell<f32>>,
}

pub struct AchievementInputs {
    game: Entity<InputState>,
    search: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl AchievementInputs {
    pub fn new(game_hint: String, search_hint: String, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let game = cx.new(|cx| InputState::new(window, cx).placeholder(game_hint));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint));
        let subscriptions = vec![
            cx.subscribe_in(&game, window, |shell, _, event: &InputEvent, _, cx| match event {
                InputEvent::Focus | InputEvent::Change => {
                    shell.achievements.picking = true;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    if let Some((id, _)) = shell.games_found(cx).first().cloned() {
                        shell.pick_game(id, cx);
                    }
                }
                InputEvent::Blur => {}
            }),
            cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self { game, search, _subscriptions: subscriptions }
    }
}

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn list_of(data: &Value) -> &[Value] {
    data["achievements"].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// The share of players who have it decides the rarity: 0 legendary .. 4 common.
fn tier(a: &Value) -> Option<usize> {
    a["rarityPct"].as_f64().map(|pct| [1.0, 5.0, 10.0, 25.0].iter().filter(|limit| pct >= **limit).count())
}

fn tier_name(tier: Option<usize>) -> &'static str {
    tier.map_or("Bilinmiyor", |t| ["Efsanevi", "Ultra Nadir", "Nadir", "Sıra Dışı", "Yaygın"][t])
}

/// The list as the page shows it: filtered, searched and sorted.
fn shown(list: &[Value], filter: &str, query: &str, sort: &str, descending: bool) -> Vec<Value> {
    let query = query.to_lowercase();
    let mut out: Vec<Value> = list
        .iter()
        .filter(|a| match filter {
            "unlocked" => a["achieved"] == true,
            "locked" => a["achieved"] != true,
            "rare" => tier(a).is_some_and(|t| t <= 2),
            "ultrarare" => tier(a).is_some_and(|t| t <= 1),
            _ => true,
        })
        .filter(|a| {
            query.is_empty() || text(&a["name"]).to_lowercase().contains(&query) || text(&a["desc"]).to_lowercase().contains(&query)
        })
        .cloned()
        .collect();
    let rarity = |a: &Value| a["rarityPct"].as_f64().unwrap_or(101.0);
    match sort {
        "alpha" => out.sort_by_key(|a| text(&a["name"]).to_lowercase()),
        "rarity" => out.sort_by(|a, b| rarity(a).total_cmp(&rarity(b))),
        // the latest first
        "date" => out.sort_by_key(|a| std::cmp::Reverse(number(&a["unlockTime"]))),
        _ => out.sort_by_key(|a| a["achieved"] != true),
    }
    if descending && sort != "default" && !sort.is_empty() {
        out.reverse();
    }
    out
}

impl Shell {
    fn ach_sort(&self) -> &str {
        if !self.achievements.sort.is_empty() {
            return self.achievements.sort;
        }
        self.cards.settings["achOrder"].as_str().filter(|s| !s.is_empty()).unwrap_or("default")
    }

    fn ach_data(&self) -> Option<&Value> {
        self.achievements.data.get(&self.achievements.game?)
    }

    fn ach_list(&self, cx: &Context<Self>) -> Vec<Value> {
        let Some(data) = self.ach_data() else { return Vec::new() };
        let query = self.achievement_inputs.search.read(cx).value();
        shown(list_of(data), self.achievements.filter, query.trim(), self.ach_sort(), self.achievements.descending)
    }

    fn ach_game_name(&self, id: u64) -> String {
        self.overview
            .owned
            .iter()
            .flatten()
            .find(|g| g["appid"] == id)
            .and_then(|g| g["name"].as_str())
            .map_or_else(|| format!("App {id}"), str::to_owned)
    }

    /// Unlocked, total and the name of the picked game.
    pub fn achievements_summary(&self) -> Option<(u64, u64, String)> {
        let data = self.ach_data().filter(|d| d.is_object())?;
        Some((number(&data["unlocked"]), number(&data["total"]), self.ach_game_name(self.achievements.game?)))
    }

    pub fn picked_achievements_game(&self) -> u64 {
        self.achievements.game.unwrap_or(0)
    }

    /// Games with achievements that match the box, favorites first.
    fn games_found(&self, cx: &Context<Self>) -> Vec<(u64, String)> {
        let typed = self.achievement_inputs.game.read(cx).value().trim().to_lowercase();
        // the name of the picked game in the box is not a search
        let picked = self.achievements.game.map(|id| self.ach_game_name(id).to_lowercase());
        let query = if Some(&typed) == picked.as_ref() { String::new() } else { typed };
        let favorites = self.favorites();
        let mut found: Vec<(u64, String)> = self
            .overview
            .owned
            .iter()
            .flatten()
            .filter(|g| g["hasStats"] == true)
            .map(|g| (number(&g["appid"]), text(&g["name"]).to_owned()))
            .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query))
            .collect();
        found.sort_by_key(|(id, _)| !favorites.contains(id));
        found
    }

    fn pick_game(&mut self, id: u64, cx: &mut Context<Self>) {
        let a = &mut self.achievements;
        a.game = Some(id);
        a.picking = false;
        a.detail = None;
        a.selected.clear();
        a.busy.clear();
        a.failed = None;
        a.loading = !a.data.contains_key(&id);
        if a.loading {
            self.read_achievements(id, false, cx);
        }
        cx.notify();
    }

    fn read_achievements(&mut self, id: u64, fresh: bool, cx: &mut Context<Self>) {
        let asked = backend::call(&self.app, "engine:achievements", json!({ "appid": id, "freshFlag": fresh }));
        cx.spawn(async move |shell, cx| {
            let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| {
                let a = &mut shell.achievements;
                if a.game == Some(id) {
                    a.loading = false;
                }
                if reply["ok"] == true {
                    a.data.insert(id, reply["data"].clone());
                } else if a.game == Some(id) {
                    a.failed = Some(reply["error"].as_str().unwrap_or("Başarımlar okunamadı.").to_owned());
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Writes the state of one achievement into what is on screen.
    fn mark(&mut self, game: u64, api: &str, achieved: bool) {
        let Some(data) = self.achievements.data.get_mut(&game) else { return };
        let Some(list) = data["achievements"].as_array_mut() else { return };
        if let Some(a) = list.iter_mut().find(|a| a["apiName"] == api) {
            a["achieved"] = json!(achieved);
            if achieved && number(&a["unlockTime"]) == 0 {
                a["unlockTime"] = json!(now_ms());
            }
        }
        let open = list.iter().filter(|a| a["achieved"] == true).count();
        data["unlocked"] = json!(open);
    }

    fn achievement(&self, api: &str) -> Option<&Value> {
        list_of(self.ach_data()?).iter().find(|a| a["apiName"] == api)
    }

    fn name_of(&self, game: u64, api: &str) -> String {
        self.achievements
            .data
            .get(&game)
            .and_then(|d| list_of(d).iter().find(|a| a["apiName"] == api))
            .map_or_else(|| api.to_owned(), |a| text(&a["name"]).to_owned())
    }

    fn log_change(&mut self, game: u64, api: &str, unlock: bool, account: &str, cx: &mut Context<Self>) {
        let entry = json!({ "appid": game, "game": self.ach_game_name(game), "apiName": api, "name": self.name_of(game, api),
                            "unlock": unlock, "steamID": account });
        self.tell("state:achLog", entry, cx);
    }

    fn ask_toggle(&mut self, api: String, cx: &mut Context<Self>) {
        let Some(a) = self.achievement(&api) else { return };
        if self.achievements.run.is_some() || self.achievements.busy.contains(&api) {
            return;
        }
        let tr = |s: &str| self.dictionary.t(s);
        let unlock = a["achieved"] != true;
        if self.cards.settings["achConfirmSingle"] == false {
            self.toggle_achievement(api, unlock, cx);
            return;
        }
        let title = format!("{} {}", tr(if unlock { "Açılacak:" } else { "Kilitlenecek:" }), text(&a["name"]));
        let body = if unlock {
            tr("Bu işlem Steam hesabını kalıcı olarak değiştirir ve profilinde arkadaşlarına görünür.")
        } else {
            tr("Bu işlem Steam hesabını kalıcı olarak değiştirir.")
        };
        self.confirm = Some(Confirm {
            tag: if unlock { "Başarım Aç" } else { "Başarım Kilitle" },
            danger: !unlock,
            title,
            body,
            ask: Some(Ask::Toggle(api, unlock)),
        });
        cx.notify();
    }

    pub fn toggle_achievement(&mut self, api: String, unlock: bool, cx: &mut Context<Self>) {
        let Some(game) = self.achievements.game else { return };
        let before = self.achievement(&api).map(|a| (a["achieved"] == true, a["unlockTime"].clone()));
        let Some((was, time)) = before else { return };
        let account = self.account_id();
        // shown at once and taken back if Steam says no
        self.mark(game, &api, unlock);
        self.achievements.busy.push(api.clone());
        let arg = json!({ "appid": game, "changes": [{ "apiName": api, "unlock": unlock }], "steamID": account });
        let asked = backend::call(&self.app, "engine:setAchievements", arg);
        cx.spawn(async move |shell, cx| {
            let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| {
                shell.achievements.busy.retain(|x| *x != api);
                if reply["ok"] != true {
                    shell.mark(game, &api, was);
                    if let Some(list) = shell.achievements.data.get_mut(&game).and_then(|d| d["achievements"].as_array_mut())
                        && let Some(a) = list.iter_mut().find(|a| a["apiName"] == api.as_str())
                    {
                        a["unlockTime"] = time;
                    }
                    let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Steam isteği reddetti."));
                    let title = shell.dictionary.t("Başarım değiştirilemedi");
                    shell.confirm = Some(Confirm { tag: "Hata", danger: true, title, body: why, ask: None });
                } else {
                    shell.achievements.selected.retain(|x| *x != api);
                    shell.log_change(game, &api, unlock, &account, cx);
                    let name = shell.name_of(game, &api);
                    let title = shell.dictionary.t(if unlock { "Başarım Açıldı" } else { "Başarım Kilitlendi" });
                    shell.notify("notifyAch", title, name.clone(), cx);
                    let said = format!("{} · {name}", shell.ach_game_name(game));
                    shell.push_feed(if unlock { "Başarım açıldı" } else { "Başarım kilitlendi" }, &said, "Başarılı", cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The seconds between two unlocks of a run.
    fn base_delay(&self) -> u64 {
        self.cards.settings["achDelay"].as_f64().filter(|v| *v > 0.0).map_or(15, |v| v as u64)
    }

    /// Milliseconds between two achievements of a run.
    pub fn achievement_pause(&self) -> u64 {
        self.base_delay() * 1000
    }

    fn delay_words(&self, seconds: u64) -> String {
        let unit = |value: String, unit: &str| fill(self.dictionary.t(&format!("# {unit}")), &[value]);
        if seconds < 60 {
            return unit(seconds.to_string(), "saniye");
        }
        let minutes = (seconds + 30) / 60;
        if minutes < 60 {
            return unit(minutes.to_string(), "dakika");
        }
        let hours = if minutes.is_multiple_of(60) { (minutes / 60).to_string() } else { format!("{:.1}", minutes as f64 / 60.0) };
        unit(hours, "saat")
    }

    /// Milliseconds to the next unlock: exact without safe mode, spread around the interval with it.
    fn next_delay(&self) -> u64 {
        let base = self.base_delay() * 1000;
        if self.cards.settings["achSafeMode"] == false {
            return base.max(250);
        }
        let factor =
            if self.cards.settings["achSpread"] == true { 0.4 + rand::random::<f64>() * 1.2 } else { 0.6 + rand::random::<f64>() * 0.8 };
        ((base as f64 * factor) as u64).max(250)
    }

    /// What a bulk action would change: the selection, or what the filter shows. The second number counts the protected ones.
    fn targets(&self, unlock: bool, cx: &Context<Self>) -> (Vec<String>, usize) {
        let pool = if self.achievements.selected.is_empty() {
            self.ach_list(cx)
        } else {
            let list = self.ach_data().map(list_of).unwrap_or_default();
            list.iter().filter(|a| self.achievements.selected.iter().any(|s| a["apiName"] == s.as_str())).cloned().collect()
        };
        let goals: Vec<&Value> = pool.iter().filter(|a| (a["achieved"] == true) != unlock).collect();
        let protected = goals.iter().filter(|a| a["protectedFlag"] == true).count();
        (goals.iter().filter(|a| a["protectedFlag"] != true).map(|a| text(&a["apiName"]).to_owned()).collect(), protected)
    }

    fn ask_bulk(&mut self, unlock: bool, cx: &mut Context<Self>) {
        if self.achievements.run.is_some() {
            return;
        }
        let (targets, protected) = self.targets(unlock, cx);
        let tr = |s: &str| self.dictionary.t(s);
        if targets.is_empty() {
            if protected > 0 {
                let body = fill(
                    tr(
                        "# başarım oyun tarafından korunuyor. Steam bunları yalnızca oyunun kendi sunucusundan kabul eder; bu yüzden uygulamadan açılamazlar.",
                    ),
                    &[protected.to_string()],
                );
                self.confirm =
                    Some(Confirm { tag: "Bilgi", danger: false, title: tr("Bu başarımlar dışarıdan açılamaz"), body, ask: None });
            } else {
                let why = tr("Değiştirilecek başarım yok.");
                self.toast(&why, false, cx);
            }
            cx.notify();
            return;
        }
        let count = targets.len().to_string();
        let title = fill(tr(if unlock { "# başarım açılacak" } else { "# başarım kilitlenecek" }), &[count]);
        let every = self.delay_words(self.base_delay());
        let mut lines = vec![
            tr(if self.achievements.selected.is_empty() {
                "İşlem şu anki filtreye uyan başarımlara uygulanacak."
            } else {
                "İşlem seçtiğin başarımlara uygulanacak."
            }),
            tr("Bu işlem Steam hesabını kalıcı olarak değiştirir."),
        ];
        if protected > 0 {
            lines.push(String::new());
            lines.push(fill(tr("# başarım oyun tarafından korunduğu için atlanacak."), &[protected.to_string()]));
        }
        lines.push(String::new());
        let pace = if self.cards.settings["achSafeMode"] == false {
            "Aralık: #. Güvenli mod kapalı; aralık aynen uygulanır, eşit aralıklı açılışlar profilde göze çarpar."
        } else {
            "Aralık: #. Güvenli mod açık; aralık her açılışta rastgele sapar, sabit bir ritim oluşmaz."
        };
        lines.push(fill(tr(pace), &[every]));
        lines.push(fill(tr("Toplam süre yaklaşık #."), &[self.delay_words(targets.len() as u64 * self.base_delay())]));
        self.confirm = Some(Confirm {
            tag: if unlock { "Toplu Aç" } else { "Toplu Kilitle" },
            danger: !unlock,
            title,
            body: lines.join("\n"),
            ask: Some(Ask::Bulk(targets, unlock)),
        });
        cx.notify();
    }

    /// One at a time, on the game and account the run was started for.
    pub fn run_bulk(&mut self, targets: Vec<String>, unlock: bool, cx: &mut Context<Self>) {
        let Some(game) = self.achievements.game else { return };
        if self.achievements.run.is_some() {
            return;
        }
        let account = self.account_id();
        let total = targets.len();
        self.achievements.busy = targets.clone();
        self.achievements.run = Some(Run { done: 0, total, note: self.dictionary.t("başlıyor"), stop: false });
        cx.spawn(async move |shell, cx| {
            let (mut done, mut failed, mut in_a_row) = (0usize, Vec::<String>::new(), 0);
            let stopped = |shell: &Shell| shell.achievements.run.as_ref().is_none_or(|r| r.stop);
            'run: for (at, api) in targets.iter().enumerate() {
                let (mut silent, mut waited) = (0, 0);
                let reply = loop {
                    let asked = shell.update(cx, |shell, cx| {
                        if stopped(shell) {
                            return None;
                        }
                        let note = format!("{} {}", shell.dictionary.t("gönderiliyor:"), shell.name_of(game, api));
                        shell.note(at, note, cx);
                        let arg = json!({ "appid": game, "changes": [{ "apiName": api, "unlock": unlock }], "steamID": account });
                        Some(backend::call(&shell.app, "engine:setAchievements", arg))
                    });
                    let Ok(Some(asked)) = asked else { break 'run };
                    let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
                    let not_connected = reply["notConnected"] == true;
                    if !not_connected && reply["ok"] != true {
                        silent += 1;
                    }
                    if reply["ok"] == true || reply["refused"] == true || silent >= 3 || waited >= 600 {
                        break reply;
                    }
                    // a write that got no answer is sent again; without a connection the run waits for it
                    let _ = shell.update(cx, |shell, cx| {
                        let note = shell.dictionary.t("Steam bağlantısı bekleniyor...");
                        shell.note(at, note, cx);
                    });
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    if not_connected {
                        waited += 5;
                    }
                };
                let delay = shell.update(cx, |shell, cx| {
                    shell.achievements.busy.retain(|x| x != api);
                    if reply["ok"] == true {
                        done += 1;
                        in_a_row = 0;
                        shell.mark(game, api, unlock);
                        shell.log_change(game, api, unlock, &account, cx);
                    } else {
                        in_a_row += 1;
                        let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Steam isteği reddetti."));
                        failed.push(format!("  · {}: {why}", shell.name_of(game, api)));
                    }
                    if let Some(run) = &mut shell.achievements.run {
                        run.done = at + 1;
                    }
                    cx.notify();
                    shell.next_delay()
                });
                let Ok(delay) = delay else { return };
                if in_a_row >= 3 || at + 1 == total {
                    break;
                }
                let end = now_ms() + delay;
                loop {
                    let left = end.saturating_sub(now_ms());
                    let stop = shell.update(cx, |shell, cx| {
                        let wait = fill(shell.dictionary.t("# sn"), &[left.div_ceil(1000).to_string()]);
                        let note = fill(shell.dictionary.t("sıradaki # sonra"), &[wait]);
                        shell.note(at + 1, note, cx);
                        stopped(shell)
                    });
                    if stop.unwrap_or(true) {
                        break 'run;
                    }
                    if left == 0 {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_millis(left.min(250))).await;
                }
            }
            let _ = shell.update(cx, |shell, cx| shell.bulk_done(game, unlock, done, failed, in_a_row >= 3, cx));
        })
        .detach();
        cx.notify();
    }

    fn note(&mut self, done: usize, note: String, cx: &mut Context<Self>) {
        if let Some(run) = &mut self.achievements.run {
            (run.done, run.note) = (done, note);
            cx.notify();
        }
    }

    pub fn stop_bulk(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = &mut self.achievements.run {
            run.stop = true;
            run.note = self.dictionary.t("durduruluyor...");
            cx.notify();
        }
    }

    fn bulk_done(&mut self, game: u64, unlock: bool, done: usize, failed: Vec<String>, gave_up: bool, cx: &mut Context<Self>) {
        let stopped = self.achievements.run.take().is_some_and(|r| r.stop);
        self.achievements.selected.clear();
        self.achievements.busy.clear();
        // read again: what Steam kept is what the page shows
        if done > 0 {
            self.read_achievements(game, true, cx);
        }
        let tr = |s: &str| self.dictionary.t(s);
        let summary = if failed.is_empty() {
            fill(tr("# başarım"), &[done.to_string()])
        } else {
            fill(tr("# başarılı, # hata"), &[done.to_string(), failed.len().to_string()])
        };
        if !failed.is_empty() {
            let mut lines = Vec::new();
            if gave_up {
                lines.extend([tr("Üst üste 3 hata alındı, işlem durduruldu."), String::new()]);
            } else if stopped {
                lines.extend([tr("İşlemi sen durdurdun."), String::new()]);
            }
            lines.push(tr("Hatalar:"));
            lines.extend(failed.iter().take(4).cloned());
            if failed.len() > 4 {
                lines.push(format!("  · {}", fill(tr("ve # tane daha"), &[(failed.len() - 4).to_string()])));
            }
            lines.extend([String::new(), tr("Bazı başarımlar oyun içi ilerlemeye bağlıdır ve doğrudan açılamaz; Steam bunları reddeder.")]);
            let title = fill(tr("# başarılı, # başarısız"), &[done.to_string(), failed.len().to_string()]);
            self.confirm = Some(Confirm { tag: "Sonuç", danger: true, title, body: lines.join("\n"), ask: None });
        }
        let title = tr(if unlock { "Başarımlar Açıldı" } else { "Başarımlar Kilitlendi" });
        let said = format!("{} · {summary}", self.ach_game_name(game));
        let failed = !failed.is_empty();
        self.notify("notifyAch", title, summary, cx);
        let heading = if unlock { "Toplu başarım açma" } else { "Toplu başarım kilitleme" };
        self.push_feed(heading, &said, if failed { "Hata" } else { "Başarılı" }, cx);
        cx.notify();
    }

    fn date(&self, a: &Value) -> String {
        if a["achieved"] != true {
            return "-".into();
        }
        match number(&a["unlockTime"]) {
            0 => self.dictionary.t("bilinmiyor"),
            at => self.local_date(at),
        }
    }

    pub fn local_date(&self, at: u64) -> String {
        let format = match self.language.as_str() {
            "en" => "%-m/%-d/%Y",
            "zh" => "%Y/%-m/%-d",
            _ => "%d.%m.%Y",
        };
        Local.timestamp_millis_opt(at as i64).single().map(|d| d.format(format).to_string()).unwrap_or_default()
    }

    fn rarity_words(&self, a: &Value) -> String {
        let Some(pct) = a["rarityPct"].as_f64() else { return "?".into() };
        let mut out = format!("{pct:.1}");
        match self.language.as_str() {
            "en" | "zh" => format!("{out}%"),
            "de" | "es" | "ru" => format!("{}%", out.replace('.', ",")),
            _ => {
                out = out.replace('.', ",");
                format!("%{out}")
            }
        }
    }

    pub fn achievements_page(&mut self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let [top, right, bottom, left] = room.around();
        // the head stands a little higher than on the other pages
        let top = top - if room.compact { 2.0 } else { 4.0 };
        let handle = self.selects.handle("achievements");
        let bar_space = if kit::scrolls(&handle) { 12.0 / kit::zoom() } else { 0.0 };
        let wide = room.page - left - right - bar_space;
        let aside = if room.narrow() { 0.0 } else { room.column(280.0) };
        let main_width = if room.narrow() { wide } else { wide - aside - 14.0 };
        let columns = if self.achievements.list_view { 1 } else { (((main_width + 12.0) / 312.0) as usize).max(1) };

        // where the cards begin, as drawn the last time
        let zoom = kit::zoom();
        let gone = f32::from(-handle.offset().y) / zoom;
        let body = handle.bounds_for_item(4);
        let (start, tall) =
            body.map_or((320.0, room.h), |b| (f32::from(b.top() - handle.bounds().top()) / zoom, f32::from(b.size.height) / zoom));
        let data = self.ach_data().cloned();
        let count = match &data {
            Some(d) if d.is_object() && !self.achievements.loading => {
                let shown = self.ach_list(cx).len().to_string();
                fill(self.dictionary.t("# / # başarım"), &[shown, d["total"].to_string()])
            }
            _ if self.achievements.game.is_none() => self.dictionary.t("Oyun seçilmedi"),
            _ => "-".into(),
        };
        let main = self.ach_main(room, gone - start, columns, (main_width * 10.0) as u32, cx);
        let detail = self.ach_detail();
        let cards =
            if room.narrow() {
                div().flex().flex_col().gap(px(14.0)).child(detail).child(main)
            } else {
                // the panel stays in sight while the cards scroll
                let seen = self.achievements.detail_height.clone();
                let down = (gone + top + 12.0 - start).min(tall - seen.get()).max(0.0);
                let panel = detail.max_h(px(room.h - 150.0));
                let panel =
                    div().w(px(aside)).flex_shrink_0().mt(px(down)).child(panel).on_children_prepainted(move |bounds, _, _| {
                        seen.set(bounds.first().map_or(0.0, |b| f32::from(b.size.height) / zoom))
                    });
                div().flex().items_start().gap(px(14.0)).child(div().flex_1().min_w_0().child(main)).child(panel)
            };
        let inside = div()
            .pt(px(top))
            .pr(px(right))
            .pb(px(bottom))
            .pl(px(left))
            .flex()
            .flex_col()
            .gap(px(room.gap(18.0)))
            .child(self.ach_head(room, data.as_ref()).flex_shrink_0())
            .child(self.ach_progress(data.as_ref()).flex_shrink_0())
            .child(self.ach_filters(window, cx).flex_shrink_0())
            .child(div().flex_shrink_0().font_family(MONO).text_size(px(12.0)).text_color(t.off).child(count))
            .child(cards.flex_shrink_0())
            // the bar lies over the page: at the end its room is kept under the cards
            .child(div().id("ach-room").flex_shrink_0().invisible().child(self.ach_bar(cx)));
        div()
            .relative()
            .flex()
            .flex_col()
            .child(kit::scroll("achievements", &handle, inside).flex_1())
            .child(div().absolute().left(px(left)).right(px(right + bar_space)).bottom(px(bottom)).child(self.ach_bar(cx)))
    }

    /// The title and the counters.
    fn ach_head(&self, room: Room, data: Option<&Value>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let total = data.map(|d| number(&d["total"]));
        let unlocked = data.map(|d| number(&d["unlocked"]));
        let locked = data.map(|d| number(&d["total"]) - number(&d["unlocked"]));
        let rare = data.map(|d| list_of(d).iter().filter(|a| tier(a).is_some_and(|x| x <= 2)).count() as u64);
        let mut figures = div().flex().flex_wrap().items_center().gap(px(26.0));
        for (name, value, color) in
            [("Toplam Başarım", total, t.title), ("Açılan", unlocked, t.ok), ("Kilitli", locked, t.warn), ("Nadir ve Üstü", rare, t.info)]
        {
            figures = figures.child(self.ach_figure(name, value.map_or_else(|| "-".to_owned(), |v| v.to_string()), color));
        }
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap(px(20.0))
            .child(kit::title(t, room, &tr("Başarım Yöneticisi"), tr(TITLE)))
            .child(figures)
    }

    pub fn ach_figure(&self, name: &str, value: String, color: gpui::Rgba) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(kit::label(self.theme, self.dictionary.t(name), 0.14))
            .child(div().font_family(MONO).text_size(px(16.0)).font_weight(FontWeight::BOLD).text_color(color).child(value))
    }

    /// The progress of the picked game.
    fn ach_progress(&self, data: Option<&Value>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let (total, open) = data.map_or((0, 0), |d| (number(&d["total"]), number(&d["unlocked"])));
        let share = if total > 0 { open as f32 / total as f32 } else { 0.0 };
        let game = self.achievements.game;
        let cover = match game {
            Some(id) => kit::cover(t, id, 97.0, 45.0, 10.0),
            None => kit::striped(t, 10.0).w(px(97.0)).h(px(45.0)).flex_shrink_0(),
        };
        let said = if data.is_some() { fill(tr("# / # açıldı"), &[open.to_string(), total.to_string()]) } else { "-".into() };
        let percent = if data.is_some() { self.percent(format!("{:.0}", (share * 100.0).round())) } else { "-".into() };
        kit::panel(t)
            .px(px(22.0))
            .py(px(20.0))
            .flex()
            .items_center()
            .gap(px(28.0))
            .child(cover)
            .child(
                div().min_w(px(200.0)).flex().flex_col().gap(px(5.0)).child(kit::label(t, tr("Genel İlerleme"), 0.14)).child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.title)
                        .child(game.map_or_else(|| tr("Oyun seçilmedi"), |id| self.ach_game_name(id))),
                ),
            )
            .child(kit::upright(t, 40.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .font_family(MONO)
                    .child(
                        div().flex().items_end().justify_between().child(div().text_size(px(12.0)).text_color(t.muted).child(said)).child(
                            div()
                                .text_size(px(22.0))
                                .line_height(px(22.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.title)
                                .child(percent),
                        ),
                    )
                    .child(kit::progress(t, 8.0, share, t.info)),
            )
    }

    /// The games under the box they are searched in.
    fn ach_games(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let found = self.games_found(cx);
        let favorites = self.favorites();
        let stars = self.feature("featFavorites");
        let mut list = div().p(px(6.0)).flex().flex_col().text_size(px(12.0));
        if found.is_empty() {
            let why = if self.overview.owned.is_none() { "Kütüphane yükleniyor…" } else { "Eşleşen oyun yok" };
            list = list.child(div().px(px(12.0)).py(px(10.0)).text_color(t.off).child(tr(why)));
        }
        let handle = self.selects.handle("ach-found");
        let many = found.len().min(GAMES_SHOWN);
        let (range, before, after) = kit::on_screen(&handle, 6.0, many, 41.0, 280.0);
        list = list.child(div().flex_shrink_0().h(px(before)));
        for (id, name) in found[range].iter().cloned() {
            let on = self.achievements.game == Some(id);
            list = list.child(
                div()
                    .id(("ach-game", id as usize))
                    .h(px(41.0))
                    .px(px(9.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(9.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.selected))
                    .hover(move |s| s.bg(t.selected))
                    .child(kit::cover(t, id, 54.0, 25.0, 6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if on { t.title } else { t.text })
                            .child(name),
                    )
                    .when(on, |d| d.child(div().font_family(MONO).text_color(t.ok).child("✓")))
                    .when(stars, |d| {
                        let favorite = favorites.contains(&id);
                        d.child(kit::star(t, ("ach-star", id as usize), favorite).on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.toggle_favorite(id, cx);
                        })))
                    })
                    .on_click(cx.listener(move |s, _, window, cx| {
                        let name = s.ach_game_name(id);
                        s.achievement_inputs.game.update(cx, |input, cx| input.set_value(name, window, cx));
                        s.pick_game(id, cx);
                    })),
            );
        }
        list = list.child(div().flex_shrink_0().h(px(after)));
        if found.len() > GAMES_SHOWN {
            let more = fill(tr("# oyun daha var; aramayı daralt."), &[(found.len() - GAMES_SHOWN).to_string()]);
            list = list.child(div().px(px(10.0)).py(px(8.0)).text_color(t.off).child(more));
        }
        kit::panel(t).occlude().shadow_2xl().flex().flex_col().child(kit::scroll("ach-found", &handle, list).max_h(px(280.0)))
    }

    /// The game picker, the search, the filter, the order and the view.
    fn ach_filters(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let a = &self.achievements;
        let mut game_box = div()
            .id("ach-games")
            .relative()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(300.0))
            .min_w(px(230.0))
            .child(kit::text_field(t, &self.achievement_inputs.game, window, cx).pr(px(18.0)))
            .child(svg().path("down.svg").absolute().right(px(11.0)).top(px(12.0)).size(px(12.0)).text_color(t.muted));
        if a.picking {
            let list = div().absolute().top(px(42.0)).left_0().w_full().child(self.ach_games(cx));
            game_box = game_box.child(deferred(list).with_priority(1)).on_mouse_down_out(cx.listener(|s, _, window, cx| {
                s.achievements.picking = false;
                // a half typed search gives way to the picked game
                if let Some(id) = s.achievements.game {
                    let name = s.ach_game_name(id);
                    s.achievement_inputs.game.update(cx, |input, cx| input.set_value(name, window, cx));
                }
                cx.notify();
            }));
        }
        let words = |list: &[(&str, &str)]| list.iter().map(|(id, text)| ((*id).to_owned(), tr(text))).collect::<Vec<_>>();
        let sort = self.ach_sort().to_owned();
        let filter = if a.filter.is_empty() { "all" } else { a.filter };
        let look = Look::open(t);
        let filters = self.select("ach-filter", look, filter, words(&FILTERS), cx, |s, id, _, cx| {
            s.achievements.filter = FILTERS.iter().find(|(key, _)| *key == id).map_or("all", |(key, _)| key);
            cx.notify();
        });
        let sorts = self.select("ach-sort", look, &sort, words(&SORTS), cx, |s, id, _, cx| {
            s.achievements.sort = SORTS.iter().find(|(key, _)| *key == id).map_or("default", |(key, _)| key);
            cx.notify();
        });
        let plain = sort == "default";
        let direction = div()
            .id("ach-direction")
            .w(px(34.0))
            .h(px(36.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(if plain { t.line_strong } else { t.brand_line })
            .child(svg().path(if a.descending { "arrow-down.svg" } else { "arrow-up.svg" }).size(px(14.0)).text_color(if plain {
                t.off
            } else {
                t.title
            }))
            .tooltip(self.tip(if a.descending { "Azalan sıra" } else { "Artan sıra" }))
            .when(plain, |d| d.opacity(0.4))
            .when(!plain, |d| {
                d.cursor_pointer().hover(move |s| s.border_color(t.brand_line)).on_click(cx.listener(|s, _, _, cx| {
                    s.achievements.descending = !s.achievements.descending;
                    cx.notify();
                }))
            });
        let view = |id: &'static str, list: bool, cx: &mut Context<Self>| {
            let on = a.list_view == list;
            kit::segment_icon(t, id, if list { "list.svg" } else { "grid.svg" }, on).on_click(cx.listener(move |s, _, _, cx| {
                s.achievements.list_view = list;
                cx.notify();
            }))
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(game_box)
            .child(div().flex_shrink(1.0).flex_basis(px(220.0)).min_w(px(160.0)).child(kit::search_field(
                t,
                &self.achievement_inputs.search,
                window,
                cx,
            )))
            .child(filters.min_w(px(156.0)))
            .child(sorts.min_w(px(156.0)))
            .child(direction)
            .child(kit::segments(t).flex_shrink_0().child(view("ach-grid", false, cx)).child(view("ach-list", true, cx)))
            .child(kit::small(t, "ach-reset", tr("Sıfırla")).h(px(36.0)).px(px(14.0)).on_click(cx.listener(|s, _, window, cx| {
                s.achievements.filter = "all";
                s.achievements.sort = "default";
                s.achievements.descending = false;
                s.achievements.selected.clear();
                s.achievement_inputs.search.update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            })))
    }

    /// The cards or rows. `gone` is how far their top is above what can be seen.
    fn ach_main(&self, room: Room, gone: f32, columns: usize, width: u32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let a = &self.achievements;
        let Some(game) = a.game else {
            return kit::empty(t, tr("Oyun seçilmedi"), tr("Yukarıdaki listeden başarımlarını yönetmek istediğin oyunu seç."));
        };
        if a.loading {
            return div().p(px(20.0)).text_size(px(12.0)).text_color(t.muted).child(tr("Başarımlar Steam'den çekiliyor..."));
        }
        if let Some(why) = &a.failed {
            return kit::empty(t, tr("Başarımlar yüklenemedi"), tr(why)).border_color(t.danger).child(
                kit::primary(t, "ach-retry", tr("Tekrar Dene"), true).on_click(cx.listener(move |s, _, _, cx| s.pick_game(game, cx))),
            );
        }
        if self.ach_data().is_none_or(|d| !d.is_object()) {
            return kit::empty(t, tr("Bu oyunun başarımı yok"), tr("Bu oyun başarımları bu yöntemle tutmuyor."));
        }
        let list = self.ach_list(cx);
        if list.is_empty() {
            return kit::empty(t, tr("Bu filtreyle başarım yok"), tr("Farklı bir oyun seç ya da filtreyi \"Tüm başarımlar\" yap."));
        }
        // the unlocked ones, a line, the locked ones
        let open = list.iter().filter(|x| x["achieved"] == true).count();
        let parts = if self.ach_sort() == "default" && open > 0 && open < list.len() {
            vec![(0..open, false), (open..list.len(), true)]
        } else {
            vec![(0..list.len(), false)]
        };
        let (gap, usual) = if a.list_view { (6.0, 62.0) } else { (12.0, 136.0) };
        let key = format!("{game} {columns} {width} {} {open} {} {}", list.len(), self.ach_sort(), a.list_view);
        let seen = a.heights.clone();
        if seen.borrow().0 != key {
            *seen.borrow_mut() = (key, Vec::new());
        }
        let (mut at, mut index) = (0.0_f32, 0);
        let mut out = div().flex().flex_col();
        // a row far from what is on screen only keeps its room
        let mut place = |build: &mut dyn FnMut() -> Div| {
            let tall = seen.borrow().1.get(index).copied().unwrap_or(usual);
            let near = at + tall > gone - 300.0 && at < gone + room.h + 300.0;
            at += tall;
            index += 1;
            if near { build() } else { div().h(px(tall)) }
        };
        for (range, divided) in parts {
            if divided {
                let list_view = a.list_view;
                out = out.child(place(&mut || {
                    let line = || div().flex_1().h(gpui::px(1.0)).bg(t.line);
                    div()
                        .flex_shrink_0()
                        .pt(px(8.0))
                        .pb(px(if list_view { 10.0 } else { 18.0 }))
                        .px(px(2.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.off)
                        .child(line())
                        .child(kit::caps(tr("Kilitli"), 0.14))
                        .child(line())
                }));
            }
            for first in range.clone().step_by(columns) {
                out = out.child(place(&mut || {
                    let mut line = div().flex_shrink_0().pb(px(gap)).flex().gap(px(12.0));
                    for at in first..first + columns {
                        line = match list.get(at).filter(|_| at < range.end) {
                            Some(one) => line.child(self.ach_cell(at, one, a.list_view, cx)),
                            // keeps the last cards as wide as the others
                            None => line.child(div().flex_1().px(px(16.0)).border_1().invisible()),
                        };
                    }
                    line
                }));
            }
        }
        let zoom = kit::zoom();
        // the gap after the last row is not part of the list
        out.mb(px(-gap)).on_children_prepainted(move |bounds, _, _| {
            seen.borrow_mut().1 = bounds.iter().map(|b| f32::from(b.size.height) / zoom).collect();
        })
    }

    /// The picture of an achievement, or a diamond where Steam has none.
    fn ach_icon(&self, a: &Value, size: f32, gem: f32, usual: gpui::Rgba) -> Div {
        let t = self.theme;
        let open = a["achieved"] == true;
        let icon = text(&a["icon"]);
        div()
            .size(px(size))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .border_1()
            .border_color(if open { t.ok } else { t.line_strong })
            .bg(t.hover)
            .child(if icon.is_empty() {
                kit::gem(gem, if open { t.ok } else { usual }).into_any_element()
            } else {
                images::picture(vec![icon.to_owned()]).size_full().rounded(px(11.0)).grayscale(!open).into_any_element()
            })
    }

    fn rarity_color(&self, a: &Value) -> gpui::Rgba {
        let t = self.theme;
        match tier(a) {
            Some(0 | 1) => t.danger,
            Some(2) => t.title,
            Some(3) => t.info,
            _ => t.muted,
        }
    }

    /// One achievement, as a card or as a row.
    fn ach_cell(&self, at: usize, a: &Value, row: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let api = text(&a["apiName"]).to_owned();
        let open = a["achieved"] == true;
        let picked = self.achievements.selected.contains(&api);
        let state = tr(if self.achievements.busy.contains(&api) {
            "İşleniyor"
        } else if open {
            "Açık"
        } else {
            "Kilitli"
        });
        let dim = if open { 1.0 } else { 0.55 };
        let (check, cell) = (api.clone(), api.clone());
        let checkbox = div()
            .id(("ach-check", at))
            .size(px(18.0))
            .flex_shrink_0()
            .rounded(px(6.0))
            .border_1()
            .border_color(if picked { t.accent } else { t.line_strong })
            .when(picked, |d| d.bg(t.accent).child(svg().path("check.svg").size(px(11.0)).text_color(t.button_text)))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                let selected = &mut s.achievements.selected;
                match selected.iter().position(|x| *x == check) {
                    Some(at) => {
                        selected.remove(at);
                    }
                    None => selected.push(check.clone()),
                }
                cx.notify();
            }));
        let name = div()
            .min_w_0()
            .truncate()
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.title)
            .child(text(&a["name"]).to_owned());
        let about = text(&a["desc"]);
        let rare = tier(a).is_some_and(|x| x <= 2);
        let rarity = kit::badge(tr(tier_name(tier(a))), self.rarity_color(a));
        let protected = (a["protectedFlag"] == true).then(|| {
            kit::badge(tr("Korumalı"), t.warn)
                .id(("ach-protected", at))
                .tooltip(self.tip("Bu başarımı yalnızca oyunun kendi sunucusu açabilir"))
        });
        let state = kit::badge(state, if open { t.ok } else { t.warn });
        let share = (a["rarityPct"].as_f64().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0) as f32;
        let mono = |value: String, color| div().flex_shrink_0().font_family(MONO).text_size(px(12.0)).text_color(color).child(value);
        let percent = |color| mono(self.rarity_words(a), color).font_weight(FontWeight::BOLD);
        let date = mono(self.date(a), if open { t.muted } else { t.off });
        let meter = div()
            .flex()
            .items_center()
            .gap(px(if row { 6.0 } else { 8.0 }))
            .child(kit::progress(t, 4.0, share, t.info).flex_1())
            .child(percent(t.title));
        let base = div()
            .id(("ach", at))
            .flex_1()
            .min_w_0()
            .flex()
            .gap(px(14.0))
            .px(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(if self.achievements.detail.as_deref() == Some(&api) { t.accent } else { t.line_strong })
            .bg(if open { t.boxed } else { t.bar })
            .cursor_pointer()
            .hover(move |s| s.border_color(t.brand_line))
            .on_click(cx.listener(move |s, event: &gpui::ClickEvent, _, cx| {
                s.achievements.detail = Some(cell.clone());
                // a double click changes it
                if event.click_count() == 2 {
                    s.ask_toggle(cell.clone(), cx);
                }
                cx.notify();
            }));
        if row {
            return base
                .py(px(10.0))
                .items_center()
                .child(checkbox)
                .child(self.ach_icon(a, 34.0, 12.7, t.off).opacity(dim))
                .child(name.w(px(180.0)).flex_shrink_0().opacity(dim))
                .children(protected)
                .child(div().flex_1().min_w_0().truncate().text_size(px(12.0)).text_color(t.muted).opacity(dim).child(about.to_owned()))
                // kept unseen, so that the columns stay in line
                .child(rarity.when(!rare, |d| d.invisible()))
                .child(percent(t.info).w(px(62.0)).text_right())
                .child(date.w(px(88.0)).text_right())
                .child(meter.w(px(110.0)).flex_shrink_0())
                .child(state);
        }
        let about = if about.is_empty() { tr("Açıklama yok.") } else { about.to_owned() };
        base.py(px(16.0)).child(div().mt(px(13.0)).child(checkbox)).child(self.ach_icon(a, 44.0, 17.0, t.off).opacity(dim)).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .opacity(dim)
                .child(div().flex().items_center().justify_between().gap(px(8.0)).child(name).children(protected).child(state))
                .child(div().text_size(px(12.0)).line_height(gpui::relative(1.5)).text_color(t.muted).child(about))
                .child(
                    div()
                        .mt(px(2.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(8.0))
                        .gap_y(px(4.0))
                        .when(rare, |d| d.child(rarity))
                        .child(percent(t.info))
                        .child(date.ml_auto()),
                )
                .child(meter),
        )
    }

    /// The panel of the clicked achievement and the latest unlocks of the game.
    fn ach_detail(&self) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let inside = div().p(px(20.0)).flex().flex_col().gap(px(14.0)).child(kit::label(t, tr("Detay"), 0.16));
        let picked = self.achievements.detail.as_deref().and_then(|api| self.achievement(api));
        let Some(a) = picked else {
            return kit::panel(t).flex().flex_col().child(
                inside
                    .child(
                        div()
                            .size(px(56.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(t.line_strong)
                            .bg(t.hover)
                            .child(kit::gem(21.2, t.accent)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(gpui::relative(1.6))
                            .text_color(t.muted)
                            .child(tr("Detay için bir başarıma tıkla.")),
                    ),
            );
        };
        let open = a["achieved"] == true;
        let row = |name: &str, value: String, color: gpui::Rgba| {
            div().flex().items_center().justify_between().gap(px(8.0)).child(kit::label(t, tr(name), 0.12)).child(
                div().flex_shrink_0().font_family(MONO).text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(color).child(value),
            )
        };
        let mut recent: Vec<&Value> = self
            .ach_data()
            .map(list_of)
            .unwrap_or_default()
            .iter()
            .filter(|x| x["achieved"] == true && number(&x["unlockTime"]) > 0)
            .collect();
        recent.sort_by_key(|x| std::cmp::Reverse(number(&x["unlockTime"])));
        let mut latest = div()
            .pt(px(2.0))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(2.0))
            .child(kit::label(t, tr("Bu Oyunda Son Açılanlar"), 0.16).pb(px(6.0)));
        if recent.is_empty() {
            let none = tr("Açılma tarihi bilinen başarım yok.");
            latest = latest.child(div().py(px(8.0)).text_size(px(12.0)).text_color(t.off).child(none));
        }
        for r in recent.into_iter().take(4) {
            latest = latest.child(
                div()
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .border_t_1()
                    .border_color(t.hover)
                    .text_size(px(12.0))
                    .child(kit::dot(7.0, self.rarity_color(r)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div().truncate().font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(text(&r["name"]).to_owned()),
                            )
                            .child(div().text_color(t.off).child(format!("{} · {}", tr(tier_name(tier(r))), self.rarity_words(r)))),
                    )
                    .child(div().flex_shrink_0().font_family(MONO).text_color(t.muted).child(self.date(r))),
            );
        }
        let about = text(&a["desc"]);
        let about = if about.is_empty() { tr("Açıklama yok.") } else { about.to_owned() };
        let share = (a["rarityPct"].as_f64().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0) as f32;
        let figures = kit::panel(t)
            .flex_shrink_0()
            .bg(t.bar)
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(row("Durum", tr(if open { "Açık" } else { "Kilitli" }), if open { t.ok } else { t.warn }))
            .child(row("Nadirlik", tr(tier_name(tier(a))), self.rarity_color(a)))
            .child(row("İlerleme", if open { tr("Tamam") } else { "-".into() }, t.info))
            .child(row("Açılma tarihi", self.date(a), if open { t.title } else { t.off }))
            .child(row("Oyuncularda oranı", self.rarity_words(a), t.title))
            .child(kit::progress(t, 5.0, share, t.info));
        let inside = inside
            .child(self.ach_icon(a, 56.0, 21.2, t.accent))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(6.0))
                    .child(div().text_size(px(15.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(text(&a["name"]).to_owned()))
                    .child(div().text_size(px(12.0)).line_height(gpui::relative(1.6)).text_color(t.muted).child(about)),
            )
            .child(figures)
            .child(latest);
        kit::panel(t).flex().flex_col().child(kit::scroll("ach-detail", &self.selects.handle("ach-detail"), inside))
    }

    /// The selection, the estimate and the bulk actions.
    fn ach_bar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let a = &self.achievements;
        let seconds = a.selected.len() as u64 * self.base_delay();
        let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
        let estimate = if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") };
        let safe = self.cards.settings["achSafeMode"] != false;
        let mut left = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(26.0))
            .child(self.ach_figure("Seçim", fill(tr("# başarım"), &[a.selected.len().to_string()]), t.title))
            .child(kit::upright(t, 34.0))
            .child(self.ach_figure("Tahmini Süre", estimate, t.title))
            .child(self.ach_figure("Güvenli Mod", tr(if safe { "Açık" } else { "Kapalı" }), if safe { t.ok } else { t.warn }));
        if let Some(run) = &a.run {
            left = left.child(
                div()
                    .min_w(px(230.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_family(MONO)
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.title)
                                    .child(format!("{} / {}", run.done, run.total)),
                            )
                            .child(div().text_size(px(12.0)).text_color(t.muted).child(run.note.clone())),
                    )
                    .child(kit::progress(t, 6.0, run.done as f32 / run.total.max(1) as f32, t.ok)),
            );
        }
        let running = a.run.is_some();
        let idle = !running && self.ach_data().is_some_and(Value::is_object);
        let quiet =
            |id: &'static str, name: &str| kit::plain(t, id, tr(name)).px(px(14.0)).when(running, |d| d.opacity(0.45).cursor_default());
        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .child(quiet("ach-locked", "Kilitlileri Seç").when(idle, |d| {
                d.on_click(cx.listener(|s, _, _, cx| {
                    for a in s.ach_list(cx) {
                        let api = text(&a["apiName"]).to_owned();
                        if a["achieved"] != true && !s.achievements.selected.contains(&api) {
                            s.achievements.selected.push(api);
                        }
                    }
                    cx.notify();
                }))
            }))
            .child(quiet("ach-clear", "Seçimi Temizle").when(idle, |d| {
                d.on_click(cx.listener(|s, _, _, cx| {
                    s.achievements.selected.clear();
                    cx.notify();
                }))
            }))
            .child(
                kit::small_danger(t, "ach-lock-all", tr("Seçilenleri Kilitle"))
                    .h(px(36.0))
                    .px(px(14.0))
                    .when(running, |d| d.opacity(0.45).cursor_default())
                    .when(idle, |d| d.on_click(cx.listener(|s, _, _, cx| s.ask_bulk(false, cx)))),
            )
            .child(if running {
                kit::danger(t, "ach-stop", tr("Durdur"), true).px(px(22.0)).on_click(cx.listener(|s, _, _, cx| s.stop_bulk(cx)))
            } else {
                kit::primary(t, "ach-unlock-all", tr("Seçilenleri Aç"), true)
                    .px(px(22.0))
                    .when(idle, |d| d.on_click(cx.listener(|s, _, _, cx| s.ask_bulk(true, cx))))
            });
        kit::panel(t)
            .occlude()
            .shadow(vec![gpui::BoxShadow {
                color: gpui::Rgba { a: 0.55, ..gpui::rgb(0x030305) }.into(),
                offset: gpui::point(px(0.0), px(-10.0)),
                blur_radius: px(26.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .px(px(20.0))
            .py(px(16.0))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .child(left)
            .child(buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_as_the_page_sorts_it() {
        let a = |name: &str, achieved: bool, pct: Option<f64>, at: u64| json!({ "name": name, "desc": "", "achieved": achieved, "rarityPct": pct, "unlockTime": at });
        let list = [a("b", false, Some(0.5), 0), a("c", true, None, 5), a("a", true, Some(30.0), 9)];
        let names =
            |filter, sort, down| shown(&list, filter, "", sort, down).iter().map(|x| text(&x["name"]).to_owned()).collect::<String>();
        assert_eq!(names("all", "default", false), "cab");
        assert_eq!(names("all", "alpha", true), "cba");
        assert_eq!(names("all", "rarity", false), "bac");
        assert_eq!(names("all", "date", false), "acb");
        assert_eq!((names("rare", "default", false), tier(&list[0]), tier(&list[2])), ("b".to_owned(), Some(0), Some(4)));
    }
}
