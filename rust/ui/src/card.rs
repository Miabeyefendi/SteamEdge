//! The Card Farming page of src/main/pages/cards.html and js/cards.js. Game pictures come with the image cache of
//! part 4, and so does "sell new cards on the market", which the page itself does in the Electron version.

use chrono::Local;
use gpui::{Context, Div, Entity, FontWeight, ScrollHandle, Stateful, Window, div, prelude::*, svg};
use gpui_component::input::InputState;
use serde_json::{Value, json};

use crate::kit::{self, MONO, Room, px};
use crate::overview::fill;
use crate::shell::{Page, Shell};

const QUEUE: &str = "cards.queue";

const MODES: [(&str, &str, &str); 7] = [
    ("sequential", "Sıralı", "Oyunları kuyruk sırasıyla tek tek çalıştırır."),
    ("most", "En Çok Kartlı", "En çok kartı kalan oyunları öne alır."),
    ("least", "En Az Kartlı", "En az kartı kalan oyunları öne alır; rozetler daha çabuk tamamlanır."),
    ("leastPlayed", "En az oynanan önce", "Oyunları oynanma süresi en az olandan başlayarak tek tek çalıştırır."),
    ("mostPlayed", "En çok oynanan önce", "Oyunları oynanma süresi en çok olandan başlayarak tek tek çalıştırır."),
    ("priority", "Öncelikli", "Öncelik listendeki oyunları önce çalıştırır."),
    (
        "fast",
        "Hızlı Mod",
        "Kısıtlı hesaplarda Steam, bir oyun belirli bir süreyi (genelde 2 saat) geçince kart düşürmeye başlar. Hızlı mod önce eşiğin altındaki oyunları birlikte çalıştırıp eşiğe çeker; eşiği geçmiş oyunlar bu sırada da açık kalır, sırayla öne çıkar ve kart düşürmeyi sürdürür. Sonra hepsini birlikte açık tutar ve öne çıkan oyunu 10-15 saniyede bir değiştirir. Yeni satın alınan bir oyunun iade hakkı 2 saati geçince kapanır.",
    ),
];

