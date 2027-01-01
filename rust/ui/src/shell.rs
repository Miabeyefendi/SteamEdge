//! The frame around the pages: title bar, top bar, side menu.

use serde_json::{Value, json};

use gpui::{Context, Window, div, prelude::*, px};

use crate::{
    App, AppHandle, Manager,
    achievements_page::{AchievementInputs, Achievements},
    backend,
    card::{Cards, Duration},
    chat_page::{Chat, ChatInputs},
    confirm::Confirm,
    desktop,
    extras::Extras,
    fit,
    hours_page::{Hours, HoursInputs},
    i18n::Dictionary,
    inventory_page::{Inventory, InventoryInputs},
    keys_page::{Keys, KeysInputs},
    kit::{self, Room, Selects},
    now_ms,
    overview::Overview,
    realistic_page::{Realistic, RealisticInputs},
    sale::Sale,
    settings_page::{Settings, SettingsInputs},
    signin::SignIn,
    theme,
    theme::Theme,
    toast::Toasts,
};

/// Below this width the side menu closes by itself, as in src/main/js/rail.js.
const RAIL_AUTO_W: f32 = 1000.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Overview,
    Card,
    Inventory,
    Hours,
    Realistic,
    Achievements,
    Keys,
    Chat,
    Settings,
}

/// The pages of the side menu, in its order.
pub const MENU: [Page; 7] = [Page::Overview, Page::Card, Page::Inventory, Page::Hours, Page::Realistic, Page::Achievements, Page::Keys];

impl Page {
    pub fn from_id(id: &str) -> Self {
        MENU.into_iter().chain([Page::Chat, Page::Settings]).find(|p| p.id() == id).unwrap_or(Page::Overview)
    }

    /// The side menu in the saved order; what the text does not mention follows in the default order.
    pub fn ordered(saved: &str) -> Vec<Page> {
        let mut out: Vec<Page> = Vec::new();
        for page in saved.split(',').filter_map(|id| MENU.into_iter().find(|p| p.id() == id)).chain(MENU) {
            if !out.contains(&page) {
                out.push(page);
            }
        }
        out
    }

    /// The setting that switches the page off; the overview and the settings stay.
    pub fn module(self) -> Option<&'static str> {
        match self {
            Page::Card => Some("moduleCard"),
            Page::Inventory => Some("moduleInventory"),
            Page::Hours => Some("moduleHours"),
            Page::Realistic => Some("moduleRealistic"),
            Page::Achievements => Some("moduleAchievements"),
            Page::Keys => Some("moduleKeys"),
            Page::Chat => Some("moduleChat"),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Page::Overview => "overview",
            Page::Card => "card",
            Page::Inventory => "inventory",
            Page::Hours => "hours",
            Page::Realistic => "realistic",
            Page::Achievements => "achievements",
            Page::Keys => "keys",
            Page::Chat => "chat",
            Page::Settings => "settings",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Page::Overview => "Genel Bakış",
            Page::Card => "Kart Düşür",
            Page::Inventory => "Envanter & Pazar",
            Page::Hours => "Saat Yükseltici",
            Page::Realistic => "Gerçekçi Mod",
            Page::Achievements => "Başarımlar",
            Page::Keys => "Anahtarlar",
            Page::Chat => "Sohbet",
            Page::Settings => "Ayarlar",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Overview => "overview.svg",
            Page::Card => "card.svg",
            Page::Inventory => "inventory.svg",
            Page::Hours => "hours.svg",
            Page::Realistic => "realistic.svg",
            Page::Achievements => "achievements.svg",
            Page::Keys => "keys.svg",
            Page::Chat => "chat.svg",
            Page::Settings => "settings.svg",
        }
    }
}

