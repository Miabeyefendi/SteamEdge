//! The Hour Booster page of src/main/pages/hours.html and js/hours.js.

use gpui::{Context, Div, Entity, FontWeight, Subscription, Window, div, prelude::*};
use gpui_component::input::{InputEvent, InputState};
use serde_json::{Value, json};

use crate::card::Duration;
use crate::confirm::{Ask, Confirm};
use crate::kit::{self, Look, MONO, Room, px};
use crate::overview::fill;
use crate::shell::Shell;
use crate::{backend, now_ms};

const PRESET_HOURS: [u64; 4] = [6, 12, 18, 24];

/// The account's choices on this page; the library itself is the one of the Overview.
pub struct Hours {
    selected: Vec<u64>,
    /// 0 runs until it is stopped
    seconds: u64,
    limit: u64,
    custom_limit: bool,
}

impl Default for Hours {
    fn default() -> Self {
        Self { selected: Vec::new(), seconds: 3600, limit: 32, custom_limit: false }
    }
}

pub struct HoursInputs {
    search: Entity<InputState>,
    target: Entity<InputState>,
    limit: Entity<InputState>,
    duration: Duration,
    _subscriptions: Vec<Subscription>,
}

impl HoursInputs {
    pub fn new(search_hint: String, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint));
        let target = cx.new(|cx| InputState::new(window, cx).default_value("100"));
        let limit = cx.new(|cx| InputState::new(window, cx).default_value("32"));
        let duration = Duration::new(window, cx);
        let mut subscriptions = vec![
            cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&target, window, |shell, _, event: &InputEvent, _, cx| {
                if committed(event) {
                    shell.commit_target(cx);
                }
            }),
            cx.subscribe_in(&limit, window, |shell, input, event: &InputEvent, window, cx| {
                if committed(event) {
                    let limit = input.read(cx).value().trim().parse::<u64>().unwrap_or(1);
                    shell.set_limit(limit, cx);
                    let limit = shell.hours.limit.to_string();
                    input.update(cx, |input, cx| input.set_value(limit, window, cx));
                }
            }),
        ];
        for input in duration.inputs() {
            subscriptions.push(cx.subscribe_in(&input, window, |shell, _, event: &InputEvent, _, cx| {
                if committed(event) {
                    shell.commit_duration(cx);
                }
            }));
        }
        Self { search, target, limit, duration, _subscriptions: subscriptions }
    }

    pub fn write_pending(&mut self, window: &mut Window, cx: &mut Context<Shell>) {
        self.duration.write_pending(window, cx);
    }

    pub fn write_target(&mut self, hours: u64, window: &mut Window, cx: &mut Context<Shell>) {
        self.target.update(cx, |input, cx| input.set_value(hours.to_string(), window, cx));
    }
}

fn committed(event: &InputEvent) -> bool {
    matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. })
}

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn ids(v: &Value) -> Vec<u64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_u64).collect()
}