const PRESETS: [(u64, &str); 5] = [(30, "30M"), (60, "1H"), (120, "2H"), (240, "4H"), (480, "8H")];

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Filter {
    #[default]
    All,
    Low,
    High,
    Excluded,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Sort {
    #[default]
    Rank,
    Name,
    Remaining,
}

/// The account's choices on this page. The game list itself is the one of the Overview.
#[derive(Default)]
pub struct Cards {
    /// As "settings:get" answers
    pub settings: Value,
    /// The order made by hand, for the priority mode
    pub order: Vec<u64>,
    /// Games still inside their refund time
    pub refunds: Vec<u64>,
    /// Real drops of this run of the program: name, count, time
    pub drops: Vec<(String, u64, u64)>,
    mode: String,
    filter: Filter,
    sort: Sort,
    descending: bool,
}

pub struct Duration {
    hours: Entity<InputState>,
    minutes: Entity<InputState>,
    seconds: Entity<InputState>,
    /// A length that still has to be written into the boxes, which needs the window
    pub pending: Option<u64>,
}

impl Duration {
    pub fn new(window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let mut unit = |value: &str| {
            let value = value.to_owned();
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        Self { hours: unit("00"), minutes: unit("15"), seconds: unit("00"), pending: None }
    }

    pub fn write_pending(&mut self, window: &mut Window, cx: &mut Context<Shell>) {
        let Some(total) = self.pending.take() else { return };
        let parts = [total / 3600, total % 3600 / 60, total % 60].map(|v| format!("{v:02}"));
        // without an end
        let parts = if total == 0 { ["∞", "--", "--"].map(str::to_owned) } else { parts };
        for (input, value) in self.inputs().into_iter().zip(parts) {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }

    pub fn inputs(&self) -> [Entity<InputState>; 3] {
        [self.hours.clone(), self.minutes.clone(), self.seconds.clone()]
    }

    fn seconds(&self, cx: &Context<Shell>) -> u64 {
        // under 30 s is meaningless to Steam
        self.pending.unwrap_or_else(|| self.typed(cx).max(30))
    }

    /// What the boxes say
    pub fn typed(&self, cx: &Context<Shell>) -> u64 {
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().parse::<u64>().unwrap_or(0);
        read(&self.hours).min(999) * 3600 + read(&self.minutes).min(59) * 60 + read(&self.seconds).min(59)
    }
}

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn ids(v: &Value) -> Vec<u64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_u64).collect()
}

/// The games that go into the queue: without the excluded ones, in the order of the mode.
fn ordered(games: &[Value], cards: &Cards) -> Vec<Value> {
    let excluded = ids(&cards.settings["farmExcluded"]);
    let skip_unplayed = cards.settings["farmSkipUnplayed"] == true;
    let skip_refunds = cards.settings["farmSkipRecent"] == true;
    let mut list: Vec<Value> = games
        .iter()
        .filter(|g| {
            let id = number(&g["appid"]);
            !excluded.contains(&id) && !(skip_unplayed && number(&g["playtimeMin"]) == 0) && !(skip_refunds && cards.refunds.contains(&id))
        })
        .cloned()
        .collect();
    match cards.mode.as_str() {
        "most" => list.sort_by_key(|g| std::cmp::Reverse(number(&g["remaining"]))),
        "least" => list.sort_by_key(|g| number(&g["remaining"])),
        "leastPlayed" => list.sort_by_key(|g| number(&g["playtimeMin"])),
        "mostPlayed" => list.sort_by_key(|g| std::cmp::Reverse(number(&g["playtimeMin"]))),
        "priority" => list.sort_by_key(|g| cards.order.iter().position(|id| *id == number(&g["appid"])).unwrap_or(usize::MAX)),
        _ => {}
    }
    list
}

/// One line of the queue as the page shows it.
struct Row {
    id: u64,
    name: String,
    remaining: u64,
    rank: usize,
    excluded: bool,
}

/// How a row of the queue is broken into lines, by the width the list has (the container rules of edge.css).
struct RowForm {
    /// Fixed columns under the headings
    columns: bool,
    lines: usize,
    /// The progress stands in the first line, next to the number
    bar_first: bool,
    side: f32,
}

impl RowForm {
    fn new(wide: f32, waiting: &str, running: &str, top: &str) -> Self {
        let side = if wide > 620.0 { 14.0 } else { 10.0 };
        let inside = wide - side * 2.0 - 2.0;
        let letters = (waiting.chars().count().max(running.chars().count()) + top.chars().count()) as f32;
        let buttons = letters * 8.3 + 182.0;
        let (number, bar) = (inside >= 430.0, inside >= 530.0);
        let columns = wide > 1010.0;
        // 542: everything before the buttons at its smallest, with the gaps
        let lines = if columns || inside >= buttons + 542.0 {
            1
        } else if bar || (number && inside >= buttons + 102.0) {
            2
        } else {
            3
        };
        Self { columns, lines, bar_first: bar, side }
    }

    /// With the space under it
    fn height(&self) -> f32 {
        let inside = [40.0, 88.0, 116.0][self.lines - 1];
        inside + if self.side > 10.0 { 26.0 } else { 22.0 } + 8.0
    }
}

impl Shell {
    pub fn card_settings(&mut self, settings: Value) {
        if self.cards.settings.is_null() && settings["sidebarCollapsed"] == true {
            self.collapsed = Some(true);
        }
        let mode = settings["cardPriorityMode"].as_str().unwrap_or("sequential").to_owned();
        let minutes = settings["farmMaxMinutes"].as_f64().or_else(|| settings["farmMaxMinutes"].as_str()?.parse().ok());
        if let Some(minutes) = minutes.filter(|m| *m > 0.0) {
            self.duration.pending = Some(minutes as u64 * 60);
        }
        self.cards.sort = match settings["queueSort"].as_str() {
            Some("name") => Sort::Name,
            Some("remain") => Sort::Remaining,
            _ => Sort::Rank,
        };
        self.cards.mode = mode;
        self.cards.settings = settings;
    }

    fn mode(&self) -> &str {
        if self.cards.mode.is_empty() { "sequential" } else { &self.cards.mode }
    }

    /// The mode as the page names it.
    pub fn mode_name(&self) -> String {
        let mode = self.mode();
        self.dictionary.t(MODES.iter().find(|m| m.0 == mode).map_or(mode, |m| m.1))
    }

    /// The games in the order Start would run them.
    pub fn card_queue(&self) -> Vec<Value> {
        ordered(self.overview.drop.as_deref().unwrap_or_default(), &self.cards)
    }

    fn farming(&self) -> bool {
        self.overview.ticks.get("farm:tick").is_some_and(|t| t["running"] == true)
    }

    /// Start of this page and of the Overview: the queue as shown, with the mode and length chosen here.
    pub fn start_farm(&mut self, cx: &mut Context<Self>) {
        if self.farming() {
            return;
        }
        let games = ordered(self.overview.drop.as_deref().unwrap_or_default(), &self.cards);
        if games.is_empty() {
            let why = self.dictionary.t("Düşürülecek kart bulunamadı.");
            self.toast(&why, false, cx);
            return;
        }
        let tr = |s: &str| self.dictionary.t(s);
        let count = games.len().to_string();
        let mode = self.mode().to_owned();
        let mut said = fill(tr("# oyun sırada."), std::slice::from_ref(&count));
        if mode == "fast" {
            let threshold = self.cards.settings["fastMinPlaytimeMin"].as_u64().unwrap_or(120);
            let cold = games.iter().filter(|g| number(&g["playtimeMin"]) < threshold).count();
            let hot = games.len() - cold;
            said = match (cold, hot) {
                (0, _) => fill(tr("# oyunun hepsi eşiği geçmiş; kart düşmeye hemen başlıyor."), &[count]),
                (_, 0) => fill(tr("# oyun eşiğin altında; önce bu eşiğe çekilecek, sonra kart düşmeye başlayacak."), &[cold.to_string()]),
                _ => fill(
                    tr("# oyun eşiğin altında ve eşiğe çekilecek; eşiği geçmiş # oyunda kart düşmesi hemen başlıyor."),
                    &[cold.to_string(), hot.to_string()],
                ),
            };
        }
        let duration = self.duration.seconds(cx) * 1000;
        self.auto_sell_floor(cx);
        self.tell("engine:startFarm", json!({ "mode": mode, "games": games, "durationMs": duration }), cx);
        self.push_feed("Kart Düşürme", &said, "Çalışıyor", cx);
        self.notify("notifyFarm", self.dictionary.t("Kart Düşürme Başladı"), said, cx);
    }

    pub fn stop_farm(&mut self, cx: &mut Context<Self>) {
        self.tell("engine:stopFarm", Value::Null, cx);
        let said = self.dictionary.t("Durduruldu.");
        self.push_feed("Kart Düşürme", &said, "Durdu", cx);
        self.notify("notifyFarm", self.dictionary.t("Kart Düşürme Durdu"), String::new(), cx);
    }

    pub fn change_setting(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.cards.settings[key] = value.clone();
        self.tell("settings:set", json!({ key: value }), cx);
        cx.notify();
    }

    fn exclude(&mut self, id: u64, exclude: bool, cx: &mut Context<Self>) {
        let mut list = ids(&self.cards.settings["farmExcluded"]);
        list.retain(|x| *x != id);
        if exclude {
            list.push(id);
            let games = self.overview.drop.as_deref().unwrap_or_default();
            let name = games.iter().find(|g| number(&g["appid"]) == id).and_then(|g| g["name"].as_str());
            let said = fill(self.dictionary.t("# kara listeye alındı."), &[name.map_or_else(|| id.to_string(), str::to_owned)]);
            self.toast(&said, true, cx);
        }
        self.change_setting("farmExcluded", json!(list), cx);
    }

    /// Moving a game by hand switches to the priority mode, which runs that order.
    fn move_game(&mut self, id: u64, to: impl Fn(usize, usize) -> usize, cx: &mut Context<Self>) {
        let games = self.overview.drop.as_deref().unwrap_or_default();
        let mut order: Vec<u64> = ordered(games, &self.cards).iter().map(|g| number(&g["appid"])).collect();
        let Some(at) = order.iter().position(|x| *x == id) else { return };
        order.remove(at);
        order.insert(to(at, order.len()), id);
        self.cards.order = order;
        self.cards.mode = "priority".into();
        self.tell("state:set", json!({ "key": QUEUE, "value": { "removed": [], "order": self.cards.order } }), cx);
        cx.notify();
    }

    fn sort_by(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.cards.descending = self.cards.sort == sort && !self.cards.descending;
        self.cards.sort = sort;
        cx.notify();
    }

    fn rows(&self) -> Vec<Row> {
        let games = self.overview.drop.as_deref().unwrap_or_default();
        let excluded = ids(&self.cards.settings["farmExcluded"]);
        let row = |g: &Value, rank: usize, excluded: bool| Row {
            id: number(&g["appid"]),
            name: g["name"].as_str().unwrap_or_default().to_owned(),
            remaining: number(&g["remaining"]),
            rank,
            excluded,
        };
        if self.cards.filter == Filter::Excluded {
            return games.iter().filter(|g| excluded.contains(&number(&g["appid"]))).map(|g| row(g, 0, true)).collect();
        }
        let mut rows: Vec<Row> = ordered(games, &self.cards)
            .iter()
            .enumerate()
            .map(|(i, g)| row(g, i + 1, false))
            .filter(|r| match self.cards.filter {
                Filter::Low => r.remaining <= 2,
                Filter::High => r.remaining >= 3,
                _ => true,
            })
            .collect();
        match self.cards.sort {
            Sort::Rank => {}
            Sort::Name => rows.sort_by_key(|r| r.name.to_lowercase()),
            Sort::Remaining => rows.sort_by_key(|r| r.remaining),
        }
        if self.cards.descending {
            rows.reverse();
        }
        // the running ones are always on top
        let open = self.open_games();
        rows.sort_by_key(|r| !open.contains(&r.id));
        rows
    }

    fn open_games(&self) -> Vec<u64> {
        self.overview.ticks.get("farm:tick").filter(|t| t["running"] == true).map_or_else(Vec::new, |t| ids(&t["activeAppids"]))
    }

    pub fn card_page(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let running = self.farming();
        let queued = self.card_queue();
        let cards_left: u64 = queued.iter().map(|g| number(&g["remaining"])).sum();

        let left = div()
            .h(px(36.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(t.line_strong)
            .text_size(px(12.0))
            .text_color(t.muted)
            .child(kit::dot(6.0, if running { t.ok } else { t.warn }))
            .child(
                div()
                    .flex()
                    .whitespace_nowrap()
                    .child(format!("{} · ", tr("Kalan Kart")))
                    .child(div().font_family(MONO).text_color(t.title).child(cards_left.to_string())),
            );
        let bar = kit::page_bar(t, room, &tr("Görev Kontrolü"), tr("Kart Düşür")).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(room.gap(18.0)))
                .child(left)
                .child(kit::upright(t, 34.0))
                .child(
                    kit::primary(t, "farm-start", tr("Başlat"), !running)
                        .when(!running, |d| d.on_click(cx.listener(|s, _, _, cx| s.start_farm(cx)))),
                )
                .child(
                    kit::danger(t, "farm-stop", tr("Durdur"), running)
                        .when(running, |d| d.on_click(cx.listener(|s, _, _, cx| s.stop_farm(cx)))),
                ),
        );

        let strip = kit::strip(t, room, fill(tr("Düşürme Kuyruğu · # Oyun"), &[queued.len().to_string()]))
            .child(kit::small(t, "queue-refresh", tr("Yenile")).on_click(cx.listener(|s, _, _, cx| s.refresh_games(cx))));
        let side = self.card_side(room, cx);
        let body = if room.stacked() {
            let handle = self.selects.handle("card");
            let wide = room.page - if kit::scrolls(&handle) { 12.0 / kit::zoom() } else { 0.0 };
            let queue = self.queue_box(room, wide, 46.0, &handle, cx);
            let inside = div()
                .flex()
                .flex_col()
                .child(strip)
                .child(queue.min_h(px((room.h * 0.6).min(420.0) - 46.0)).flex_shrink_0())
                .child(side.flex_shrink_0().bg(t.bar).border_t_1().border_color(t.line));
            kit::scroll("card", &handle, inside).flex_1()
        } else {
            let handle = self.selects.handle("queue");
            let column = room.column(320.0);
            let wide = room.page - column - if kit::scrolls(&handle) { 12.0 / kit::zoom() } else { 0.0 };
            let queue = self.queue_box(room, wide, 0.0, &handle, cx);
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(
                    div().flex_1().min_w_0().min_h_0().flex().flex_col().child(strip).child(kit::scroll("queue", &handle, queue).flex_1()),
                )
                .child(kit::side_column(t, column).child(kit::scroll("card-side", &self.selects.handle("card-side"), side).flex_1()))
        };
        div().flex().flex_col().child(bar).child(body)
    }

    /// The list with its headings. `wide` is the width it has, `above` what stands over it in the same scrolled column.
    fn queue_box(&self, room: Room, wide: f32, above: f32, handle: &ScrollHandle, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let excluded = ids(&self.cards.settings["farmExcluded"]);
        let games = self.overview.drop.as_deref().unwrap_or_default();
        let excluded_here = games.iter().filter(|g| excluded.contains(&number(&g["appid"]))).count();
        let around = room.list();
        let wide = wide - around[1] - around[3];
        let one_line = wide > 1010.0;

        let heading = |id: &'static str, text: String, sort: Sort, cx: &mut Context<Self>| {
            let arrow = match (self.cards.sort == sort, self.cards.descending) {
                (false, _) => "",
                (true, false) => "▲",
                (true, true) => "▼",
            };
            div()
                .id(id)
                .flex()
                .flex_shrink_0()
                .cursor_pointer()
                .text_color(t.off)
                .child(kit::caps(text, if sort == Sort::Rank { 0.05 } else { 0.1 }))
                .child(div().text_color(t.title).child(arrow))
                .on_click(cx.listener(move |s, _, _, cx| s.sort_by(sort, cx)))
        };
        let lined = |d: Stateful<Div>| d.border_l_1().border_color(t.line).pl(px(8.0));
        let headings = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .text_size(px(11.0))
            .font_weight(FontWeight::BOLD)
            .child(heading("sort-rank", "#".into(), Sort::Rank, cx).w(px(34.0)).justify_center())
            .when(one_line, |d| d.child(div().w(px(85.0))))
            .child(heading("sort-name", tr("Oyun Adı"), Sort::Name, cx).when(one_line, |d| d.w(px(150.0))))
            .child(lined(heading("sort-left", tr("Kalan"), Sort::Remaining, cx)).when(one_line, |d| d.w(px(64.0))))
            .when(one_line, |d| {
                d.child(div().border_l_1().border_color(t.line).pl(px(8.0)).text_color(t.off).child(kit::caps("APP-ID", 0.1)))
            });
        let mut filters = kit::segments(t).flex_wrap();
        for (id, text, filter) in [
            ("all", tr("Hepsi"), Filter::All),
            ("low", fill(tr("#-# Kart"), &["1".into(), "2".into()]), Filter::Low),
            ("high", fill(tr("#+ Kart"), &["3".into()]), Filter::High),
            ("excluded", fill(tr("Kara listedekiler · #"), &[excluded_here.to_string()]), Filter::Excluded),
        ] {
            filters = filters.child(kit::segment(t, id, text, self.cards.filter == filter).on_click(cx.listener(move |s, _, _, cx| {
                s.cards.filter = filter;
                cx.notify();
            })));
        }
        let head = div()
            .px(px(14.0))
            .pb(px(12.0))
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_x(px(14.0))
            .gap_y(px(8.0))
            .child(headings)
            .child(filters);

        let rows = self.rows();
        let out = kit::pad(div().flex().flex_col(), around).child(head);
        if rows.is_empty() {
            let why = if self.overview.drop.is_none() {
                "Steam'e bağlanılıyor..."
            } else if self.cards.filter == Filter::Excluded {
                "Kara listede oyun yok. Kuyruktaki bir oyunun yanındaki kırmızı düğmeyle ekleyebilirsin."
            } else if games.is_empty() {
                "Düşürülecek kart kalmamış."
            } else {
                "Bu filtreye uyan oyun yok."
            };
            return out.child(div().p(px(16.0)).text_size(px(12.0)).text_color(t.muted).child(tr(why)));
        }
        let form = RowForm::new(wide, &tr("Bekliyor"), &tr("Çalışıyor"), &tr("En Öne Al"));
        let tall = if self.cards.filter == Filter::Excluded { 74.0 } else { form.height() };
        // hundreds of games: only the ones on screen are drawn
        let (range, before, after) = kit::on_screen(handle, above + around[0] + 50.0, rows.len(), tall, room.h);
        out.child(div().flex_shrink_0().h(px(before)))
            .children(self.queue_rows(&rows[range], &form, cx))
            .child(div().flex_shrink_0().h(px(after)))
    }

    fn queue_rows(&self, rows: &[Row], form: &RowForm, cx: &mut Context<Self>) -> Vec<Div> {
        let t = self.theme;
        let tick = self.overview.ticks.get("farm:tick");
        let current = tick.map_or(0, |t| number(&t["currentAppid"]));
        let turn = tick.map_or(0.0, |t| {
            let duration = number(&t["durationMs"]);
            if duration == 0 { 0.0 } else { (number(&t["elapsedMs"]) as f32 / duration as f32).min(1.0) }
        });
        let open = self.open_games();
        let step = |id: &'static str, n: usize, icon: &'static str| {
            div()
                .id((id, n))
                .w(px(26.0))
                .h(px(28.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(t.selected))
                .child(svg().path(icon).size(px(14.0)).text_color(t.muted))
        };
        let line = || div().flex().items_center().gap(px(12.0));
        let mut out = Vec::new();
        for row in rows {
            let id = row.id;
            let n = id as usize;
            let on = open.contains(&id);
            let edge = if on { t.accent } else { t.line_strong };
            let frame = div()
                .mb(px(8.0))
                .flex_shrink_0()
                .rounded(px(12.0))
                .border_1()
                .border_color(edge)
                .bg(if on { t.boxed } else { t.bar })
                .hover(move |s| s.border_color(t.brand_line));
            let picture = kit::cover(t, id, 85.0, 40.0, 10.0);
            let name = div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(t.title).truncate().child(row.name.clone());
            let remaining = fill(self.dictionary.t("# kalan"), &[row.remaining.to_string()]);
            let small = div().flex_shrink_0().text_size(px(12.0)).text_color(t.muted);
            if row.excluded {
                out.push(
                    frame
                        .h(px(66.0))
                        .px(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(picture)
                        .child(name.flex_1().min_w_0())
                        .child(small.child(remaining))
                        .child(
                            div()
                                .w(px(84.0))
                                .flex_shrink_0()
                                .font_family(MONO)
                                .text_size(px(12.0))
                                .text_color(t.muted)
                                .child(id.to_string()),
                        )
                        .child(
                            kit::plain(t, ("unexclude", n), self.dictionary.t("Kara Listeden Çıkar"))
                                .h(px(28.0))
                                .px(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .on_click(cx.listener(move |s, _, _, cx| s.exclude(id, false, cx))),
                        ),
                );
                continue;
            }
            let rank = div()
                .w(px(34.0))
                .h(px(26.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .border_1()
                .border_color(edge)
                .font_family(MONO)
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if on { t.warn } else { t.muted })
                .child(format!("#{}", row.rank));
            let number = div().flex_shrink_0().font_family(MONO).text_size(px(12.0)).text_color(t.muted);
            let number = if form.columns {
                number.w(px(84.0)).border_l_1().border_color(t.line).pl(px(8.0)).child(id.to_string())
            } else {
                number.flex().child(div().opacity(0.7).child("ID ")).child(id.to_string())
            };
            let progress =
                kit::progress(t, 5.0, if id == current { turn } else { 0.0 }, t.info).flex_1().flex_basis(px(90.0)).min_w(px(60.0));
            let state = div()
                .h(px(26.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(12.0))
                .border_1()
                .border_color(edge)
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if on { t.title } else { t.muted })
                .whitespace_nowrap()
                .child(kit::caps(self.dictionary.t(if on { "Çalışıyor" } else { "Bekliyor" }), 0.1));
            let buttons = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(8.0))
                .child(state)
                .child(
                    div()
                        .p(px(3.0))
                        .flex()
                        .gap(px(4.0))
                        .rounded(px(12.0))
                        .bg(t.bar)
                        .border_1()
                        .border_color(t.line)
                        .child(
                            step("up", n, "step-up.svg")
                                .on_click(cx.listener(move |s, _, _, cx| s.move_game(id, |at, _| at.saturating_sub(1), cx))),
                        )
                        .child(
                            step("down", n, "step-down.svg")
                                .on_click(cx.listener(move |s, _, _, cx| s.move_game(id, |at, len| (at + 1).min(len), cx))),
                        ),
                )
                .child(
                    kit::plain_with(t, ("top", n), Some("top.svg"), self.dictionary.t("En Öne Al"))
                        .h(px(28.0))
                        .px(px(12.0))
                        .gap(px(6.0))
                        .font_weight(FontWeight::BOLD)
                        .on_click(cx.listener(move |s, _, _, cx| s.move_game(id, |_, _| 0, cx))),
                )
                .child(
                    div()
                        .id(("exclude", n))
                        .size(px(28.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .border_1()
                        .border_color(t.danger)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.selected))
                        .child(svg().path("close.svg").size(px(14.0)).text_color(t.bad))
                        .on_click(cx.listener(move |s, _, _, cx| s.exclude(id, true, cx))),
                );
            let first = line().h(px(40.0)).child(rank).child(picture).child(if form.columns {
                name.w(px(150.0)).flex_shrink_0()
            } else {
                name.flex_1().flex_basis(px(120.0)).min_w_0()
            });
            let first = first.child(small.w(px(64.0)).border_l_1().border_color(t.line).pl(px(8.0)).child(remaining));
            let lines = match *form {
                RowForm { lines: 1, .. } => vec![first.child(number).child(progress).child(buttons)],
                RowForm { lines: 2, bar_first: true, .. } => vec![first.child(number).child(progress), line().justify_end().child(buttons)],
                RowForm { lines: 2, .. } => vec![first.child(number), line().child(progress).child(buttons)],
                _ => vec![first, line().h(px(16.0)).child(number).child(progress), line().justify_end().child(buttons)],
            };
            out.push(
                frame
                    .h(px(form.height() - 8.0))
                    .px(px(form.side))
                    .when(!on, |d| d.opacity(0.5))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(12.0))
                    .children(lines),
            );
        }
        out
    }

    fn card_side(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let mode = self.mode();

        let mut modes = div().flex().flex_col().gap(px(6.0));
        let mut hint = "";
        for (id, name, about) in MODES {
            let on = mode == id;
            if on {
                hint = about;
            }
            modes = modes.child(kit::choice(t, id, tr(name), on).on_click(cx.listener(move |s, _, _, cx| {
                s.cards.mode = id.to_owned();
                cx.notify();
            })));
        }
        let modes = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(kit::label(t, tr("Düşürme Modu"), 0.16))
            .child(modes)
            .child(div().text_size(px(12.0)).text_color(t.off).child(tr(hint)));

        let chosen = self.duration.seconds(cx);
        let mut presets = div().flex().flex_wrap().gap(px(6.0));
        for (minutes, name) in PRESETS {
            presets = presets.child(
                kit::segment(t, name, name, chosen == minutes * 60).px(px(9.0)).font_family(MONO).font_weight(FontWeight::BOLD).on_click(
                    cx.listener(move |s, _, _, cx| {
                        s.duration.pending = Some(minutes * 60);
                        cx.notify();
                    }),
                ),
            );
        }
        // the fast mode keeps its own time
        let timer = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .when(mode == "fast", |d| d.opacity(0.45))
            .child(kit::label(t, tr("Oturum Zamanlayıcı"), 0.16))
            .child(kit::clock_field(
                t,
                [&self.duration.hours, &self.duration.minutes, &self.duration.seconds],
                [tr("SA"), tr("DK"), tr("SN")],
                mode == "fast",
            ))
            .child(presets);

        let mut rows = div().px(px(16.0)).py(px(4.0)).flex().flex_col();
        for (at, (key, name, about)) in [
            ("farmAutoSell", "Pazarda Otomatik Satış", "Düşen kartı medyan fiyattan satışa koyar"),
            ("farmSkipRecent", "İade Süresindeki Oyunları Atla", "Son 14 günde alınıp 2 saatten az oynanan oyunlardan kart düşürülmez"),
            ("notifyCardDrop", "Kart Düştüğünde Bildir", "Masaüstü bildirimi gönder"),
            ("farmAchUnlock", "Başarım Kilitlerini Aç", "Kart düşürürken 20-40 dakikada bir başarım aç"),
        ]
        .into_iter()
        .enumerate()
        {
            let on = self.cards.settings[key] == true;
            rows = rows.child(kit::option_row(t, tr(name), tr(about), 12.0).when(at < 3, |d| d.border_b_1().border_color(t.hover)).child(
                kit::switch(t, key, on).on_click(cx.listener(move |s, _, _, cx| {
                    s.change_setting(key, json!(!on), cx);
                    // the refund list is read with the games
                    if key == "farmSkipRecent" {
                        s.load_overview(cx);
                    }
                })),
            ));
        }
        let automation = kit::panel(t).child(kit::box_head(t, tr("Otomasyon"))).child(rows);

        let mut drops = kit::panel(t).overflow_hidden().child(kit::box_head(t, tr("Son Düşüşler")).child(
            div().font_family(MONO).text_size(px(12.0)).text_color(t.off).child(fill(tr("# öğe"), &[self.cards.drops.len().to_string()])),
        ));
        if self.cards.drops.is_empty() {
            drops = drops
                .child(div().px(px(16.0)).py(px(14.0)).text_size(px(12.0)).text_color(t.off).child(tr("Bu oturumda henüz kart düşmedi.")));
        }
        for (at, (name, count, time)) in self.cards.drops.iter().enumerate() {
            drops = drops.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(11.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_shrink_0()
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(t.ok)
                            .bg(t.hover)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(kit::dot(8.0, t.ok)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.title)
                                    .child(fill(tr("# kart düştü"), &[count.to_string()])),
                            )
                            .child(div().truncate().text_color(t.off).child(format!("{name} · {}", self.local_time(*time)))),
                    )
                    .child(kit::quiet(t, ("drop", at), tr("Envanter")).on_click(cx.listener(|s, _, _, cx| s.open(Page::Inventory, cx)))),
            );
        }
        div().p(px(18.0)).flex().flex_col().gap(px(room.gap(18.0))).children([modes, timer, automation, drops].map(|d| d.flex_shrink_0()))
    }

    /// A real drop the engine saw: listed here and, if wanted, told on the desktop.
    pub fn card_dropped(&mut self, name: &str, count: u64, cx: &mut Context<Self>) {
        self.cards.drops.insert(0, (name.to_owned(), count, Local::now().timestamp_millis() as u64));
        self.cards.drops.truncate(12);
        self.auto_sell_dropped(Some(name.to_owned()), cx);
        if self.cards.settings["notifyCardDrop"] == true {
            let title = fill(self.dictionary.t("# kart düştü"), &[count.to_string()]);
            self.notify("notifyCardDrop", title, name.to_owned(), cx);
        }
    }
}
