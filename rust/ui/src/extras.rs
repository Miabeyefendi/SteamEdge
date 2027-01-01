//! What hangs around the pages: the connection strip (connection.js), the notification list and the visibility menu (topbar.js),
//! the command palette and the shortcuts (palette.js, utils/quickNav.js).

use gpui::{Context, Div, Entity, Focusable, FontWeight, Keystroke, Rgba, Subscription, Window, div, prelude::*};
use gpui_component::input::{Input, InputEvent, InputState};
use serde_json::{Value, json};

use crate::fit;
use crate::inventory_page::{number, text};
use crate::kit::{self, Look, MONO, Room, px};
use crate::now_ms;
use crate::overview::fill;
use crate::shell::{Page, Shell};

pub const STATES: [(&str, &str); 3] = [("online", "Çevrimiçi"), ("away", "Dışarıda"), ("invisible", "Görünmez")];
const GROUPS: [&str; 4] = ["Sayfalar", "Ayarlar", "Hesap", "İşlemler"];

#[derive(Default)]
pub struct Extras {
    /// The connection of the account on screen, as "engine:status" tells it
    pub connection: Value,
    pub playing_blocked: bool,
    pub notifications_open: bool,
    /// The newest entry of the feed the list has shown
    pub seen: u64,
    pub visibility_open: bool,
    pub visibility_closed: Option<std::time::Instant>,
    palette: Option<Palette>,
    /// When the first card of this run of the program dropped and how many since
    drops: Option<(u64, u64)>,
    help: bool,
    /// The choices of the welcome window: the pages switched off and the scale
    setup_off: Vec<&'static str>,
    setup_scale: Option<i64>,
}

struct Palette {
    input: Entity<InputState>,
    at: usize,
    _changed: Subscription,
}

#[derive(Clone)]
enum Run {
    Go(Page),
    Section(&'static str),
    Setting(usize),
    Switch(String),
    AddAccount,
    SignOut,
    StartCards,
    StopCards,
    StartHours,
    StopHours,
    Update,
    Notifications,
    Help,
}

struct Command {
    group: &'static str,
    label: String,
    hint: String,
    keywords: String,
    run: Run,
}

/// Lower case without accents, the dotted and dotless i the same.
fn fold(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| match c {
            'İ' | 'I' | 'ı' | 'í' => 'i',
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ö' | 'Ö' | 'ó' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' | 'ú' => 'u',
            'ä' | 'Ä' | 'á' => 'a',
            'é' => 'e',
            'ñ' => 'n',
            c => c,
        })
        .collect();
    plain.to_lowercase().replace('ß', "ss").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn score_one(words: &[&str], folded: &str) -> u32 {
    let mut total = 0;
    for word in words {
        let Some(at) = folded.find(word) else { return 0 };
        total += if at == 0 {
            100
        } else if folded[..at].ends_with(' ') {
            70
        } else {
            30
        };
    }
    total + 20u32.saturating_sub(folded.len() as u32 / 4)
}

// every word has to be there; a match only in the keywords ranks below any match in the name
pub fn score(query: &str, label: &str, keywords: &str) -> u32 {
    let query = fold(query);
    let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return 1;
    }
    let label = fold(label);
    match score_one(&words, &label) {
        0 if !keywords.is_empty() => match score_one(&words, &format!("{label} {}", fold(keywords))) {
            0 => 0,
            s => (s / 4).max(1),
        },
        s => s,
    }
}

/// Ctrl+1..7 are the pages of the side menu as shown, 8 the chat, 9 the settings.
fn shortcut(n: u32, menu: &[Page], chat: bool) -> Option<Page> {
    match n {
        1..=7 => menu.get(n as usize - 1).copied(),
        8 => chat.then_some(Page::Chat),
        9 => Some(Page::Settings),
        _ => None,
    }
}

impl Shell {
    pub fn menu_pages(&self) -> Vec<Page> {
        Page::ordered(self.cards.settings["navOrder"].as_str().unwrap_or_default()).into_iter().filter(|p| self.has(*p)).collect()
    }