fn hms(s: u64) -> String {
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

impl Shell {
    /// Takes the saved choices of the account; the library has to be there for the saved games.
    pub fn restore_hours(&mut self) {
        let s = &self.cards.settings;
        let saved = s["boostDurationSec"].as_u64();
        let usual = s["boostTarget"].as_str().and_then(|t| if t == "inf" { Some(0) } else { Some(t.parse::<u64>().ok()? * 3600) });
        self.hours.seconds = match saved {
            Some(v) if v >= 60 => v,
            Some(0) if s["seqIdle"] != true => 0,
            _ => usual.filter(|v| *v > 0).unwrap_or(3600),
        };
        if let Some(limit) = s["boostMaxGames"].as_u64().filter(|v| *v > 0) {
            self.hours.limit = limit.min(32);
            self.hours.custom_limit = ![2, 8, 16, 32].contains(&limit);
        }
        if let Some(target) = s["boostSyncTargetHours"].as_u64() {
            self.hours_inputs_target = Some(target);
        }
        self.hours_inputs.duration.pending = Some(self.hours.seconds);
        if self.hours.selected.is_empty() && s["rememberBoostList"] == true {
            let saved = ids(&s["boostGameIds"]);
            self.hours.selected = self.library().iter().map(|g| number(&g["appid"])).filter(|id| saved.contains(id)).collect();
        }
    }

    fn library(&self) -> &[Value] {
        self.overview.owned.as_deref().unwrap_or_default()
    }

    fn game(&self, id: u64) -> Option<&Value> {
        self.library().iter().find(|g| g["appid"] == id)
    }

    /// The running job of this page: all at once, or one after the other.
    fn boost(&self) -> Option<&Value> {
        ["boost:tick", "hoursFarm:tick"].iter().find_map(|c| self.overview.ticks.get(*c).filter(|t| t["running"] == true))
    }

    fn flag(&self, key: &str) -> bool {
        // "repeat the queue" is on until it is turned off
        self.cards.settings[key].as_bool().unwrap_or(key == "loopQueue")
    }

    fn sync_wanted(&self) -> bool {
        self.flag("boostSync") && !self.flag("seqIdle")
    }

    /// "Highest of the selected" means nothing with one game
    fn sync_active(&self) -> bool {
        let highest = self.cards.settings["boostSyncMode"].as_str().is_none_or(|m| m == "highest");
        self.sync_wanted() && !(highest && self.hours.selected.len() < 2)
    }

    fn span_text(&self, minutes: u64) -> String {
        let tr = |s: &str, v: u64| fill(self.dictionary.t(s), &[v.to_string()]);
        match (minutes / 60, minutes % 60) {
            (0, m) => tr("# dk", m),
            (h, 0) => tr("# sa", h),
            (h, m) => format!("{} {}", tr("# sa", h), tr("# dk", m)),
        }
    }

    fn played(&self, minutes: u64) -> String {
        let mut text = format!("{:.1}", minutes as f64 / 60.0);
        if !matches!(self.language.as_str(), "en" | "zh") {
            text = text.replace('.', ",");
        }
        fill(self.dictionary.t("# sa"), &[text])
    }

    fn save_selection(&mut self, cx: &mut Context<Self>) {
        if self.cards.settings["rememberBoostList"] == true {
            let list = json!(self.hours.selected);
            self.change_setting("boostGameIds", list, cx);
        }
        cx.notify();
    }

    fn toggle_game(&mut self, id: u64, cx: &mut Context<Self>) {
        match self.hours.selected.iter().position(|x| *x == id) {
            Some(at) => {
                self.hours.selected.remove(at);
            }
            None => self.hours.selected.push(id),
        }
        self.save_selection(cx);
    }

    pub fn toggle_favorite(&mut self, id: u64, cx: &mut Context<Self>) {
        let mut list = ids(&self.cards.settings["favoriteGames"]);
        match list.iter().position(|x| *x == id) {
            Some(at) => {
                list.remove(at);
            }
            None => list.push(id),
        }
        self.change_setting("favoriteGames", json!(list), cx);
    }

    fn set_seconds(&mut self, seconds: u64, cx: &mut Context<Self>) {
        self.hours.seconds = seconds;
        self.hours_inputs.duration.pending = Some(seconds);
        self.change_setting("boostDurationSec", json!(seconds), cx);
    }

    fn commit_duration(&mut self, cx: &mut Context<Self>) {
        if self.hours_inputs.duration.pending.is_some() {
            return;
        }
        let typed = self.hours_inputs.duration.typed(cx);
        // leaving the empty boxes of an unlimited run must not turn it into a minute
        if typed != self.hours.seconds {
            self.set_seconds(typed.max(60), cx);
        }
    }

    fn commit_target(&mut self, cx: &mut Context<Self>) {
        let typed = self.hours_inputs.target.read(cx).value().trim().parse::<u64>().unwrap_or(100);
        let target = typed.clamp(1, 20000);
        if self.cards.settings["boostSyncTargetHours"] != target {
            self.hours_inputs_target = Some(target);
            self.change_setting("boostSyncTargetHours", json!(target), cx);
        }
    }

    fn set_limit(&mut self, limit: u64, cx: &mut Context<Self>) {
        self.hours.limit = limit.clamp(1, 32);
        // saved at once: the sync reads it
        self.change_setting("boostMaxGames", json!(self.hours.limit), cx);
    }

    fn flip(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>) {
        // sequential idling has a time for every game, so it cannot be unlimited
        if key == "seqIdle" && !on && self.hours.seconds == 0 {
            self.set_seconds(3600, cx);
        }
        self.change_setting(key, json!(!on), cx);
    }

    pub fn start_boost(&mut self, cx: &mut Context<Self>) {
        if self.boost().is_some() || self.hours.selected.is_empty() {
            return;
        }
        let sync = self.sync_active();
        let take = if self.flag("seqIdle") || sync { usize::MAX } else { self.hours.limit as usize };
        let games: Vec<Value> = self
            .hours
            .selected
            .iter()
            .take(take)
            .filter_map(|id| self.game(*id))
            .map(|g| json!({ "appid": g["appid"], "name": g["name"], "playtimeMin": number(&g["playtimeForever"]) }))
            .collect();
        if !sync {
            self.run_boost(games, cx);
            return;
        }
        // show what an hour sync will do before it starts: it can take days
        let arg = json!({
            "games": games,
            "mode": self.cards.settings["boostSyncMode"].as_str().unwrap_or("highest"),
            "targetHours": self.cards.settings["boostSyncTargetHours"],
        });
        let asked = backend::call(&self.app, "engine:boostSyncPlan", arg);
        cx.spawn(async move |shell, cx| {
            let plan = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| shell.planned(&plan, games, cx));
        })
        .detach();
    }

    fn planned(&mut self, plan: &Value, games: Vec<Value>, cx: &mut Context<Self>) {
        let tr = |s: &str| self.dictionary.t(s);
        if plan["ok"] != true {
            let why = plan["error"].as_str().unwrap_or("Bilinmeyen hata.");
            self.confirm =
                Some(Confirm { tag: "Hata", danger: true, title: tr("Eşitleme planı hesaplanamadı"), body: tr(why), ask: None });
            cx.notify();
            return;
        }
        let behind = number(&plan["behind"]);
        if behind == 0 {
            self.run_boost(games, cx);
            return;
        }
        let title = fill(tr("# oyun # hedefine çekilecek"), &[behind.to_string(), self.span_text(number(&plan["targetMin"]))]);
        let total = self.span_text(number(&plan["totalMs"]) / 60_000);
        let body = if plan["strategyName"] == "parallel" {
            let ends = plan["finishTimes"].as_array().cloned().unwrap_or_default();
            let mut lines = vec![
                tr("Seçili oyunların hepsi aynı anda çalışır. Hedefe ulaşan oyun listeden çıkar, kalanlar devam eder."),
                String::new(),
                fill(tr("Aynı anda açık: # oyun"), &[plan["firstActive"].to_string()]),
                String::new(),
                tr("Tahmini bitiş sırası:"),
            ];
            for end in ends.iter().take(6) {
                let after = fill(tr("# sonra"), &[self.span_text(number(&end["finishMs"]) / 60_000)]);
                lines.push(format!("· {}: {after}", end["name"].as_str().unwrap_or_default()));
            }
            if ends.len() > 6 {
                lines.push(format!("· {}", fill(tr("ve # oyun daha"), &[(ends.len() - 6).to_string()])));
            }
            lines.push(String::new());
            lines.push(format!("{} {total}", tr("Hepsinin tamamlanma süresi:")));
            lines.join("\n")
        } else {
            let mut lines = vec![
                tr(
                    "En geride kalan oyun tek başına öne çekilir; bir sonrakine yetişince ikisi birlikte devam eder ve sonunda hepsi aynı noktada buluşur.",
                ),
                String::new(),
            ];
            for (at, step) in plan["steps"].as_array().into_iter().flatten().enumerate().take(10) {
                let (from, to) = (number(&step["fromMin"]), number(&step["toMin"]));
                let line = fill(tr("# oyun: # → #"), &[step["count"].to_string(), self.span_text(from), self.span_text(to)]);
                lines.push(format!("{}. {line}  ({})", at + 1, self.span_text(to.saturating_sub(from))));
            }
            lines.push(String::new());
            lines.push(format!("{} {total}", tr("Toplam süre:")));
            lines.join("\n")
        };
        self.confirm = Some(Confirm { tag: "Saat Eşitleme", danger: false, title, body, ask: Some(Ask::Boost(games)) });
        cx.notify();
    }

    pub fn run_boost(&mut self, games: Vec<Value>, cx: &mut Context<Self>) {
        // started from somewhere else while the question was open
        if self.boost().is_some() {
            return;
        }
        let count = games.len().to_string();
        let sync = self.sync_active();
        if self.flag("seqIdle") {
            let each = if self.hours.seconds == 0 { 3600 } else { self.hours.seconds };
            let arg = json!({ "games": games, "durationMs": each * 1000, "loop": self.flag("loopQueue") });
            self.tell("engine:boostStartSeq", arg, cx);
        } else {
            let all: Vec<Value> = self
                .hours
                .selected
                .iter()
                .filter_map(|id| self.game(*id))
                .map(|g| json!({ "appid": g["appid"], "name": g["name"], "playtimeMin": number(&g["playtimeForever"]) }))
                .collect();
            let arg = json!({
                "appids": games.iter().map(|g| g["appid"].clone()).collect::<Vec<_>>(),
                "durationMs": self.hours.seconds * 1000,
                "games": games,
                "allItems": all,
            });
            self.tell("engine:boostStart", arg, cx);
        }
        let key = if sync { "# oyunla başladı (eşitleme açık)." } else { "# oyunla başladı." };
        let said = fill(self.dictionary.t(key), &[count]);
        self.push_feed("Saat Yükseltici", &said, "Çalışıyor", cx);
        self.notify("notifyBoost", self.dictionary.t("Saat Yükseltme Başladı"), said, cx);
    }

    pub fn stop_boost(&mut self, cx: &mut Context<Self>) {
        self.tell("engine:boostStop", Value::Null, cx);
        self.tell("engine:boostStopSeq", Value::Null, cx);
        let said = self.dictionary.t("Durduruldu.");
        self.push_feed("Saat Yükseltici", &said, "Durdu", cx);
        self.notify("notifyBoost", self.dictionary.t("Saat Yükseltme Durdu"), String::new(), cx);
    }

    pub fn picked_hours(&self) -> Vec<u64> {
        self.hours.selected.clone()
    }

    pub fn hours_page(&self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let boost = self.boost();
        let running = boost.is_some();
        let elapsed = boost.map_or(0, |b| match b["startedAt"].as_u64() {
            Some(since) => now_ms().saturating_sub(since) / 1000,
            None => number(&b["elapsedMs"]) / 1000,
        });
        let duration = boost.map_or(0, |b| number(&b["durationMs"]) / 1000);
        let planned = if self.flag("seqIdle") { self.hours.seconds * self.hours.selected.len() as u64 } else { self.hours.seconds };
        let syncing = self.overview.ticks.get("boost:sync").filter(|s| s["running"] == true);
        let left = if running && duration > 0 {
            hms(duration.saturating_sub(elapsed))
        } else if (running && syncing.is_none()) || (!running && self.hours.seconds == 0) {
            "∞".into()
        } else {
            hms(if self.hours.selected.is_empty() || running { 0 } else { planned })
        };

        let bar = kit::page_bar(t, room, &fill(tr("# eş zamanlı oyuna kadar"), &["32".into()]), tr("Saat Yükseltici")).child(
            div()
                .flex()
                .items_center()
                .gap(px(room.gap(18.0)))
                .child(
                    div().flex().flex_col().items_end().gap(px(4.0)).child(kit::label(t, tr("Kalan süre"), 0.14)).child(
                        div()
                            .font_family(MONO)
                            .text_size(px(18.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.title)
                            .child(left),
                    ),
                )
                .child(kit::upright(t, 34.0))
                .child(
                    kit::primary(t, "boost-start", tr("Başlat"), !running)
                        .when(!running, |d| d.on_click(cx.listener(|s, _, _, cx| s.start_boost(cx)))),
                )
                .child(
                    kit::danger(t, "boost-stop", tr("Durdur"), running)
                        .when(running, |d| d.on_click(cx.listener(|s, _, _, cx| s.stop_boost(cx)))),
                ),
        );

        let column = room.column(320.0);
        let library = self.library_box(room, if room.stacked() { room.page } else { column }, window, cx);
        let side = self.hours_side(room, cx);
        let body = if room.stacked() {
            let handle = self.selects.handle("hours");
            let tall = (room.h * 0.6).min(420.0);
            let inside = div()
                .flex()
                .flex_col()
                .child(library.h(px(tall)).flex_shrink_0().border_b_1().border_color(t.line))
                .child(self.boost_strip(room, elapsed, cx))
                .child(self.boost_queue(room, room.page, elapsed, cx).min_h(px(tall - 46.0)).flex_shrink_0())
                .child(side.flex_shrink_0().bg(t.bar).border_t_1().border_color(t.line));
            kit::scroll("hours", &handle, inside).flex_1()
        } else {
            let handle = self.selects.handle("boost-queue");
            let wide = room.page - column * 2.0 - if kit::scrolls(&handle) { 12.0 / kit::zoom() } else { 0.0 };
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(library.w(px(column)).min_h_0().flex_shrink_0().border_r_1().border_color(t.line))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(self.boost_strip(room, elapsed, cx))
                        .child(kit::scroll("boost-queue", &handle, self.boost_queue(room, wide, elapsed, cx)).flex_1()),
                )
                .child(kit::side_column(t, column).child(kit::scroll("hours-side", &self.selects.handle("hours-side"), side).flex_1()))
        };
        div().flex().flex_col().child(bar).child(body).when_some(syncing, |d, s| d.child(self.sync_bar(s)))
    }

    /// The state of an hour sync, at the bottom of the page.
    fn sync_bar(&self, d: &Value) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let target = self.span_text(number(&d["targetMin"]));
        let (title, about, share, ends) = if d["strategyName"] == "parallel" {
            let (done, total) = (number(&d["finishedOne"]), number(&d["totalSum"]));
            let left = number(&d["remainingMs"]);
            (
                fill(tr("Saat eşitleme · hedef #"), &[target]),
                fill(tr("# / # oyun hedefte · # oyun çalışıyor"), &[done.to_string(), total.to_string(), d["activeTotal"].to_string()]),
                done as f32 / total.max(1) as f32,
                if left > 0 { self.span_text(left / 60_000) } else { tr("bitiyor") },
            )
        } else {
            let (step, steps) = (number(&d["step"]), number(&d["steps"]));
            let since = d["startedAt"].as_u64().unwrap_or_else(now_ms);
            let left = number(&d["stepMs"]).saturating_sub(now_ms().saturating_sub(since));
            (
                fill(tr("Eşitleme adımı # / #"), &[step.to_string(), steps.to_string()]),
                format!(
                    "{} · {} → {} · {}",
                    fill(tr("# oyun"), &[d["ids"].as_array().map_or(0, Vec::len).to_string()]),
                    self.span_text(number(&d["fromMin"])),
                    self.span_text(number(&d["toMin"])),
                    fill(tr("hedef #"), &[target])
                ),
                step.saturating_sub(1) as f32 / steps.max(1) as f32,
                self.span_text(left / 60_000),
            )
        };
        div()
            .flex_shrink_0()
            .px(px(30.0))
            .py(px(12.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.0))
            .bg(t.boxed)
            .border_t_1()
            .border_color(t.info)
            .child(kit::dot(7.0, t.info))
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .text_size(px(12.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(title))
                    .child(div().text_color(t.muted).child(about)),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(2.0))
                            .child(kit::label(t, tr("Tahmini bitiş"), 0.14).text_color(t.off))
                            .child(
                                div().font_family(MONO).text_size(px(13.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(ends),
                            ),
                    )
                    .child(kit::progress(t, 6.0, share, t.info).w(px(150.0))),
            )
    }

    /// The library as listed: the search applied, favorites first.
    fn listed(&self, cx: &Context<Self>) -> Vec<&Value> {
        let query = self.hours_inputs.search.read(cx).value().trim().to_lowercase();
        let favorites = self.favorites();
        let mut games: Vec<&Value> = self
            .library()
            .iter()
            .filter(|g| query.is_empty() || g["name"].as_str().is_some_and(|n| n.to_lowercase().contains(&query)))
            .collect();
        games.sort_by_key(|g| !favorites.contains(&number(&g["appid"])));
        games
    }

    fn library_box(&self, room: Room, wide: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        const ROW: f32 = 57.0;
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let games = self.listed(cx);
        let left = if room.w > 1280.0 { 30.0 } else { 18.0 };
        // a narrow column has no room for the pictures
        let pictures = wide - left > 240.0;
        let head = div()
            .p(px(14.0))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(10.0))
            .border_b_1()
            .border_color(t.line)
            .child(div().flex().items_center().justify_between().child(kit::label(t, tr("Kütüphane"), 0.16)).child(
                div().font_family(MONO).text_size(px(12.0)).text_color(t.off).child(fill(tr("# bulundu"), &[games.len().to_string()])),
            ))
            .child(kit::search_field(t, &self.hours_inputs.search, window, cx));
        let out = div().pl(px(left)).flex().flex_col().bg(t.bar).child(head);
        if games.is_empty() {
            let why = if self.overview.owned.is_none() { "Steam'e bağlanılıyor..." } else { "Sonuç yok." };
            return out.child(div().p(px(24.0)).text_size(px(12.0)).text_color(t.muted).child(tr(why)));
        }
        let handle = self.selects.handle("library");
        let (range, before, after) = kit::on_screen(&handle, 10.0, games.len(), ROW, room.h);
        let favorites = self.favorites();
        let stars = self.feature("featFavorites");
        let mut list = div().p(px(10.0)).flex().flex_col().child(div().flex_shrink_0().h(px(before)));
        for game in &games[range] {
            let id = number(&game["appid"]);
            let on = self.hours.selected.contains(&id);
            let favorite = favorites.contains(&id);
            list = list.child(
                div()
                    .id(("library", id as usize))
                    .h(px(ROW - 5.0))
                    .mb(px(5.0))
                    .p(px(8.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(if on { t.brand_line } else { t.line_strong })
                    .when(on, |d| d.bg(t.selected))
                    .cursor_pointer()
                    .hover(move |s| s.border_color(t.brand_line))
                    .when(pictures, |d| d.child(kit::cover(t, id, 59.0, 28.0, 8.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .text_size(px(12.0))
                            .text_color(t.muted)
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if on { t.title } else { t.muted })
                                    .truncate()
                                    .child(game["name"].as_str().unwrap_or_default().to_owned()),
                            )
                            .child(div().font_family(MONO).child(self.played(number(&game["playtimeForever"])))),
                    )
                    .when(stars, |d| {
                        d.child(kit::star(t, ("favorite", id as usize), favorite).on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.toggle_favorite(id, cx);
                        })))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(MONO)
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if on { t.ok } else { t.off })
                            .child(if on { "✓" } else { "+" }),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.toggle_game(id, cx))),
            );
        }
        out.child(kit::scroll("library", &handle, list.child(div().flex_shrink_0().h(px(after)))).flex_1())
    }

    fn boost_strip(&self, room: Room, elapsed: u64, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let boost = self.boost();
        let count = boost.map_or(self.hours.selected.len(), |b| ids(&b["activeAppids"]).len());
        let figure = |text: String, value: String, color| {
            div()
                .flex()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.muted)
                .child(kit::caps(format!("{} ", text.trim_end()), 0.16))
                .child(div().ml(px(4.0)).font_family(MONO).text_color(color).child(kit::spaced(value, 0.16)))
        };
        kit::strip_with(
            t,
            room,
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(figure(tr("Aktif Kuyruk ·"), count.to_string(), t.ok))
                .child(div().w(gpui::px(1.0)).h(px(14.0)).bg(t.line_strong))
                .child(figure(tr("Şu Anki Oturum ·"), hms(elapsed), t.title)),
        )
        .child(kit::small_danger(t, "clear-queue", tr("Kuyruğu Boşalt")).on_click(cx.listener(|s, _, _, cx| {
            if s.boost().is_none() {
                s.hours.selected.clear();
                s.save_selection(cx);
            }
        })))
    }

    /// The games that run or will run. `wide` is the width the column has.
    fn boost_queue(&self, room: Room, wide: f32, elapsed: u64, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let boost = self.boost();
        let open = boost.map_or_else(Vec::new, |b| ids(&b["activeAppids"]));
        let around = room.list();
        let out = kit::pad(div().flex().flex_col(), around)
            .when(boost.is_none(), |d| d.children(self.other_accounts(cx).map(|o| o.px(px(18.0)).pb(px(10.0)))));
        if self.hours.selected.is_empty() {
            return out.child(
                div()
                    .px(px(18.0))
                    .py(px(48.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .text_center()
                    .child(div().text_size(px(14.0)).font_weight(FontWeight::BOLD).text_color(t.text).child(tr("Kuyruk boş")))
                    .child(
                        div()
                            .max_w(px(280.0))
                            .text_size(px(12.0))
                            .text_color(t.muted)
                            .child(tr("Soldaki kütüphaneden oyun seç - seçtiklerin burada görünür.")),
                    ),
            );
        }
        let sync = self.overview.ticks.get("boost:sync").filter(|s| s["running"] == true);
        let total_ms = sync.map_or(0, |s| number(&s["jobTotalMs"]));
        let goal = sync.map_or(0, |s| number(&s["targetMin"]));
        let duration = boost.map_or(0, |b| number(&b["durationMs"]) / 1000);
        let inside = wide - around[1] - around[3];
        let columns = (((inside + 12.0) / 292.0).floor() as u16).max(1);
        let mut list = div().grid().grid_cols(columns).gap(px(12.0));
        for (at, id) in self.hours.selected.iter().copied().enumerate() {
            let Some(game) = self.game(id) else { continue };
            let on = open.contains(&id);
            let minutes = number(&game["playtimeForever"]);
            let entry = sync.and_then(|s| s["gameEntries"].as_array()?.iter().find(|e| e["appid"] == id));
            let (share, about) = match entry {
                Some(e) if e["isFinished"] == true => (1.0, fill(tr("hedefe ulaştı · # ✓"), &[self.span_text(number(&e["currentMin"]))])),
                Some(e) => {
                    let left = number(&e["remainingMs"]);
                    let share = if total_ms > 0 { 1.0 - left as f32 / total_ms as f32 } else { 0.0 };
                    let state = tr(if on { "çalışıyor" } else { "sırada" });
                    let to = if goal > 0 { format!(" → {}", self.span_text(goal)) } else { String::new() };
                    (share, format!("{}{to} · {state}", self.span_text(number(&e["currentMin"]))))
                }
                None if goal > 0 && minutes >= goal => (0.0, format!("{} · {}", self.span_text(minutes), tr("zaten hedefte"))),
                None if on => {
                    let share = if duration > 0 { elapsed as f32 / duration as f32 } else { 0.0 };
                    (share, format!("{} · {} {}", self.span_text(minutes + elapsed / 60), tr("çalışıyor"), hms(elapsed)))
                }
                None => (0.0, format!("#{} · {}", at + 1, self.span_text(minutes))),
            };
            let share = share.clamp(0.0, 1.0);
            let edge = if on { t.accent } else { t.line_strong };
            let drop = kit::minus(t, ("drop", id as usize), t.bar).on_click(cx.listener(move |s, _, _, cx| {
                // the engine runs the list it was started with
                if s.boost().is_some() {
                    let why = s.dictionary.t("Çalışırken kuyruk değiştirilemez.");
                    s.toast(&why, false, cx);
                } else {
                    s.toggle_game(id, cx);
                }
            }));
            let names = div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .text_size(px(12.0))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if on { t.title } else { t.muted })
                        .truncate()
                        .child(game["name"].as_str().unwrap_or_default().to_owned()),
                )
                .child(div().font_family(MONO).text_color(t.muted).child(about));
            let percent = div()
                .font_family(MONO)
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if on { t.ok } else { t.off })
                .child(self.percent(format!("{:.0}", share * 100.0)));
            list = list.child(
                div()
                    .p(px(14.0))
                    .min_h(px(84.0))
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(edge)
                    .bg(if on { t.boxed } else { t.bar })
                    .child(kit::cover(t, id, 97.0, 45.0, 10.0).border_color(edge))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(names)
                                    .child(div().flex().flex_shrink_0().items_center().gap(px(8.0)).child(percent).child(drop)),
                            )
                            .child(kit::progress(t, 5.0, share, if on { t.ok } else { t.info })),
                    ),
            );
        }
        out.child(list)
    }

    fn hours_side(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let section = |name: &str| div().flex().flex_col().gap(px(10.0)).child(kit::label(t, tr(name), 0.16));
        let note = |text: String| div().text_size(px(12.0)).line_height(px(18.0)).text_color(t.warn).child(text);
        let tight = Look { radius: 10.0, side: 8.0, ..Look::inner(t) };

        // hour sync
        let on = self.flag("boostSync");
        let mode = self.cards.settings["boostSyncMode"].as_str().unwrap_or("highest").to_owned();
        let strategy = self.cards.settings["boostSyncStrategy"].as_str().unwrap_or("parallel").to_owned();
        let mut sync = kit::rows(t).child(
            kit::row(t, 12.0, !self.sync_wanted())
                .child(tr("Süreleri eşitle"))
                .child(kit::switch(t, "boostSync", on).on_click(cx.listener(move |s, _, _, cx| s.flip("boostSync", on, cx)))),
        );
        if self.sync_wanted() && !self.sync_active() {
            sync =
                sync.child(kit::row(t, 10.0, false).line_height(px(18.0)).text_color(t.off).child(
                    div().min_w_0().child(tr(
                        "Eşitleme için iki ya da daha fazla oyun gerekir; tek oyunda yine de süreyi ve sınırı ayarlayabilirsin.",
                    )),
                ));
        }
        if self.sync_wanted() {
            let targets = [("highest", "Seçililerin en yükseği"), ("manual", "Elle girilen saat"), ("library", "Kütüphanedeki en yüksek")]
                .map(|(key, text)| (key.to_owned(), tr(text)))
                .to_vec();
            sync = sync.child(
                kit::row(t, 11.0, false).child(div().flex_shrink_0().child(tr("Hedef"))).child(
                    self.select("sync-mode", tight, &mode, targets, cx, |s, key, _, cx| s.change_setting("boostSyncMode", json!(key), cx))
                        .flex_shrink(1.0)
                        .w(px(150.0)),
                ),
            );
            if mode == "manual" {
                sync = sync.child(
                    kit::row(t, 11.0, false).child(tr("Hedef saat")).child(div().w(px(92.0)).flex_shrink_0().child(kit::number_field(
                        t,
                        &self.hours_inputs.target,
                        tight,
                        12.0,
                    ))),
                );
            }
            let ways = [("parallel", "Hepsi birden"), ("staged", "Sıralı")].map(|(key, text)| (key.to_owned(), tr(text))).to_vec();
            sync = sync.child(
                kit::row(t, 11.0, true)
                    .child(
                        div().flex().flex_shrink_0().items_center().gap(px(11.0)).child(tr("Yöntem")).child(
                            div()
                                .id("sync-help")
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.muted)
                                .child("?")
                                .tooltip(self.tip("Hepsi birden: seçili oyunların tamamı aynı anda çalışır, hedefe ulaşan listeden düşer. En hızlı yol budur. Sıralı: en geride kalan oyun tek başına öne çekilir, bir sonrakine yetişince ikisi birlikte devam eder; sırasını bekleyen oyun süre kazanmaz.")),
                        ),
                    )
                    .child(
                        self.select("sync-way", tight, &strategy, ways, cx, |s, key, _, cx| {
                            s.change_setting("boostSyncStrategy", json!(key), cx)
                        })
                        .flex_shrink(1.0)
                        .w(px(120.0)),
                    ),
            );
        }
        let sync = section("Saat Eşitleme").child(sync);

        // the sync decides both the limit and the time
        let locked = self.sync_active();
        let option = |id: &'static str, text: String, chosen: bool| {
            kit::segment(t, id, text, chosen)
                .flex_1()
                .px(px(0.0))
                .font_family(MONO)
                .font_weight(FontWeight::BOLD)
                .when(locked, |d| d.cursor_default())
        };
        let mut limits = kit::segments(t).flex_wrap();
        for (id, n) in [("n2", 2_u64), ("n8", 8), ("n16", 16), ("n32", 32)] {
            let chosen = !self.hours.custom_limit && self.hours.limit == n;
            limits = limits.child(option(id, n.to_string(), chosen).h(px(36.0)).when(!locked, |d| {
                d.on_click(cx.listener(move |s, _, _, cx| {
                    s.hours.custom_limit = false;
                    s.set_limit(n, cx);
                }))
            }));
        }
        limits = limits.child(option("n-custom", tr("ÖZEL"), self.hours.custom_limit).h(px(36.0)).flex_none().when(!locked, |d| {
            d.on_click(cx.listener(|s, _, window, cx| {
                s.hours.custom_limit = true;
                let limit = s.hours.limit.to_string();
                s.hours_inputs.limit.update(cx, |input, cx| input.set_value(limit, window, cx));
                cx.notify();
            }))
        }));
        let limit = section("Eş Zamanlı Sınır")
            .when(locked, |d| d.opacity(0.42))
            .child(limits)
            .when(self.hours.custom_limit, |d| {
                d.child(kit::number_field(t, &self.hours_inputs.limit, Look::open(t), 13.0).border_color(t.focus))
            })
            .when(locked, |d| d.child(note(tr("Eşitleme açık: oyunları eşitleme çalıştırır (en fazla 32 eş zamanlı)."))));

        // run time
        let seconds = self.hours.seconds;
        let sequential = self.flag("seqIdle");
        let [h, m, s] = self.hours_inputs.duration.inputs();
        let mut presets = div().flex().flex_wrap().gap(px(4.0));
        for (id, hours) in [("h6", PRESET_HOURS[0]), ("h12", PRESET_HOURS[1]), ("h18", PRESET_HOURS[2]), ("h24", PRESET_HOURS[3])] {
            presets = presets.child(
                option(id, format!("{hours}H"), seconds == hours * 3600)
                    .min_w(px(37.0))
                    .when(!locked, |d| d.on_click(cx.listener(move |s, _, _, cx| s.set_seconds(hours * 3600, cx)))),
            );
        }
        presets = presets
            .child(
                option("unlimited", "∞".into(), seconds == 0)
                    .min_w(px(37.0))
                    .tooltip(self.tip(if sequential {
                        "Sıralı bekletmede süre oyun başınadır; sınırsız seçilemez."
                    } else {
                        "Sınırsız: sen durdurana kadar sürer"
                    }))
                    .when(sequential, |d| d.opacity(0.35))
                    .when(!locked && !sequential, |d| d.on_click(cx.listener(|s, _, _, cx| s.set_seconds(0, cx)))),
            )
            .child(option("h-custom", tr("ÖZEL"), seconds > 0 && !PRESET_HOURS.map(|h| h * 3600).contains(&seconds)).min_w(px(53.0)).when(
                !locked,
                |d| {
                    d.on_click(cx.listener(|s, _, window, cx| {
                        if s.hours.seconds == 0 {
                            s.set_seconds(3600, cx);
                        }
                        let [hours, ..] = s.hours_inputs.duration.inputs();
                        hours.update(cx, |input, cx| input.focus(window, cx));
                    }))
                },
            ));
        let time = section("Yükseltme Süresi")
            .when(locked, |d| d.opacity(0.42))
            .child(kit::clock_field(t, [&h, &m, &s], [tr("SA"), tr("DK"), tr("SN")], locked))
            .child(presets)
            .when(locked, |d| d.child(note(tr("Eşitleme açık: süreyi hedef saat belirler."))));

        let mut behaviour = kit::rows(t);
        for (key, text) in [
            ("boostAutoRestart", "Oturumu otomatik yenile"),
            ("seqIdle", "Sıralı bekletme modu"),
            ("loopQueue", "Sırayı tekrarla (kuyruk bitince baştan başlar)"),
        ] {
            let on = self.flag(key);
            // there is no queue to repeat without sequential idling
            let ready = key != "loopQueue" || sequential;
            behaviour = behaviour.child(
                kit::row(t, 12.0, key == "loopQueue")
                    .gap(px(12.0))
                    .when(!ready, |d| d.opacity(0.4))
                    .child(div().flex_1().min_w_0().child(tr(text)))
                    .child(kit::switch(t, key, on).when(ready, |d| d.on_click(cx.listener(move |s, _, _, cx| s.flip(key, on, cx))))),
            );
        }
        let behaviour = section("Davranış").child(behaviour);

        let preset =
            kit::plain(t, "save-preset", tr("Ön ayar olarak kaydet")).font_weight(FontWeight::BOLD).on_click(cx.listener(|s, _, _, cx| {
                s.change_setting("boostGameIds", json!(s.hours.selected), cx);
                s.change_setting("boostMaxGames", json!(s.hours.limit), cx);
                s.change_setting("boostDurationSec", json!(s.hours.seconds), cx);
                let games = fill(s.dictionary.t("# oyun"), &[s.hours.selected.len().to_string()]);
                let time = if s.hours.seconds > 0 { hms(s.hours.seconds) } else { "∞".into() };
                let most = fill(s.dictionary.t("en fazla # eş zamanlı"), &[s.hours.limit.to_string()]);
                let said = format!("{games} · {time} · {most}");
                s.toast(&said, true, cx);
            }));
        div()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(room.gap(18.0)))
            .children([sync, limit, time, behaviour].map(|d| d.flex_shrink_0()))
            .child(preset)
    }
}

impl Shell {
    /// The starred games; none while the stars are switched off.
    pub fn favorites(&self) -> Vec<u64> {
        if self.feature("featFavorites") { ids(&self.cards.settings["favoriteGames"]) } else { Vec::new() }
    }

    /// The explanation that shows while the pointer rests on something.
    pub fn tip(&self, text: &str) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + 'static {
        let (theme, text) = (self.theme, self.dictionary.t(text));
        move |_, cx| cx.new(|_| kit::Tip { theme, text: text.clone() }).into()
    }
}
