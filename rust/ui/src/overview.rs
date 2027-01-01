//! The Overview page of src/main/pages/overview.html and js/overview.js.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{Local, TimeZone};
use gpui::{Context, Div, FontWeight, Rgba, SharedString, div, prelude::*, svg};
use serde_json::{Value, json};

use crate::kit::{self, MONO, Room, caps, dot, label, pad, panel, panel_head, px};
use crate::shell::{Page, Shell};
use crate::theme::Theme;
use crate::{backend, money, now_ms};

const FEED: &str = "activityFeed";

#[derive(Default)]
pub struct Overview {
    /// Remaining cards of each game that still drops; None until a list was read
    pub drop: Option<Vec<Value>>,
    pub owned: Option<Vec<Value>>,
    feed: Vec<Value>,
    /// The last tick of each job, by channel
    pub ticks: HashMap<String, Value>,
    /// Which of the running jobs the panel shows
    shown: usize,
    /// The message of a refresh by hand, until it ended
    refreshing: Option<u64>,
}

/// The stop of a bulk achievement run belongs to this page, it is not a message to the engine.
const STOP_ACHIEVEMENTS: &str = "achievements:stop";

struct Task {
    page: Page,
    heading: String,
    /// The game whose cover the panel shows, 0 without one
    game: u64,
    badges: Vec<String>,
    /// How many games it runs at once
    open: usize,
    /// The first one in the color of the job, the rest plain
    columns: Vec<(&'static str, String)>,
    percent: f32,
    color: Rgba,
    /// What is left of it, None without an end
    left: Option<u64>,
    started: Option<u64>,
    stop: &'static str,
}

/// A line under the running job.
struct Line {
    /// "#1", or the name of an icon
    mark: String,
    name: String,
    right: String,
    percent: Option<f32>,
    color: Rgba,
    on: bool,
}

/// Puts the values into '#' in order, or into '#1'.."#9" where a language turns the sentence round. "one|many" (in Russian
/// "one|few|many") follows the first value that is a number, as tf in js/i18n.js does.
pub fn fill(text: String, values: &[String]) -> String {
    let forms: Vec<&str> = text.split('|').collect();
    let form = if forms.len() < 2 {
        text.as_str()
    } else {
        let number = values
            .iter()
            .map(|v| crate::kit::unmarked(v))
            .find(|v| v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ','));
        let n: u64 = number.map_or(0, |v| v.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0));
        let russian = forms.len() > 2;
        if n == 1 || (russian && n % 10 == 1 && n % 100 != 11) {
            forms[0]
        } else if russian && (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
            forms[1]
        } else {
            forms[forms.len() - 1]
        }
    };
    let mut out = String::new();
    let mut next = values.iter();
    let mut chars = form.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '#' {
            out.push(c);
            continue;
        }
        match chars.peek().and_then(|d| d.to_digit(10)).filter(|d| *d > 0) {
            Some(n) => {
                chars.next();
                out.push_str(values.get(n as usize - 1).map_or("#", String::as_str));
            }
            None => out.push_str(next.next().map_or("#", String::as_str)),
        }
    }
    out
}