    // ---- connection ----

    pub fn read_connection(&mut self, cx: &mut Context<Self>) {
        self.ask("engine:connectionStatus", Value::Null, cx, |shell, reply, _| {
            shell.extras.playing_blocked = reply["playingBlocked"] == true;
            shell.extras.connection = reply;
        });
    }

    fn connection_text(&self, d: &Value) -> String {
        let tr = |s: &str| self.dictionary.t(s);
        let attempts = number(&d["attemptCount"]).max(1).to_string();
        match text(&d["condition"]) {
            "dropped" => {
                let cause = d["cause"].as_str().map(|c| format!(" ({})", tr(c))).unwrap_or_default();
                format!("{}{cause}", tr("Steam bağlantısı koptu."))
            }
            "connecting" if d["trying"] == true => fill(tr("Steam bağlantısı koptu. Bağlanılıyor (deneme #)..."), &[attempts]),
            "connecting" => {
                let left = d["nextAt"].as_u64().map_or_else(|| number(&d["waitMs"]), |at| at.saturating_sub(now_ms()));
                let seconds = ((left + 500) / 1000).max(1).to_string();
                let limit = number(&d["limitValue"]);
                if limit > 0 && number(&d["attemptCount"]).max(1) <= limit {
                    fill(
                        tr("Steam bağlantısı koptu. # sn sonra yeniden denenecek (deneme # / #)."),
                        &[seconds, attempts, limit.to_string()],
                    )
                } else {
                    fill(tr("Steam bağlantısı koptu. # sn sonra yeniden denenecek (deneme #)."), &[seconds, attempts])
                }
            }
            "abandoned" if d["permanent"] == true => tr(if number(&d["eresult"]) == 34 {
                "Bu hesap başka bir oturumda açıldı; SteamEdge yeniden bağlanmıyor."
            } else {
                "Steam bu hesabın kayıtlı oturumunu artık kabul etmiyor. Yeniden giriş yap."
            }),
            "abandoned" if number(&d["attemptCount"]) > 0 => {
                fill(tr("Steam bağlantısı # denemede kurulamadı; yeniden bağlanma durdu."), &[attempts])
            }
            "abandoned" => tr("Steam bağlantısı koptu; yeniden bağlanma kapalı."),
            "connected" if d["reconnected"] == true => {
                fill(tr("Steam bağlantısı geri geldi, # oyun yeniden açıldı."), &[number(&d["gameEntries"]).to_string()])
            }
            _ => String::new(),
        }
    }

    pub fn connection_heard(&mut self, data: &Value, cx: &mut Context<Self>) {
        if data["activeIds"] != true {
            self.read_connection(cx);
            return;
        }
        self.extras.connection = data.clone();
        self.settings.connection_heard(data);
        let said = self.connection_text(data);
        let title = self.dictionary.t("Steam Bağlantısı");
        if data["condition"] == "dropped" {
            self.push_feed(&title, &said, "Hata", cx);
            // with reconnecting off "abandoned" follows at once
            if data["limitValue"] != 0 {
                let (title, body) = (self.dictionary.t("Steam Bağlantısı Koptu"), self.dictionary.t("Yeniden bağlanılıyor..."));
                self.notify("notifyError", title, body, cx);
            }
        } else if data["condition"] == "connected" && data["reconnected"] == true {
            self.push_feed(&title, &said, "Başarılı", cx);
        }
        cx.notify();
    }

    /// A game of the account is open on another device; Steam lets one session play.
    pub fn playing_heard(&mut self, data: &Value, cx: &mut Context<Self>) {
        if data["activeIds"] != true {
            self.read_connection(cx);
            return;
        }
        self.extras.playing_blocked = data["blocked"] == true;
        let blocked = self.extras.playing_blocked;
        let title = self.dictionary.t("Steam Bağlantısı");
        let said = self.dictionary.t(if blocked {
            "Hesapta başka bir cihazda oyun açıldı; SteamEdge oyunlarını beklemeye aldı."
        } else {
            "Diğer cihazdaki oyun kapandı; SteamEdge oyunlarını yeniden açtı."
        });
        self.push_feed(&title, &said, if blocked { "Uyarı" } else { "Başarılı" }, cx);
    }