pub struct Shell {
    pub theme: Theme,
    pub dictionary: Dictionary,
    pub app: AppHandle,
    pub overview: Overview,
    pub cards: Cards,
    pub duration: Duration,
    pub hours: Hours,
    pub hours_inputs: HoursInputs,
    /// A sync target that still has to be written into its box
    pub hours_inputs_target: Option<u64>,
    pub realistic: Realistic,
    pub realistic_inputs: RealisticInputs,
    pub confirm: Option<Confirm>,
    /// "Do not ask again" is ticked in the open question
    pub never_ask: bool,
    pub achievements: Achievements,
    pub achievement_inputs: AchievementInputs,
    pub inventory: Inventory,
    pub inventory_inputs: InventoryInputs,
    pub sale: Sale,
    pub keys: Keys,
    pub keys_inputs: KeysInputs,
    pub chat: Chat,
    pub chat_inputs: ChatInputs,
    pub settings: Settings,
    pub settings_inputs: SettingsInputs,
    /// The saved language or theme may have changed
    pub look_changed: bool,
    /// The language of the dictionary on screen
    pub language: String,
    pub extras: Extras,
    pub selects: Selects,
    /// The Steam profile of the account on screen, the last known one until Steam answers
    pub profile: Value,
    /// The menu a press outside it has just closed: the click that follows must not open it again
    pub menu_closed: Option<(&'static str, std::time::Instant)>,
    /// The place of the toggle next to the side menu
    pub rail_slot: usize,
    _keys: gpui::Subscription,
    /// What the last update check answered
    pub update: Value,
    /// When the program opened
    pub started: u64,
    /// Set while the sign-in screen is up
    pub toasts: Toasts,
    /// The account being switched to and the message about it
    switching: Option<(String, u64)>,
    pub sign_in: Option<SignIn>,
    /// The saved accounts, as "accounts:list" answers
    accounts: Vec<Value>,
    pub menu_open: bool,
    pub page: Page,
    /// What the toggle was last set to. None follows the width of the window.
    pub collapsed: Option<bool>,
    was_narrow: bool,
}

impl Shell {
    pub fn new(
        theme: Theme,
        dictionary: Dictionary,
        page: Page,
        app: AppHandle,
        mut events: tokio::sync::mpsc::UnboundedReceiver<Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn_in(window, async move |shell, cx| {
            while let Some(message) = events.recv().await {
                if shell.update_in(cx, |shell, window, cx| shell.heard(&message, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let closing = app.clone();
        window.on_window_should_close(cx, move |window, _| {
            desktop::save_place(&closing, window);
            if closing.state::<App>().settings.lock().unwrap().on("closeToTray") {
                desktop::hide();
                return false;
            }
            backend::stop(&closing);
            true
        });
        // A shape outside 9:21 and 21:9 is brought back once the drag has made it
        cx.observe_window_bounds(window, |_, window, _| {
            if window.is_maximized() || window.is_fullscreen() {
                return;
            }
            let now = window.viewport_size();
            let (w, h) = (f64::from(f32::from(now.width)), f64::from(f32::from(now.height)));
            let shaped = fit::shape(w, h, false);
            if shaped != (fit::Size { w, h }) {
                window.resize(gpui::size(px(shaped.w as f32), px(shaped.h as f32)));
            }
        })
        .detach();
        let signed_in = crate::accounts::active(&app.state::<App>().storage).is_some();
        let item_hint = dictionary.t("Eşya adı veya oyun ara...");
        let game_hint = dictionary.t("Oyun ara / seç...");
        let achievement_hint = dictionary.t("Başarım ara...");
        let realistic_hint = dictionary.t("Oyun ara...");
        let search_hint = dictionary.t("Oyun ara...");
        let people_hint = dictionary.t("Kişi ara...");
        let message_hint = dictionary.t("Mesaj yaz...");
        let settings_hint = dictionary.t("Ayarlarda ara...");
        let language = app.state::<App>().settings.lock().unwrap().text("language").to_owned();
        let own = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if own.update(cx, |shell, cx| shell.key(&event.keystroke, window, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        let mut shell = Self {
            extras: Extras::default(),
            selects: Selects::default(),
            profile: Value::Null,
            menu_closed: None,
            rail_slot: 0,
            _keys: keys,
            theme,
            dictionary,
            app,
            toasts: Toasts::default(),
            switching: None,
            sign_in: None,
            overview: Overview::default(),
            cards: Cards::default(),
            duration: Duration::new(window, cx),
            hours: Hours::default(),
            hours_inputs: HoursInputs::new(search_hint, window, cx),
            hours_inputs_target: None,
            realistic: Realistic::default(),
            realistic_inputs: RealisticInputs::new(realistic_hint, window, cx),
            confirm: None,
            never_ask: false,
            achievements: Achievements::default(),
            achievement_inputs: AchievementInputs::new(game_hint, achievement_hint, window, cx),
            inventory: Inventory::default(),
            inventory_inputs: InventoryInputs::new(item_hint, window, cx),
            sale: Sale::default(),
            keys: Keys::default(),
            keys_inputs: KeysInputs::new(window, cx),
            chat: Chat::default(),
            chat_inputs: ChatInputs::new(people_hint, message_hint, window, cx),
            settings: Settings::default(),
            settings_inputs: SettingsInputs::new(settings_hint, window, cx),
            look_changed: false,
            language,
            update: Value::Null,
            started: now_ms(),
            accounts: Vec::new(),
            menu_open: false,
            page,
            collapsed: None,
            was_narrow: false,
        };
        Self::tick_every_second(cx);
        if signed_in {
            shell.read_accounts(cx);
            shell.read_connection(cx);
        } else {
            shell.open_sign_in(window, cx);
        }
        shell
    }

    /// Sends a message whose answer is not needed; a refusal is shown on the sign-in screen.
    pub fn tell(&mut self, channel: &str, arg: Value, cx: &mut Context<Self>) {
        let asked = backend::call(&self.app, channel, arg);
        cx.spawn(async move |shell, cx| {
            let failure = match asked.await {
                Ok(Ok(reply)) => reply["error"].as_str().map(str::to_owned),
                Ok(Err(why)) => Some(why),
                Err(why) => Some(why.to_string()),
            };
            let _ = shell.update(cx, |shell, cx| {
                if let (Some(message), Some(sign_in)) = (failure, &mut shell.sign_in) {
                    let slot = sign_in.first_slot();
                    sign_in.heard("auth:error", &json!({ "slotId": slot, "message": message }));
                }
                shell.read_accounts(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Another account on screen; the page follows when that account is connected.
    pub fn switch_account(&mut self, id: String, cx: &mut Context<Self>) {
        if self.switching.as_ref().is_some_and(|s| s.0 == id) {
            return;
        }
        let name =
            self.accounts.iter().find(|a| a["steamID"] == id.as_str()).and_then(|a| a["accountName"].as_str()).unwrap_or(&id).to_owned();
        let waiting = crate::overview::fill(self.dictionary.t("# hesabına geçiliyor…"), std::slice::from_ref(&name));
        // a newer choice takes over the message of the one before
        let said = self.switching.take().map_or_else(|| self.busy(&waiting, cx), |s| s.1);
        self.switching = Some((id.clone(), said));
        self.ask("accounts:switch", json!(id), cx, move |shell, reply, cx| {
            if reply["superseded"] == true {
                return;
            }
            shell.switching = None;
            let ok = reply["ok"] == true;
            let title = shell.dictionary.t("Hesap değiştirilemedi.");
            let end = if ok { crate::overview::fill(shell.dictionary.t("# hesabı açıldı."), &[name]) } else { title.clone() };
            shell.settled(said, &end, ok, cx);
            if reply["needsLogin"] == true {
                shell.relogin(json!(id), cx);
            } else if !ok {
                let body = reply["error"].as_str().map_or_else(String::new, |why| shell.dictionary.t(why));
                shell.confirm = Some(Confirm { tag: "Hata", danger: true, title, body, ask: None });
            }
            shell.read_accounts(cx);
        });
    }

    /// Signing in again to an account whose saved sign-in Steam does not take any more; null is the one on screen.
    pub fn relogin(&mut self, id: Value, cx: &mut Context<Self>) {
        self.ask("accounts:relogin", id, cx, |shell, reply, cx| {
            if reply["ok"] != true {
                let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Giriş penceresi açılamadı."));
                shell.toast(&why, false, cx);
            }
        });
    }

    pub fn read_accounts(&mut self, cx: &mut Context<Self>) {
        let asked = backend::call(&self.app, "accounts:list", Value::Null);
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Value::Array(accounts))) = asked.await {
                let _ = shell.update(cx, |shell, cx| {
                    let before = shell.account_id();
                    shell.accounts = accounts;
                    // another account on screen: the pages start again with its data
                    if shell.account_id() != before {
                        shell.cards = Cards::default();
                        shell.hours = Hours::default();
                        shell.realistic = Realistic::default();
                        shell.confirm = None;
                        // a run of the account that left stops: its list is no longer on screen
                        shell.stop_bulk(cx);
                        shell.achievements = Achievements::default();
                        shell.inventory = Inventory::default();
                        shell.sale = Sale::default();
                        shell.keys = Keys::default();
                        shell.chat = Chat::default();
                        shell.settings.leave();
                        shell.settings.forget_account();
                        shell.load_overview(cx);
                        shell.read_connection(cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn open_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sign_in = SignIn::new(self.sign_in_hints(), window, cx);
        self.show_sign_in(sign_in, cx);
    }

    fn show_sign_in(&mut self, sign_in: SignIn, cx: &mut Context<Self>) {
        self.menu_open = false;
        let slot = sign_in.first_slot();
        self.sign_in = Some(sign_in);
        self.show_qr(slot, cx);
    }

    /// "Add account" can be left; signing in for the first time cannot.
    pub fn can_leave_sign_in(&self) -> bool {
        !self.accounts.is_empty()
    }

    pub fn leave_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.sign_in.take().is_some_and(|s| s.is_again()) {
            self.tell("auth:cancel", json!({ "slotId": "relogin" }), cx);
        } else {
            // stops every box and ends "add account"
            self.tell("go:dashboard", Value::Null, cx);
        }
        cx.notify();
    }

    /// What the engine says on its own.
    fn heard(&mut self, message: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let channel = message["channel"].as_str().unwrap_or_default();
        let data = &message["data"];
        match channel {
            "ui:screen" => match data["name"].as_str().unwrap_or_default() {
                "login" | "addAccount" => {
                    if data["name"] == "login" {
                        self.accounts.clear();
                    }
                    self.open_sign_in(window, cx);
                }
                "relogin" => {
                    let name = data["detail"]["name"].as_str().unwrap_or_default();
                    let sign_in = SignIn::again(name, self.sign_in_hints(), window, cx);
                    self.show_sign_in(sign_in, cx);
                }
                "closeRelogin" => {
                    self.sign_in = None;
                    self.read_accounts(cx);
                }
                "panel" => {
                    self.sign_in = None;
                    self.read_accounts(cx);
                }
                "show" => desktop::show(),
                "quit" => {
                    desktop::save_place(&self.app, window);
                    backend::stop(&self.app);
                    cx.quit();
                }
                _ => {}
            },
            c if c.starts_with("auth:") => {
                if self.sign_in.as_mut().is_some_and(|sign_in| sign_in.heard(c, data)) {
                    self.tell("go:dashboard", Value::Null, cx);
                }
            }
            "accounts:relogged" => {
                let said = if data["ok"] == true {
                    "Oturum yenilendi, hesap bağlandı."
                } else {
                    data["error"].as_str().unwrap_or("Bağlanılamadı.")
                };
                let said = self.dictionary.t(said);
                self.toast(&said, data["ok"] == true, cx);
                self.read_accounts(cx);
                self.read_connection(cx);
                if data["ok"] == true && data["activeIds"] == true {
                    self.load_overview(cx);
                }
            }
            c if c.starts_with("accounts:") => self.read_accounts(cx),
            "price:one" | "price:progress" | "history:one" | "history:progress" => self.heard_market(channel, data, cx),
            "keys:changed" => self.keys_changed(data),
            "chat:message" => self.chat_heard(data, cx),
            "stats:changed" => self.stats_heard(data),
            "ui:dialog" => self.file_dialog(data, cx),
            "engine:status" => self.connection_heard(data, cx),
            "engine:playing" => self.playing_heard(data, cx),
            "update:status" => self.update_heard(data, cx),
            "update:progress" => self.update_progress(data, cx),
            "realistic:opened" => self.realistic_opened(data, cx),
            "realistic:queue" => self.realistic_queue(data, cx),
            "realistic:tick" => {
                self.realistic_tick(data, cx);
                self.overview_heard(channel, data, cx);
            }
            c => self.overview_heard(c, data, cx),
        }
        cx.notify();
    }

    pub fn feature(&self, key: &str) -> bool {
        self.cards.settings[key] != false
    }

    pub fn has(&self, page: Page) -> bool {
        page.module().is_none_or(|key| self.feature(key))
    }

    pub fn saved_accounts(&self) -> &[Value] {
        &self.accounts
    }

    pub fn account_id(&self) -> String {
        self.accounts.iter().find(|a| a["active"] == true).and_then(|a| a["steamID"].as_str()).unwrap_or_default().to_owned()
    }

    /// The name of the account on screen; "-" until one is known.
    pub fn account_name(&self) -> String {
        self.accounts.iter().find(|a| a["active"] == true).and_then(|a| a["accountName"].as_str()).unwrap_or("-").to_owned()
    }

    pub fn open(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == Page::Settings && page != Page::Settings {
            if !self.settings.draft.is_empty() {
                self.ask_leave(page, cx);
                return;
            }
            // read again at the next visit
            self.settings.leave();
        }
        (self.extras.notifications_open, self.extras.visibility_open) = (false, false);
        self.selects.open = None;
        self.page = page;
        cx.notify();
    }

    // backup and restore ask for their file here, where the window is
    fn file_dialog(&mut self, data: &Value, cx: &mut Context<Self>) {
        let id = data["id"].as_u64().unwrap_or(0);
        match data["name"].as_str() {
            Some(name) => {
                let folder = crate::dialog::documents().unwrap_or_default();
                let asked = cx.prompt_for_new_path(&folder, Some(name));
                cx.spawn(async move |_, _| crate::dialog::answer(id, asked.await.ok().and_then(Result::ok).flatten())).detach();
            }
            None => {
                let asked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
                cx.spawn(async move |_, _| {
                    let picked = asked.await.ok().and_then(Result::ok).flatten().and_then(|files| files.into_iter().next());
                    crate::dialog::answer(id, picked);
                })
                .detach();
            }
        }
    }

    /// Theme and language follow the settings as soon as they are saved.
    fn apply_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let white = match self.cards.settings["theme"].as_str() {
            Some("white") => true,
            Some("auto") => matches!(window.appearance(), gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight),
            _ => false,
        };
        let next = theme::get(if white { "white" } else { "dark" });
        if next != self.theme {
            self.theme = next;
            gpui_component::Theme::change(
                if white { gpui_component::ThemeMode::Light } else { gpui_component::ThemeMode::Dark },
                Some(window),
                cx,
            );
            next.apply(cx);
        }
        let language = self.cards.settings["language"].as_str().unwrap_or_default().to_owned();
        if language.is_empty() || language == self.language {
            return;
        }
        self.dictionary = Dictionary::load(&language);
        self.language = language;
        // the hints inside the boxes are written when a box is made
        let tr = |s: &str| self.dictionary.t(s);
        let (item, game, achievement, find) =
            (tr("Eşya adı veya oyun ara..."), tr("Oyun ara / seç..."), tr("Başarım ara..."), tr("Oyun ara..."));
        let (people, message, setting) = (tr("Kişi ara..."), tr("Mesaj yaz..."), tr("Ayarlarda ara..."));
        self.hours_inputs = HoursInputs::new(find.clone(), window, cx);
        self.realistic_inputs = RealisticInputs::new(find, window, cx);
        self.achievement_inputs = AchievementInputs::new(game, achievement, window, cx);
        self.inventory_inputs = InventoryInputs::new(item, window, cx);
        self.keys_inputs = KeysInputs::new(window, cx);
        self.chat_inputs = ChatInputs::new(people, message, window, cx);
        self.settings_inputs = SettingsInputs::new(setting, window, cx);
        self.settings.refill_again();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let seen = window.viewport_size();
        let real = fit::Size { w: f64::from(f32::from(seen.width)), h: f64::from(f32::from(seen.height)) };
        let design = if self.sign_in.is_some() { fit::LOGIN } else { fit::PANEL };
        kit::set_zoom(fit::zoom(real, design, self.cards.settings["uiScale"].as_i64().unwrap_or(100)) as f32);
        // from here on lengths are those of the page, before the zoom
        let (width, height) = (real.w as f32 / kit::zoom(), real.h as f32 / kit::zoom());
        // crossing the limit puts the menu back to following the width
        let narrow = width < RAIL_AUTO_W;
        if narrow != self.was_narrow {
            self.was_narrow = narrow;
            self.collapsed = None;
        }
        if std::mem::take(&mut self.look_changed) {
            self.apply_look(window, cx);
        }
        self.duration.write_pending(window, cx);
        self.hours_inputs.write_pending(window, cx);
        if let Some(target) = self.hours_inputs_target.take() {
            self.hours_inputs.write_target(target, window, cx);
        }
        if self.page == Page::Realistic {
            self.write_realistic(window, cx);
        }
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.text)
            .font_family("Geist")
            .font_features(kit::kerning())
            .text_size(kit::px(13.0))
            .line_height(gpui::relative(1.3))
            .child(self.title_bar());
        if self.sign_in.is_some() {
            return root.child(self.sign_in_screen(width, window, cx));
        }
        let collapsed = self.collapsed.unwrap_or(narrow);
        let compact = match self.cards.settings["density"].as_str() {
            Some("compact") => true,
            Some("comfortable") => false,
            _ => height < 720.0,
        };
        let side = if collapsed {
            70.0
        } else if width > 1080.0 {
            209.0
        } else {
            185.0
        };
        let room = Room { w: width, h: height, page: width - side, compact };
        let header = self.header(width, compact, cx);
        let menu = self.side_menu(collapsed, width, height, compact, cx);
        // the settings column of the card page and the side menu take their share of the width
        if self.page == Page::Overview {
            self.worth_fees(cx);
        }
        let page = match self.page {
            Page::Overview => self.overview_page(room, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Card => self.card_page(room, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Hours => self.hours_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Realistic => self.realistic_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Achievements => self.achievements_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Inventory => self.inventory_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Keys => self.keys_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Chat => self.chat_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
            Page::Settings => self.settings_page(room, window, cx).flex_1().min_w_0().h_full().into_any_element(),
        };
        // a scroll bar is known only after the layout: when one appears or goes, the window is drawn once more
        let (bars, own) = (self.selects.bars(), cx.weak_entity());
        window.on_next_frame(move |_, cx| {
            let _ = own.update(cx, |s, cx| {
                if s.selects.bars() != bars {
                    cx.notify();
                }
            });
        });
        root.child(header)
            .children(self.connection_strips(cx))
            // the menu is drawn after the page so that its toggle stays on top
            .child(div().flex_1().min_h_0().flex().flex_row_reverse().child(page).child(menu))
            .relative()
            .when(self.menu_open, |d| d.child(self.account_menu(cx)))
            .when(self.extras.notifications_open, |d| d.child(self.notification_list(cx)))
            .when_some(self.palette_box(room, window, cx), |d, palette| d.child(palette))
            .when_some(self.help_box(cx), |d, help| d.child(help))
            .when_some(self.sale_panel(cx), |d, panel| d.child(panel))
            .when_some(self.listings_box(room, cx), |d, listings| d.child(listings))
            .when_some(self.confirm_box(cx), |d, question| d.child(question))
            .children(self.setup_box(cx))
            .children(self.toasts_box())
    }
}