pub fn span(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

pub fn clock(ms: u64) -> String {
    Local.timestamp_millis_opt(ms as i64).single().map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default()
}

impl Shell {
    /// The same by hand: it says what it does and how it ended.
    pub fn refresh_games(&mut self, cx: &mut Context<Self>) {
        if self.overview.refreshing.is_some() {
            return;
        }
        let waiting = self.dictionary.t("Oyun listesi yenileniyor…");
        let id = self.busy(&waiting, cx);
        self.load_overview(cx);
        self.overview.refreshing = Some(id);
    }

    fn games_refreshed(&mut self, failure: Option<&str>, cx: &mut Context<Self>) {
        let Some(id) = self.overview.refreshing.take() else { return };
        let tr = |s: &str| self.dictionary.t(s);
        let title = tr("Oyun Listesi");
        let (long, short, status) = match failure {
            None => (tr("Kütüphane ve kart listesi yenilendi."), tr("Oyun listesi yenilendi."), "Başarılı"),
            Some(why) => {
                let said = fill(tr("Bağlantı hatası: #"), &[tr(why)]);
                (said.clone(), said, "Hata")
            }
        };
        self.push_feed(&title, &long, status, cx);
        self.settled(id, &short, failure.is_none(), cx);
    }

    /// Reads what the page shows for the account on screen: first what is on disk, then Steam.
    pub fn load_overview(&mut self, cx: &mut Context<Self>) {
        self.overview = Overview::default();
        let app = self.app.clone();
        cx.spawn(async move |shell, cx| {
            let ask = |channel: &str, arg: Value| {
                let asked = backend::call(&app, channel, arg);
                async move { asked.await.ok().and_then(Result::ok).unwrap_or_default() }
            };
            let lists = ask("engine:lastLists", Value::Null).await;
            let feed = ask("state:get", json!(FEED)).await;
            let settings = ask("settings:get", Value::Null).await;
            let queue = ask("state:get", json!("cards.queue")).await;
            let _ = shell.update(cx, |shell, cx| {
                shell.profile = settings["profileInfo"].clone();
                shell.settings.forget_account();
                shell.card_settings(settings);
                shell.cards.order = queue["value"]["order"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                shell.overview.drop = lists["drop"].as_array().cloned();
                shell.overview.owned = lists["owned"].as_array().cloned();
                shell.overview.feed = feed["value"].as_array().cloned().unwrap_or_default();
                shell.restore_hours();
                shell.restore_realistic(false, cx);
                cx.notify();
            });
            let connected = ask("engine:connect", Value::Null).await;
            if connected["ok"] != true {
                if let Some(why) = connected["error"].as_str() {
                    let _ = shell.update(cx, |shell, cx| {
                        if shell.overview.refreshing.is_some() {
                            shell.games_refreshed(Some(why), cx);
                        } else {
                            shell.push_feed("Bağlantı", why, "Hata", cx);
                        }
                    });
                }
                return;
            }
            let profile = ask("engine:profile", Value::Null).await;
            if profile["ok"] == true {
                let _ = shell.update(cx, |shell, cx| {
                    shell.profile = profile["profile"].clone();
                    cx.notify();
                });
            }
            let drop = ask("engine:dropGames", Value::Null).await;
            let owned = ask("engine:ownedGames", Value::Null).await;
            ask("jobs:status", Value::Null).await;
            let _ = shell.update(cx, |shell, cx| {
                shell.cards.refunds = drop["refundIds"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                if let Some(games) = drop["games"].as_array() {
                    shell.overview.drop = Some(games.clone());
                }
                if let Some(games) = owned["games"].as_array() {
                    shell.overview.owned = Some(games.clone());
                }
                shell.restore_hours();
                shell.restore_realistic(true, cx);
                shell.read_accounts(cx);
                shell.games_refreshed(None, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The messages of the engine that this page follows.
    pub fn overview_heard(&mut self, channel: &str, data: &Value, cx: &mut Context<Self>) {
        match channel {
            "farm:tick" | "boost:tick" | "hoursFarm:tick" | "boost:sync" | "realistic:tick" => {
                self.overview.ticks.insert(channel.to_owned(), data.clone());
            }
            "farm:list" => self.overview.drop = data["games"].as_array().cloned(),
            "account:event" if data["activeIds"] == true => {
                let entry = &data["feedEntry"];
                if data["typeName"] == "cardDropped" {
                    let count = data["itemCount"].as_u64().unwrap_or(1);
                    let name = data["displayName"].as_str().unwrap_or_default();
                    let title = fill(self.dictionary.t("# kart düştü"), &[count.to_string()]);
                    self.push_feed(&title, name, "Başarılı", cx);
                    self.card_dropped(name, count, cx);
                    self.card_eta(count, cx);
                } else if let (Some(title), Some(text)) = (entry["title"].as_str(), entry["text"].as_str()) {
                    self.push_feed(title, text, entry["status"].as_str().unwrap_or("Başarılı"), cx);
                }
            }
            _ => {}
        }
    }

    pub fn feed(&self) -> &[Value] {
        &self.overview.feed
    }

    pub fn push_feed(&mut self, title: &str, text: &str, status: &str, cx: &mut Context<Self>) {
        self.overview.feed.insert(0, json!({ "title": title, "text": text, "status": status, "ts": now_ms() }));
        self.overview.feed.truncate(30);
        self.save_feed(cx);
    }

    fn save_feed(&mut self, cx: &mut Context<Self>) {
        self.tell("state:set", json!({ "key": FEED, "value": self.overview.feed }), cx);
        cx.notify();
    }

    pub fn game_name(&self, app_id: u64) -> Option<String> {
        [&self.overview.drop, &self.overview.owned]
            .into_iter()
            .flatten()
            .flatten()
            .find(|g| g["appid"] == app_id)
            .and_then(|g| g["name"].as_str())
            .map(str::to_owned)
    }

    fn tasks(&self) -> Vec<Task> {
        let now = now_ms();
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let running = |channel: &str, key: &str| self.overview.ticks.get(channel).filter(|t| t[key] == true);
        let at_once = |n: usize| fill(tr("# oyun eş zamanlı"), &[n.to_string()]);
        let number = |v: &Value| v.as_u64().unwrap_or(0);
        let mut out = Vec::new();
        for (channel, page, stop) in [("farm:tick", Page::Card, "engine:stopFarm"), ("hoursFarm:tick", Page::Hours, "engine:boostStopSeq")]
        {
            let Some(tick) = running(channel, "running") else { continue };
            let open = tick["activeAppids"].as_array().map_or(0, Vec::len);
            let current = tick["currentAppid"].as_u64().or_else(|| tick["activeAppids"][0].as_u64()).unwrap_or(0);
            let (duration, elapsed) = (number(&tick["durationMs"]), number(&tick["elapsedMs"]));
            let since = tick["sessionStart"].as_u64();
            let left = self.overview.drop.iter().flatten().find(|g| g["appid"] == current).map_or(0, |g| number(&g["remaining"]));
            let what = if page == Page::Card { self.mode_name() } else { tr(page.name()) };
            out.push(Task {
                page,
                heading: self.game_name(current).unwrap_or_else(|| tr(page.name())),
                game: current,
                badges: vec![what, at_once(open)],
                open,
                columns: vec![
                    ("Kalan Kart", left.to_string()),
                    ("Oturum Süresi", span(now.saturating_sub(since.unwrap_or(now)))),
                    ("Sonraki Düşüş", if duration > 0 { span(duration.saturating_sub(elapsed)) } else { "-".into() }),
                ],
                percent: if duration > 0 { elapsed as f32 / duration as f32 } else { 1.0 },
                color: t.info,
                left: None,
                started: since,
                stop,
            });
        }
        if let Some(tick) = running("boost:tick", "running") {
            let ids = tick["activeAppids"].as_array().filter(|a| !a.is_empty()).or_else(|| tick["appids"].as_array());
            let count = ids.map_or(0, Vec::len);
            let first = ids.and_then(|a| a.first()).map_or(0, number);
            let since = tick["startedAt"].as_u64();
            let (passed, duration) = (now.saturating_sub(since.unwrap_or(now)), number(&tick["durationMs"]));
            let left = (duration > 0).then(|| duration.saturating_sub(passed));
            out.push(Task {
                page: Page::Hours,
                heading: self.game_name(first).unwrap_or_else(|| tr("Saat Yükseltici")),
                game: first,
                badges: vec![tr("Saat Yükseltici"), at_once(count)],
                open: count,
                columns: vec![
                    ("Aktif Oyun", count.to_string()),
                    ("Oturum Süresi", span(passed)),
                    ("Kalan", left.map_or_else(|| "-".into(), span)),
                ],
                percent: if duration > 0 { passed as f32 / duration as f32 } else { 1.0 },
                color: t.accent,
                left,
                started: since,
                stop: "engine:boostStop",
            });
        }
        if let Some(run) = &self.achievements.run {
            out.push(Task {
                page: Page::Achievements,
                heading: tr("Başarım İşlemi"),
                game: self.picked_achievements_game(),
                badges: vec![tr("Başarımlar"), format!("{} / {}", run.done, run.total)],
                open: 1,
                columns: vec![("İşlenen", format!("{} / {}", run.done, run.total))],
                percent: run.done as f32 / run.total.max(1) as f32,
                color: t.ok,
                left: None,
                started: None,
                stop: STOP_ACHIEVEMENTS,
            });
        }
        if let Some(tick) = running("realistic:tick", "runningFlag") {
            let (opened, total) = (number(&tick["openedGames"]), number(&tick["totalSum"]));
            let (games, at) = (number(&tick["gameCount"]), number(&tick["gameIndex"]) + 1);
            out.push(Task {
                page: Page::Realistic,
                heading: tick["gameTitle"].as_str().map_or_else(|| tr("Gerçekçi Mod"), str::to_owned),
                game: number(&tick["appid"]),
                badges: vec![tr("Gerçekçi Mod"), if games > 1 { tr(&format!("oyun {at} / {games}")) } else { tr("tek oyun") }],
                open: 1,
                columns: vec![
                    ("Açılan", format!("{opened} / {total}")),
                    ("Kalan Süre", span(number(&tick["finishTime"]).saturating_sub(now))),
                    ("Sıradaki", shorten(tick["upNext"].as_str().unwrap_or("-"), 16)),
                ],
                percent: if total > 0 { opened as f32 / total as f32 } else { 0.0 },
                color: t.title,
                left: None,
                started: tick["startPoint"].as_u64(),
                stop: "realistic:stop",
            });
        }
        out
    }

    /// The part under the running job: its own games or steps. Without a job the card queue, which Start would run.
    fn lines(&self, task: Option<&Task>) -> Result<Vec<Line>, &'static str> {
        let t = self.theme;
        let now = now_ms();
        let tr = |s: &str| self.dictionary.t(s);
        let number = |v: &Value| v.as_u64().unwrap_or(0);
        let share = |part: u64, whole: u64| if whole > 0 { part as f32 / whole as f32 } else { 0.0 };
        let step = |mark: &str, name: &str, right: String, percent: Option<f32>, color| Line {
            mark: mark.into(),
            name: tr(name),
            right,
            percent,
            color,
            on: true,
        };
        match task.map(|t| t.page) {
            Some(Page::Hours) => {
                let tick = &self.overview.ticks;
                let mut games = self.picked_hours();
                if games.is_empty() {
                    games = tick
                        .get("boost:tick")
                        .and_then(|t| t["appids"].as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_u64)
                        .collect();
                }
                if games.is_empty() {
                    return Err("Saat Yükseltici sekmesinde oyun seç.");
                }
                let active: Vec<u64> = ["boost:tick", "hoursFarm:tick"]
                    .into_iter()
                    .filter_map(|c| tick.get(c).filter(|t| t["running"] == true))
                    .flat_map(|t| t["activeAppids"].as_array().into_iter().flatten().filter_map(Value::as_u64))
                    .collect();
                let sync = tick.get("boost:sync").filter(|s| s["running"] == true);
                let whole = sync.map_or(0, |s| number(&s["totalMs"]));
                let passed = task.map_or(0.0, |t| t.percent);
                Ok(games
                    .into_iter()
                    .take(12)
                    .enumerate()
                    .map(|(at, id)| {
                        let on = active.contains(&id);
                        let game = sync.and_then(|s| s["games"].as_array()?.iter().find(|g| g["appid"] == id));
                        let (percent, right) = match game.filter(|_| whole > 0) {
                            Some(g) if g["isFinished"] == true => (1.0, tr("bitti")),
                            Some(g) => (1.0 - share(number(&g["remainingMs"]), whole), span(number(&g["remainingMs"]))),
                            None if on => (passed, tr("çalışıyor")),
                            None => (0.0, tr("sırada")),
                        };
                        let name = self.game_name(id).unwrap_or_else(|| format!("App {id}"));
                        Line { mark: format!("#{}", at + 1), name, right, percent: Some(percent), color: t.accent, on }
                    })
                    .collect())
            }
            Some(Page::Realistic) => {
                let Some(tick) = self.overview.ticks.get("realistic:tick") else { return Err("Gerçekçi Mod çalışmıyor.") };
                let (opened, total) = (number(&tick["openedGames"]), number(&tick["totalSum"]));
                let (start, finish) = (number(&tick["startPoint"]), number(&tick["finishTime"]));
                let next = tick["upNextTime"].as_u64().map_or_else(|| "-".into(), |at| span(at.saturating_sub(now)));
                let next = format!("{}  {next}", shorten(tick["upNext"].as_str().unwrap_or("-"), 20));
                let passed = (start > 0 && finish > 0).then(|| share(now.saturating_sub(start), finish.saturating_sub(start).max(1)));
                Ok(vec![
                    step("next.svg", "Sıradaki", next, None, t.title),
                    step("counter.svg", "Açılan başarım", format!("{opened} / {total}"), Some(share(opened, total)), t.title),
                    step("clock.svg", "Oturumun sonuna", span(finish.saturating_sub(now)), passed, t.title),
                ])
            }
            Some(Page::Achievements) => {
                let Some(run) = &self.achievements.run else { return Err("-") };
                let left = (run.total - run.done) as u64 * self.achievement_pause();
                let left = if left > 0 { span(left) } else { "-".into() };
                Ok(vec![
                    step("next.svg", "Gönderiliyor", shorten(&run.note, 22), None, t.title),
                    step("counter.svg", "İşlenen", format!("{} / {}", run.done, run.total), task.map(|t| t.percent), t.ok),
                    step("clock.svg", "Tahmini kalan", left, None, t.title),
                ])
            }
            page => {
                let games = self.card_queue();
                if games.is_empty() {
                    return Err("Kuyruk boş - Kart Düşür sekmesinde listeyi yenile.");
                }
                let most = games.iter().take(12).map(|g| number(&g["remaining"])).max().unwrap_or(1).max(1);
                let current = task.filter(|_| page.is_some()).map_or(0, |t| t.game);
                Ok(games
                    .iter()
                    .take(12)
                    .enumerate()
                    .map(|(at, g)| {
                        let left = number(&g["remaining"]);
                        Line {
                            mark: format!("#{}", at + 1),
                            name: g["name"].as_str().unwrap_or_default().to_owned(),
                            right: fill(tr("# kart"), &[left.to_string()]),
                            percent: Some(1.0 - share(left, most)),
                            color: t.ok,
                            on: number(&g["appid"]) == current,
                        }
                    })
                    .collect())
            }
        }
    }

    pub fn jobs_running(&self) -> bool {
        !self.tasks().is_empty()
    }

    /// The clock of the page: redraws once a second while it is the one on screen.
    pub fn tick_every_second(cx: &mut Context<Self>) {
        cx.spawn(async move |shell, cx| {
            let mut seconds = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = shell.update(cx, |shell, cx| {
                    // a strip that is up counts down every second and asks again every fifteen
                    seconds += 1;
                    let strip = shell.strip_shown();
                    if strip && seconds.is_multiple_of(15) {
                        shell.read_connection(cx);
                    }
                    if (strip || matches!(shell.page, Page::Overview | Page::Card | Page::Hours | Page::Realistic))
                        && shell.sign_in.is_none()
                    {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn overview_page(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let stacked = room.w <= 760.0;
        let head = div()
            .flex()
            .flex_shrink_0()
            .when(stacked, |d| d.flex_wrap().gap_y(px(10.0)))
            .items_start()
            .justify_between()
            .gap_x(px(20.0))
            .child(kit::title(t, room, &tr("Konsol"), tr("Genel Bakış")))
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        kit::plain_with(t, "refresh", Some("refresh.svg"), tr("Yenile"))
                            .on_click(cx.listener(|s, _, _, cx| s.refresh_games(cx))),
                    )
                    .when(self.has(Page::Card), |d| {
                        d.child(
                            kit::plain(t, "queue", tr("Kuyruğu Aç"))
                                .px(px(18.0))
                                .on_click(cx.listener(|s, _, _, cx| s.open(Page::Card, cx))),
                        )
                    }),
            );
        let (feed, task) = (self.feature("featFeed"), self.has(Page::Card));
        let gap = px(room.gap(14.0));
        let right = div().flex().flex_col().gap(gap).when(task, |d| d.child(self.task_box(room, cx))).child(self.quick_box(room, cx));
        let grid = if stacked {
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(gap)
                .when(feed, |d| d.child(self.feed_box(room, cx).h(px(380.0)).flex_shrink_0()))
                .child(right)
        } else {
            let handle = self.selects.handle("overview-right");
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(gap)
                .when(feed, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_basis(px(0.0))
                            .flex_grow(1.0)
                            .min_w_0()
                            .child(self.feed_box(room, cx).flex_1().min_h_0()),
                    )
                })
                .child(kit::scroll("overview-right", &handle, right).flex_basis(px(0.0)).flex_grow(1.06).min_w(px(if feed {
                    400.0
                } else {
                    0.0
                })))
        };
        // the head stands a little higher than on the other pages; a negative margin would count as something to scroll to
        let mut around = room.around();
        around[0] -= if room.compact { 2.0 } else { 4.0 };
        let inside = pad(div(), around).flex().flex_col().gap(px(room.gap(18.0))).child(head).children(self.tiles(room, cx)).child(grid);
        kit::scroll("overview", &self.selects.handle("overview"), inside)
    }

    /// The six boxes with the figures; a box of a page that is switched off is not there.
    fn tiles(&self, room: Room, cx: &mut Context<Self>) -> Vec<Div> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let cards = self.overview.drop.as_ref();
        let total: u64 = cards.into_iter().flatten().map(|g| g["remaining"].as_u64().unwrap_or(0)).sum();
        let with_cards = cards.map(Vec::len);
        let boost = self.tasks().into_iter().find(|t| t.page == Page::Hours);
        // the community inventory and the game picked on the Achievements page, once they are read
        let stock = match self.inventory.kept.get(crate::inventory_page::COMMUNITY) {
            Some(items) => {
                let (mut all, mut value, mut net, mut about) = (0, 0.0, 0.0, "");
                for item in items.iter() {
                    let count = item["count"].as_u64().unwrap_or(0);
                    all += count;
                    if item["marketable"] == true
                        && let Some(worth) = self.worth(item)
                    {
                        value += worth * count as f64;
                        // the exact amounts are on their way, until then an estimate
                        let after = self.sale.fees.get(&money::cents(worth)).map(|f| f.0 as f64 / 100.0);
                        if after.is_none() {
                            about = "~";
                        }
                        net += after.unwrap_or(worth / 1.15) * count as f64;
                    }
                }
                (self.money(value), fill(tr("# öğe · net #"), &[self.grouped(all), format!("{about}{}", self.money(net))]))
            }
            None => ("-".to_owned(), tr("Envanter sekmesinde yükle")),
        };
        let done = match self.achievements_summary() {
            Some((open, total, game)) => {
                let percent = (open * 100 + total / 2).checked_div(total).unwrap_or(0);
                (format!("{open} / {total}"), format!("{} {game}", fill(tr("%# tamamlandı ·"), &[percent.to_string()])))
            }
            None => ("-".to_owned(), tr("Başarımlar sekmesinde oyun seç")),
        };
        let working = match &boost {
            Some(b) => b.left.map_or_else(|| tr("Süresiz çalışıyor"), |left| format!("{} {}", tr("Kalan"), span(left))),
            None => tr("Çalışmıyor"),
        };
        let tiles = [
            [
                (
                    Page::Card,
                    false,
                    "card.svg",
                    "Toplam Kart",
                    with_cards.map_or("-".into(), |_| self.grouped(total)),
                    with_cards.map_or_else(|| tr("Kart Düşür sekmesinde yenile"), |n| fill(tr("# oyunda kart var"), &[n.to_string()])),
                ),
                (
                    Page::Card,
                    false,
                    "library.svg",
                    "Kütüphane",
                    self.overview.owned.as_ref().filter(|g| !g.is_empty()).map_or("-".into(), |g| self.grouped(g.len() as u64)),
                    with_cards.map_or("-".into(), |n| fill(tr("# oyun toplamaya hazır"), &[n.to_string()])),
                ),
                (
                    Page::Card,
                    false,
                    "clock.svg",
                    "Bu Oturum",
                    span(now_ms().saturating_sub(self.started)),
                    format!("{} {}", tr("Başlangıç:"), self.local_time(self.started)),
                ),
            ],
            [
                (Page::Inventory, true, "box.svg", "Envanter & Pazar", stock.0, stock.1),
                (
                    Page::Hours,
                    true,
                    "hours.svg",
                    "Saat Yükseltici",
                    fill(tr("# aktif"), &[boost.as_ref().map_or(0, |b| b.open).to_string()]),
                    working,
                ),
                (Page::Achievements, true, "cup.svg", "Başarımlar", done.0, done.1),
            ],
        ];
        let stacked = room.narrow();
        let mut out = Vec::new();
        for (r, row) in tiles.into_iter().enumerate() {
            let mut line = div().flex().flex_shrink_0().gap(px(room.gap(14.0)));
            let (mut shown, all) = (0, row.len());
            for (i, (page, opens, icon, name, value, sub)) in row.into_iter().enumerate() {
                if !self.has(page) {
                    continue;
                }
                shown += 1;
                line = line.child(
                    panel(t)
                        .id(("tile", r * 3 + i))
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .map(|d| match (stacked, room.compact) {
                            (true, _) => d.flex_col().items_start().gap(px(10.0)).py(px(14.0)).px(px(12.0)),
                            (_, true) => d.items_center().gap(px(14.0)).py(px(10.0)).px(px(14.0)),
                            _ => d.items_center().gap(px(14.0)).py(px(16.0)).px(px(18.0)),
                        })
                        .child(
                            div()
                                .size(px(38.0))
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(t.selected)
                                .child(svg().path(icon).size(px(20.0)).text_color(t.title)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .max_w_full()
                                .gap(px(3.0))
                                .child(label(t, tr(name), if stacked { 0.04 } else { 0.12 }))
                                .child(
                                    div()
                                        .font_family(MONO)
                                        .text_size(px(16.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.title)
                                        .child(kit::spaced(value, if stacked { 0.04 } else { 0.0 })),
                                )
                                .child(div().text_size(px(12.0)).text_color(t.off).child(if stacked {
                                    kit::spaced(sub, 0.04).into_any_element()
                                } else {
                                    sub.into_any_element()
                                })),
                        )
                        .when(opens, |d| {
                            d.cursor_pointer()
                                .hover(move |s| s.border_color(t.accent))
                                .on_click(cx.listener(move |s, _, _, cx| s.open(page, cx)))
                        }),
                );
            }
            // the boxes that are left keep their width
            for _ in shown..all {
                line = line.child(div().flex_1());
            }
            if shown > 0 {
                out.push(line);
            }
        }
        out
    }

    fn feed_box(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let [_, right, _, left] = room.around();
        let wide = if room.narrow() { room.page - right - left } else { (room.page - right - left - 14.0) / 2.06 };
        // half a window has no room for the word, the dot carries its color
        let status = wide > 440.0;
        let columns = |a: gpui::AnyElement, b: gpui::AnyElement, c: gpui::AnyElement| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .px(px(18.0))
                .child(div().flex_1().min_w_0().child(a))
                .when(status, |d| d.child(div().flex().w(px(120.0)).flex_shrink_0().child(b)))
                .child(div().flex().w(px(if status { 92.0 } else { 84.0 })).flex_shrink_0().justify_end().child(c))
        };
        let name = |s: &str| label(t, tr(s), 0.14).into_any_element();
        let out = panel(t)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(panel_head(t, room, tr("Son Aktiviteler")).child(kit::small(t, "clear-feed", tr("Hepsini Temizle")).on_click(
                cx.listener(|s, _, _, cx| {
                    s.overview.feed.clear();
                    s.save_feed(cx);
                }),
            )))
            .child(columns(name("Olay"), name("Durum"), name("Zaman")).h(px(34.0)).bg(t.bar).border_b_1().border_color(t.line));
        if self.overview.feed.is_empty() {
            return out.child(
                div()
                    .py(px(48.0))
                    .px(px(18.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .text_center()
                    .text_color(t.off)
                    .child(tr("Henüz bir işlem yapılmadı."))
                    .child(div().text_size(px(12.0)).child(tr("Kart düşürme, satış ve başarım işlemleri burada listelenir."))),
            );
        }
        let mut rows = div().flex().flex_col();
        for (at, entry) in self.overview.feed.iter().enumerate() {
            let text = |key: &str| self.dictionary.t(entry[key].as_str().unwrap_or_default());
            let (color, edge) = status_color(t, entry["status"].as_str().unwrap_or_default());
            let event = div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(30.0))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(edge)
                        .bg(t.hover)
                        .child(dot(8.0, color)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(3.0))
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.title).truncate().child(text("title")))
                        .child(div().text_size(px(12.0)).text_color(t.muted).truncate().child(text("text"))),
                );
            let time = div().font_family(MONO).text_size(px(12.0)).text_color(t.muted).whitespace_nowrap();
            rows = rows.child(
                columns(
                    event.into_any_element(),
                    kit::pill(text("status"), color).border_color(edge).into_any_element(),
                    time.child(self.local_time(entry["ts"].as_u64().unwrap_or(0))).into_any_element(),
                )
                .id(("event", at))
                .h(px(if room.compact { 46.0 } else { 60.0 }))
                .border_b_1()
                .border_color(t.hover)
                .hover(move |s| s.bg(t.hover)),
            );
        }
        out.child(kit::scroll("feed", &self.selects.handle("feed"), rows).flex_1())
    }

    fn task_box(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let mut tasks = self.tasks();
        let count = tasks.len();
        let shown = self.overview.shown.min(count.saturating_sub(1));
        let card_runs = tasks.iter().any(|t| t.page == Page::Card);
        let task = (count > 0).then(|| tasks.swap_remove(shown));
        let (state, color) = if task.is_some() { ("Çalışıyor", t.ok) } else { ("Hazır", t.warn) };
        let head = panel_head(t, room, tr("Aktif Görev")).child(
            div()
                .h(px(24.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .gap(px(7.0))
                .rounded(px(12.0))
                .bg(t.hover)
                .border_1()
                .border_color(color)
                .child(dot(6.0, color))
                .child(label(t, tr(state), 0.12).font_weight(FontWeight::BOLD).text_color(color)),
        );
        let mut body = div().py(px(14.0)).px(px(18.0)).flex().flex_col().flex_shrink_0().gap(px(11.0));
        if count > 1 {
            let round = |id: &'static str, icon: &'static str, step: usize| {
                div()
                    .id(id)
                    .size(px(22.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(t.bar)
                    .border_1()
                    .border_color(t.raised)
                    .cursor_pointer()
                    .hover(move |s| s.border_color(t.accent))
                    .child(svg().path(icon).size(px(14.0)).text_color(t.text))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.overview.shown = (shown + step) % count;
                        cx.notify();
                    }))
            };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pb(px(2.0))
                    .child(label(t, fill(tr("# iş birlikte çalışıyor"), &[count.to_string()]), 0.12).flex_1())
                    .child(round("previous-task", "left.svg", count - 1))
                    .child(
                        div()
                            .min_w(px(32.0))
                            .text_center()
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.title)
                            .child(format!("{} / {count}", shown + 1)),
                    )
                    .child(round("next-task", "right.svg", 1)),
            );
        }
        body = match &task {
            None => body.child(
                div()
                    .py(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(tr("Bu hesapta çalışan bir işlem yok")))
                    .child(div().text_size(px(12.0)).text_color(t.muted).child(tr("Aşağıdaki Başlat ile kart düşürmeyi başlatabilirsin."))),
            ),
            Some(task) => body.child(self.task_row(task)),
        };
        body = body.children(self.other_accounts(cx));

        let mut list = div().flex().flex_col().px(px(18.0));
        match self.lines(task.as_ref()) {
            Err(why) => list = list.child(div().py(px(12.0)).text_size(px(12.0)).text_color(t.off).child(tr(why))),
            Ok(lines) => {
                for line in lines {
                    list = list.child(self.task_line(line));
                }
            }
        }

        let stop = task.as_ref().map(|task| task.stop);
        let page = task.as_ref().map_or(Page::Card, |task| task.page);
        let short = match page {
            _ if task.is_none() => None,
            Page::Card => Some("Kart"),
            Page::Hours => Some("Saat"),
            Page::Realistic => Some("Gerçekçi"),
            _ => Some("Başarım"),
        };
        let detail = short.map_or_else(|| tr("Detay"), |s| format!("{}: {}", tr("Detay"), tr(s)));
        let can_start = task.is_none() && !card_runs;
        let buttons = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(10.0))
            .py(px(13.0))
            .px(px(18.0))
            .border_t_1()
            .border_color(t.line)
            .child(
                kit::primary(t, "start", tr("Başlat"), can_start)
                    .px(px(22.0))
                    .when(can_start, |d| d.on_click(cx.listener(|s, _, _, cx| s.start_farm(cx)))),
            )
            .child(kit::danger(t, "stop", tr("Durdur"), stop.is_some()).px(px(22.0)).when_some(stop, |d, channel| {
                d.on_click(cx.listener(move |s, _, _, cx| match channel {
                    STOP_ACHIEVEMENTS => s.stop_bulk(cx),
                    "engine:stopFarm" => s.stop_farm(cx),
                    _ => s.tell(channel, Value::Null, cx),
                }))
            }))
            .child(
                // a long name goes to a second line instead of a second row of buttons
                div().flex_1().min_w_0().flex().justify_end().child(
                    kit::plain(t, "detail", detail)
                        .flex_shrink(1.0)
                        .min_w_0()
                        .whitespace_normal()
                        .text_center()
                        .line_height(gpui::relative(1.27))
                        .on_click(cx.listener(move |s, _, _, cx| s.open(page, cx))),
                ),
            );
        panel(t)
            .overflow_hidden()
            .flex()
            .flex_col()
            .flex_grow(1.0)
            .flex_shrink_0()
            .min_h(px(if room.compact { 226.0 } else { 274.0 }))
            .child(head)
            .child(body)
            .child(
                // the list takes what is left of the height
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(38.0))
                    .border_t_1()
                    .border_color(t.line)
                    .child(kit::scroll("task-lines", &self.selects.handle("task-lines"), list).absolute().inset_0()),
            )
            .child(buttons)
    }

    /// The running job: its picture, its name, its figures and how far it is.
    fn task_row(&self, task: &Task) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let percent = task.percent.clamp(0.0, 1.0);
        let small = |text: String| div().font_family(MONO).text_size(px(12.0)).child(text);
        let mut badges = div().mt(px(3.0)).flex().flex_wrap().gap(px(6.0));
        for badge in &task.badges {
            badges =
                badges.child(div().px(px(8.0)).py(px(3.0)).rounded(px(12.0)).border_1().border_color(t.line).child(label(t, badge, 0.1)));
        }
        let mut figures = div().flex().flex_wrap().items_center().gap_x(px(22.0)).gap_y(px(10.0));
        for (at, (name, value)) in task.columns.iter().enumerate() {
            let color = if at == 0 && matches!(task.page, Page::Realistic | Page::Achievements) { t.ok } else { t.title };
            figures =
                figures.child(div().flex().flex_col().gap(px(5.0)).child(label(t, tr(name), 0.12).whitespace_nowrap()).child(
                    div().font_family(MONO).line_height(px(13.0)).font_weight(FontWeight::BOLD).text_color(color).child(value.clone()),
                ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(11.0))
            .pt(px(14.0))
            .pb(px(4.0))
            .border_t_1()
            .border_color(t.hover)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(px(14.0))
                    .gap_y(px(12.0))
                    .child(
                        div()
                            .w(px(116.0))
                            .h(px(54.0))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(t.line_strong)
                            .bg(t.hover)
                            .overflow_hidden()
                            .map(|d| match task.game {
                                0 => d.child(svg().path("counter.svg").size(px(27.0)).text_color(task.color)),
                                id => d.child(crate::images::game(id).size_full().rounded(px(11.0))),
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow(1.0)
                            .flex_shrink(1.0)
                            .flex_basis(px(140.0))
                            .min_w(px(140.0))
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .line_height(px(18.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.title)
                                    .truncate()
                                    .child(task.heading.clone()),
                            )
                            .child(
                                small(if task.game > 0 { format!("APP_ID: {}", task.game) } else { tr("toplu aç / kilitle") })
                                    .text_color(t.muted),
                            )
                            .child(badges),
                    )
                    .child(figures),
            )
            .child(
                div().flex().items_center().gap(px(11.0)).child(kit::progress(t, 8.0, percent, task.color).flex_1().min_w_0()).child(
                    small(self.percent(format!("{:.0}", percent * 100.0)))
                        .min_w(px(38.0))
                        .text_right()
                        .font_weight(FontWeight::BOLD)
                        .text_color(task.color),
                ),
            )
            .when_some(task.started, |d, since| {
                d.child(small(format!("{} {}", tr("Başlangıç:"), self.clock_text(since))).text_color(t.off))
            })
    }

    fn task_line(&self, line: Line) -> Div {
        let t = self.theme;
        let color = if line.on { t.title } else { t.muted };
        let mark = match line.mark.strip_suffix(".svg") {
            Some(_) => svg().path(SharedString::from(line.mark)).size(px(16.0)).text_color(color).into_any_element(),
            None => div()
                .font_family(MONO)
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(line.mark)
                .into_any_element(),
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(11.0))
            .py(px(9.0))
            .border_b_1()
            .border_color(t.hover)
            .text_size(px(12.0))
            .child(div().w(px(24.0)).flex().flex_shrink_0().items_center().justify_center().child(mark))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(line.name))
            .child(div().flex_shrink_0().font_family(MONO).text_color(t.muted).child(line.right))
            .when_some(line.percent, |d, percent| {
                d.child(
                    div()
                        .w(px(64.0))
                        .h(px(4.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(t.hover)
                        .child(div().h_full().w(gpui::relative(percent.clamp(0.0, 1.0))).bg(if line.on { line.color } else { t.raised })),
                )
            })
    }

    /// The jobs that run on the accounts that are not on screen.
    pub fn other_accounts(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let others: Vec<&Value> = self.saved_accounts().iter().filter(|a| a["active"] != true && a["running"] == true).collect();
        if others.is_empty() {
            return None;
        }
        let mut out = div().flex().flex_col().gap(px(6.0)).pt(px(8.0)).border_t_1().border_color(t.line).child(label(
            t,
            tr("Diğer hesaplarda çalışıyor"),
            0.12,
        ));
        for (at, account) in others.into_iter().enumerate() {
            let id = account["steamID"].clone();
            out = out.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(px(12.0))
                    .child(dot(7.0, t.ok))
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.title)
                            .child(account["accountName"].as_str().unwrap_or("-").to_owned()),
                    )
                    .child(div().flex_1().min_w_0().truncate().text_color(t.muted).child(self.job_line(account)))
                    .child(
                        div()
                            .id(("open-account", at))
                            .h(px(28.0))
                            .px(px(10.0))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .rounded_full()
                            .bg(t.bar)
                            .border_1()
                            .border_color(t.raised)
                            .cursor_pointer()
                            .hover(move |s| s.border_color(t.accent))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(tr("Hesaba geç"))
                            .on_click(cx.listener(move |s, _, _, cx| s.switch_account(id.as_str().unwrap_or_default().to_owned(), cx))),
                    ),
            );
        }
        Some(out)
    }

    // The four buttons stay under each other at every size (DESIGN.md)
    fn quick_box(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let button = |id: &'static str, icon: &'static str, name: &str| {
            div()
                .id(id)
                .h(px(34.0))
                .px(px(13.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(9.0))
                .rounded_full()
                .bg(t.bar)
                .border_1()
                .border_color(t.raised)
                .cursor_pointer()
                .hover(move |s| s.border_color(t.brand_line).text_color(t.title))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(svg().path(icon).size(px(14.0)).text_color(t.text))
                .child(self.dictionary.t(name))
        };
        panel(t)
            .overflow_hidden()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(
                div()
                    .h(px(36.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(t.line)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.muted)
                    .child(caps(self.dictionary.t("Hızlı İşlemler"), 0.16)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .py(px(if room.compact { 8.0 } else { 10.0 }))
                    .px(px(14.0))
                    .gap(px(if room.compact { 6.0 } else { 7.0 }))
                    .child(
                        button("qa-games", "again.svg", "Oyun Listesini Yenile").on_click(cx.listener(|s, _, _, cx| s.refresh_games(cx))),
                    )
                    .child(
                        button("qa-inventory", "round.svg", "Envanteri Yenile")
                            .on_click(cx.listener(|s, _, _, cx| s.refresh_inventory(cx))),
                    )
                    .child(button("qa-market", "chart.svg", "Pazarı Yenile").on_click(cx.listener(|s, _, _, cx| s.refresh_market(cx))))
                    .child(button("qa-settings", "gear.svg", "Ayarlar").on_click(cx.listener(|s, _, _, cx| s.open(Page::Settings, cx)))),
            )
    }

    /// A count with the separators of the language.
    pub fn grouped(&self, value: u64) -> String {
        let separator = match self.language.as_str() {
            "en" | "zh" => ',',
            "ru" => '\u{a0}',
            _ => '.',
        };
        let digits = value.to_string();
        // Spanish and Russian leave four digits together
        if digits.len() < 4 || (digits.len() == 4 && self.language == "es") {
            return digits;
        }
        let mut out = String::new();
        for (at, digit) in digits.chars().enumerate() {
            if at > 0 && (digits.len() - at).is_multiple_of(3) {
                out.push(separator);
            }
            out.push(digit);
        }
        out
    }

    /// The time of day as the "Time format" setting wants it.
    pub fn clock_text(&self, ms: u64) -> String {
        let twelve = match &self.cards.settings["timeFormat"] {
            Value::String(s) => s == "12",
            v => v.as_u64() == Some(12),
        };
        let Some(at) = Local.timestamp_millis_opt(ms as i64).single() else { return String::new() };
        if twelve { at.format("%I:%M:%S %p").to_string() } else { at.format("%H:%M:%S").to_string() }
    }
}

pub fn shorten(text: &str, letters: usize) -> String {
    if text.chars().count() <= letters {
        return text.to_owned();
    }
    text.chars().take(letters - 1).chain(['…']).collect()
}

/// The color of a status and of the edge around it.
fn status_color(t: Theme, status: &str) -> (Rgba, Rgba) {
    match status {
        "Hata" | "Durdu" => (t.bad, t.bad),
        "Uyarı" => (t.warn, t.warn),
        "Çalışıyor" => (t.title, t.accent),
        "Mesaj" => (t.info, t.info),
        _ => (t.ok, t.ok),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals_and_numbered_places() {
        let ru = |n: &str| fill("# one|# few|# many".into(), &[n.into()]);
        assert_eq!(["1", "3", "5", "11", "22"].map(ru), ["1 one", "3 few", "5 many", "11 many", "22 few"]);
        assert_eq!(fill("#2 item in #1|#2 items in #1".into(), &["2 h".into(), "1".into()]), "1 item in 2 h");
    }
}