    pub fn strip_shown(&self) -> bool {
        self.extras.playing_blocked || matches!(text(&self.extras.connection["condition"]), "dropped" | "connecting" | "abandoned")
    }

    pub fn connection_strips(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let t = self.theme;
        let strip = |color: Rgba, said: String| {
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(20.0))
                .py(px(9.0))
                .border_b_1()
                .border_color(color)
                .bg(t.strip)
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(kit::dot(7.0, color))
                .child(div().min_w_0().child(said))
        };
        let mut out = Vec::new();
        let d = &self.extras.connection;
        let condition = text(&d["condition"]);
        if matches!(condition, "dropped" | "connecting" | "abandoned") {
            let color = if condition == "connecting" { t.warn } else { t.danger };
            let mut line = strip(color, self.connection_text(d));
            if condition == "abandoned" {
                // a sign-in Steam does not take any more is not brought back by reconnecting
                let relogin = d["needsLogin"] == true || d["tokenInvalid"] == true;
                let (label, edge) = if relogin { ("Giriş yap", t.bad) } else { ("Yeniden Bağlan", color) };
                line = line.child(
                    kit::button("reconnect", 28.0, 12.0)
                        .ml_auto()
                        .border_color(edge)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(edge)
                        .child(kit::caps(self.dictionary.t(label), 0.1))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if relogin {
                                s.relogin(Value::Null, cx);
                                return;
                            }
                            s.ask("engine:reconnect", Value::Null, cx, |shell, reply, cx| {
                                if reply["ok"] != true {
                                    let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Yeniden bağlanılamadı."));
                                    shell.toast(&why, false, cx);
                                }
                            });
                        })),
                );
            }
            out.push(line);
        }
        if self.extras.playing_blocked {
            out.push(strip(
                t.warn,
                self.dictionary.t("Bu hesapta başka bir cihazda oyun açık. SteamEdge kendi oyunlarını o oyun kapanınca yeniden açacak."),
            ));
        }
        out
    }

    /// After the third card and every twentieth: how long the cards left will take at this pace.
    pub fn card_eta(&mut self, dropped: u64, cx: &mut Context<Self>) {
        let (_, count) = self.extras.drops.get_or_insert((now_ms(), 0));
        let before = *count;
        *count += dropped.max(1);
        if !((before < 3 && *count >= 3) || *count / 20 > before / 20) {
            return;
        }
        // the list of games is read again after a drop
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
            let _ = this.update(cx, |shell, cx| {
                let Some((since, count)) = shell.extras.drops else { return };
                let left: u64 = shell.overview.drop.iter().flatten().map(|g| number(&g["remaining"])).sum();
                if left == 0 {
                    return;
                }
                let minutes = ((left * now_ms().saturating_sub(since) / count + 30_000) / 60_000).max(1);
                let part = |key: &str, n: u64| fill(shell.dictionary.t(key), &[n.to_string()]);
                let time = match (minutes / 60, minutes % 60) {
                    (0, m) => part("# dk", m),
                    (h, 0) => part("# sa", h),
                    (h, m) => format!("{} {}", part("# sa", h), part("# dk", m)),
                };
                let body = fill(shell.dictionary.t("Kalan kart: #, tahmini bitiş: #"), &[left.to_string(), time]);
                let title = shell.dictionary.t("Kart Düşürme Tahmini");
                shell.notify("notifyFarm", title, body, cx);
            });
        })
        .detach();
    }

    // ---- the menus of the top bar ----

    pub fn unread_notifications(&self) -> bool {
        self.feed().first().is_some_and(|e| number(&e["ts"]) > self.extras.seen)
    }

    pub fn toggle_notifications(&mut self, cx: &mut Context<Self>) {
        self.extras.notifications_open = !self.just_closed("Bildirimler") && !self.extras.notifications_open;
        self.extras.visibility_open = false;
        self.menu_open = false;
        self.extras.seen = self.feed().first().map_or(0, |e| number(&e["ts"]));
        cx.notify();
    }

    pub fn visibility(&self) -> (&'static str, &'static str) {
        STATES.into_iter().find(|s| self.cards.settings["personaState"] == s.0).unwrap_or(STATES[0])
    }

    // ---- palette and shortcuts ----

    fn commands(&self, query: &str) -> Vec<Command> {
        let tr = |s: &str| self.dictionary.t(s);
        let mut out = Vec::new();
        let add = |out: &mut Vec<Command>, group, label: String, hint: String, run| {
            out.push(Command { group, label, hint, keywords: String::new(), run });
        };
        let menu = self.menu_pages();
        let chat = self.has(Page::Chat);
        for page in menu.iter().copied().chain(chat.then_some(Page::Chat)).chain([Page::Settings]) {
            let keys = (1..=9).find(|n| shortcut(*n, &menu, chat) == Some(page)).map_or_else(String::new, |n| format!("Ctrl+{n}"));
            add(&mut out, GROUPS[0], tr(page.name()), keys, Run::Go(page));
        }
        for (id, name) in crate::settings_page::SECTIONS {
            add(&mut out, GROUPS[1], tr(name), tr("Ayarlar"), Run::Section(id));
        }
        // single settings appear once something is typed
        if !query.trim().is_empty() {
            for (at, row) in crate::settings_page::entries() {
                let name = crate::settings_page::SECTIONS.iter().find(|s| s.0 == row.section).map_or_else(String::new, |s| tr(s.1));
                let keywords = format!("{name} {}", tr(row.tip));
                out.push(Command { group: GROUPS[1], label: tr(row.label), hint: name, keywords, run: Run::Setting(at) });
            }
        }
        for a in self.saved_accounts().iter().filter(|a| a["active"] != true) {
            let label = format!("{}: {}", tr("Hesaba geç"), a["accountName"].as_str().unwrap_or("-"));
            add(&mut out, GROUPS[2], label, String::new(), Run::Switch(text(&a["steamID"]).to_owned()));
        }
        add(&mut out, GROUPS[2], tr("Hesap Ekle"), String::new(), Run::AddAccount);
        add(&mut out, GROUPS[2], tr("Çıkış Yap"), String::new(), Run::SignOut);
        let running = |channel: &str| self.overview.ticks.get(channel).is_some_and(|t| t["running"] == true);
        let action = |name: &str, page: Page| format!("{} · {}", tr(name), tr(page.name()));
        match self.page {
            Page::Card | Page::Overview => {
                let (name, run) = if running("farm:tick") { ("Durdur", Run::StopCards) } else { ("Başlat", Run::StartCards) };
                add(&mut out, GROUPS[3], action(name, Page::Card), String::new(), run);
            }
            Page::Hours => {
                let on = running("hoursFarm:tick") || running("boost:tick");
                let (name, run) = if on { ("Durdur", Run::StopHours) } else { ("Başlat", Run::StartHours) };
                add(&mut out, GROUPS[3], action(name, Page::Hours), String::new(), run);
            }
            _ => {}
        }
        if self.feature("topUpdate") {
            add(&mut out, GROUPS[3], tr("Güncellemeleri denetle"), String::new(), Run::Update);
        }
        if self.feature("topNotif") {
            add(&mut out, GROUPS[3], tr("Bildirimler"), String::new(), Run::Notifications);
        }
        add(&mut out, GROUPS[3], tr("Kısayolları göster"), "?".into(), Run::Help);
        out
    }

    // grouped, the best first in each group
    fn shown_commands(&self, query: &str) -> Vec<Command> {
        let mut ranked: Vec<(u32, Command)> =
            self.commands(query).into_iter().map(|c| (score(query, &c.label, &c.keywords), c)).filter(|c| c.0 > 0).collect();
        if !query.trim().is_empty() {
            ranked.sort_by_key(|c| std::cmp::Reverse(c.0));
        }
        let limit = if query.trim().is_empty() { 12 } else { 8 };
        let mut groups: Vec<Vec<Command>> = GROUPS.iter().map(|_| Vec::new()).collect();
        for (_, command) in ranked {
            let n = GROUPS.iter().position(|g| *g == command.group).unwrap_or(0);
            if groups[n].len() < limit {
                groups[n].push(command);
            }
        }
        groups.into_iter().flatten().collect()
    }

    fn query(&self, cx: &Context<Self>) -> String {
        self.extras.palette.as_ref().map_or_else(String::new, |p| p.input.read(cx).value().to_string())
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = self.dictionary.t("Komut ara...");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let changed = cx.subscribe_in(&input, window, |shell, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(p) = &mut shell.extras.palette
            {
                p.at = 0;
                cx.notify();
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.extras.palette = Some(Palette { input, at: 0, _changed: changed });
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.extras.palette = None;
        window.blur(cx);
        cx.notify();
    }

    fn run_command(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.query(cx);
        let Some(command) = self.shown_commands(&query).into_iter().nth(at) else { return };
        self.close_palette(window, cx);
        match command.run {
            Run::Go(page) => self.open(page, cx),
            Run::Section(id) => {
                self.open(Page::Settings, cx);
                self.show_section(id);
            }
            Run::Setting(at) => {
                self.open(Page::Settings, cx);
                self.show_setting(at, window, cx);
            }
            Run::Switch(id) => self.switch_account(id, cx),
            Run::AddAccount => self.tell("accounts:startAdd", Value::Null, cx),
            Run::SignOut => self.ask_sign_out(cx),
            Run::StartCards => self.start_farm(cx),
            Run::StopCards => self.stop_farm(cx),
            Run::StartHours => self.start_boost(cx),
            Run::StopHours => self.stop_boost(cx),
            Run::Update => self.check_update(cx),
            Run::Notifications => self.toggle_notifications(cx),
            Run::Help => self.extras.help = true,
        }
        cx.notify();
    }

    /// True when the key was a shortcut and nothing else may have it.
    pub fn key(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = stroke.key.as_str();
        if stroke.modifiers.control && !stroke.modifiers.alt && ["+", "=", "-", "0"].contains(&key) {
            let now = self.cards.settings["uiScale"].as_i64().unwrap_or(100);
            let next = if key == "0" { 100 } else { fit::step_scale(now, key != "-") };
            if next != fit::normalize_scale(now) {
                self.change_setting("uiScale", json!(next), cx);
            }
            return true;
        }
        if self.sign_in.is_some() || self.setup_shown() {
            return false;
        }
        let ctrl = stroke.modifiers.control && !stroke.modifiers.alt && !stroke.modifiers.shift;
        if key == "escape" && (self.extras.help || self.extras.notifications_open || self.extras.visibility_open) {
            (self.extras.help, self.extras.notifications_open, self.extras.visibility_open) = (false, false, false);
            cx.notify();
            return true;
        }
        if ctrl && key == "k" {
            if self.extras.palette.is_some() {
                self.close_palette(window, cx);
            } else if self.confirm.is_none() {
                self.open_palette(window, cx);
            }
            return true;
        }
        if self.extras.palette.is_some() {
            let query = self.query(cx);
            let count = self.shown_commands(&query).len();
            let at = self.extras.palette.as_ref().map_or(0, |p| p.at);
            match key {
                "up" | "down" if count > 0 => {
                    let next = (at + if key == "down" { 1 } else { count - 1 }) % count;
                    if let Some(p) = &mut self.extras.palette {
                        p.at = next;
                    }
                    cx.notify();
                }
                "enter" => self.run_command(at, window, cx),
                "escape" => self.close_palette(window, cx),
                "tab" => {}
                _ => return false,
            }
            return true;
        }
        if self.confirm.is_some() {
            match key {
                "escape" => self.confirm_no(cx),
                "enter" => self.confirm_yes(cx),
                _ => return false,
            }
            return true;
        }
        if key == "escape" && self.sale.listings.is_some() {
            self.close_listings(cx);
            return true;
        }
        // "?" is a letter while something is being written
        if (ctrl && key == "/") || (window.focused(cx).is_none() && stroke.key_char.as_deref() == Some("?")) {
            self.extras.help = !self.extras.help;
            cx.notify();
            return true;
        }
        if ctrl
            && let Ok(n) = key.parse::<u32>()
            && let Some(page) = shortcut(n, &self.menu_pages(), self.has(Page::Chat))
        {
            self.open(page, cx);
            return true;
        }
        false
    }

    pub fn palette_box(&self, room: Room, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let palette = self.extras.palette.as_ref()?;
        let t = self.theme;
        let commands = self.shown_commands(&self.query(cx));
        let mut list = div().flex().flex_col().p(px(6.0));
        if commands.is_empty() {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(18.0))
                    .text_center()
                    .text_size(px(12.0))
                    .text_color(t.muted)
                    .child(self.dictionary.t("Sonuç yok.")),
            );
        }
        let mut group = "";
        for (n, command) in commands.into_iter().enumerate() {
            if command.group != group {
                group = command.group;
                list = list.child(kit::label(t, self.dictionary.t(group), 0.14).flex_shrink_0().px(px(12.0)).pt(px(10.0)).pb(px(4.0)));
            }
            let on = n == palette.at;
            list = list.child(
                div()
                    .id(("command", n))
                    .min_h(px(36.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .text_color(if on { t.title } else { t.text })
                    .when(on, |d| d.bg(t.selected))
                    .child(div().flex_1().min_w_0().truncate().child(command.label))
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .text_color(if on { t.title } else { t.muted })
                            .child(command.hint),
                    )
                    .on_mouse_move(cx.listener(move |s, _, _, cx| {
                        if let Some(p) = s.extras.palette.as_mut().filter(|p| p.at != n) {
                            p.at = n;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |s, _, window, cx| s.run_command(n, window, cx))),
            );
        }
        let focused = palette.input.focus_handle(cx).is_focused(window);
        let handle = self.selects.handle("palette");
        let sheet = div()
            .occlude()
            .w(px(560.0_f32.min(room.w - 48.0)))
            .flex()
            .flex_col()
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(t.line_strong)
            .shadow_2xl()
            .child(
                div()
                    .relative()
                    .h(px(46.0))
                    .flex()
                    .items_center()
                    .rounded_t(px(11.0))
                    .bg(t.bar)
                    .border_b_1()
                    .border_color(t.line)
                    .child(Input::new(&palette.input).appearance(false).text_size(px(14.0)).h(px(45.0)).px(px(18.0)))
                    .when(focused, |d| d.child(div().absolute().bottom_0().left_0().right_0().h(px(2.0)).bg(t.focus))),
            )
            .child(kit::scroll("palette-list", &handle, list).max_h(px(380.0_f32.min(room.h * 0.52))))
            .on_mouse_down_out(cx.listener(|s, _, window, cx| s.close_palette(window, cx)));
        Some(kit::modal_back(sheet).items_start().pt(px(room.h * 0.13)))
    }

    fn setup_shown(&self) -> bool {
        self.sign_in.is_none() && self.cards.settings["setupDone"] == false
    }

    /// The first start asks which pages are wanted (showSetup of src/main/js/common.js).
    pub fn setup_box(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.setup_shown() {
            return None;
        }
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let line = || {
            div()
                .px(px(18.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .gap(px(9.0))
                .border_t_1()
                .border_color(t.hover)
                .text_size(px(12.0))
                .text_color(t.muted)
        };
        let mut sheet = kit::modal(t, 440.0, t.accent, tr("Kurulum")).child(
            div()
                .p(px(18.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_size(px(15.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(tr("SteamEdge'e hoş geldin")))
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(gpui::relative(1.6))
                        .text_color(t.text)
                        .child(tr("Kullanacağın sayfaları seç. İstediğin zaman Ayarlar > Modüller'den değiştirebilirsin.")),
                ),
        );
        for page in [Page::Card, Page::Inventory, Page::Hours, Page::Realistic, Page::Achievements, Page::Keys, Page::Chat] {
            let Some(key) = page.module() else { continue };
            let on = !self.extras.setup_off.contains(&key);
            sheet = sheet.child(line().id(key).cursor_pointer().child(kit::tick(t, on)).child(tr(page.name())).on_click(cx.listener(
                move |s, _, _, cx| {
                    if on {
                        s.extras.setup_off.push(key);
                    } else {
                        s.extras.setup_off.retain(|k| *k != key);
                    }
                    cx.notify();
                },
            )));
        }
        let scale = self.extras.setup_scale.unwrap_or(100).to_string();
        let scales = [80, 90, 100, 110, 125, 150].map(|v| (v.to_string(), format!("{v}%"))).to_vec();
        let picker =
            self.select("setup-scale", Look::inner(t), &scale, scales, cx, |s, value, _, _| s.extras.setup_scale = value.parse().ok());
        sheet = sheet
            .child(line().child(div().flex_1().child(tr("Arayüz ölçeği"))).child(picker.w(px(if scale.len() > 2 { 64.0 } else { 58.0 }))))
            .child(kit::modal_foot(t).child(kit::primary(t, "setup-start", tr("Başla"), true).px(px(18.0)).on_click(cx.listener(
                |s, _, _, cx| {
                    let mut chosen = json!({ "setupDone": true, "uiScale": s.extras.setup_scale.unwrap_or(100) });
                    for page in [Page::Card, Page::Inventory, Page::Hours, Page::Realistic, Page::Achievements, Page::Keys, Page::Chat] {
                        if let Some(key) = page.module() {
                            chosen[key] = json!(!s.extras.setup_off.contains(&key));
                        }
                    }
                    for (key, value) in chosen.as_object().into_iter().flatten() {
                        s.cards.settings[key] = value.clone();
                    }
                    s.tell("settings:set", chosen, cx);
                    cx.notify();
                },
            ))));
        Some(kit::modal_back(sheet))
    }

    pub fn help_box(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.extras.help {
            return None;
        }
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let menu = self.menu_pages();
        let chat = self.has(Page::Chat);
        let mut rows = vec![("Ctrl+K".to_owned(), tr("Komut paleti")), ("Ctrl+/  ·  ?".to_owned(), tr("Kısayollar"))];
        rows.extend((1..=9).filter_map(|n| shortcut(n, &menu, chat).map(|p| (format!("Ctrl+{n}"), tr(p.name())))));
        rows.push(("Ctrl + / - / 0".to_owned(), tr("Arayüz ölçeği")));
        rows.push(("Esc".to_owned(), tr("Pencereyi kapat")));
        let mut list = div().px(px(18.0)).pt(px(8.0)).pb(px(16.0)).flex().flex_col();
        for (keys, what) in rows {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .py(px(7.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .text_size(px(12.0))
                    .text_color(t.text)
                    .child(
                        div()
                            .min_w(px(104.0))
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(8.0))
                            .bg(t.selected)
                            .border_1()
                            .border_color(t.line_strong)
                            .font_family(MONO)
                            .text_center()
                            .text_color(t.title)
                            .child(keys),
                    )
                    .child(what),
            );
        }
        let sheet = kit::modal(t, 400.0, t.accent, tr("Kısayollar")).child(list).on_mouse_down_out(cx.listener(|s, _, _, cx| {
            s.extras.help = false;
            cx.notify();
        }));
        Some(kit::modal_back(sheet))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_ranks_above_a_keyword() {
        assert!(score("ayar", "Ayarlar", "") > score("ayar", "Tema", "Ayarlar"));
        assert!(score("islem", "İşlemler", "") > 0);
        assert_eq!(score("yok", "Ayarlar", "Genel"), 0);
    }

    #[test]
    fn the_numbers_follow_the_menu() {
        let menu = [Page::Overview, Page::Hours];
        assert!(shortcut(2, &menu, false) == Some(Page::Hours));
        assert!(shortcut(3, &menu, false).is_none() && shortcut(8, &menu, false).is_none());
        assert!(shortcut(9, &menu, true) == Some(Page::Settings));
    }
}
