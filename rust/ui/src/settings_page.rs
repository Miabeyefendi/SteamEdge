//! The Settings page of src/main/pages/settings.html, js/settings.js and the account card of js/profile.js.
//! What the page changes is a draft until "Kaydet".

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use chrono::{Local, TimeZone};
use gpui::{App, ClipboardItem, Context, Div, Entity, Focusable, FontWeight, Rgba, Subscription, Window, div, prelude::*, svg};
use gpui_component::input::{Input, InputEvent, InputState};
use serde_json::{Map, Value, json};

use crate::confirm::{Ask, Confirm};
use crate::inventory_page::{number, text};
use crate::kit::{self, Look, MONO, Room, px};
use crate::money;
use crate::overview::fill;
use crate::shell::{Page, Shell};
use crate::theme::Theme;

#[path = "settings_rows.rs"]
mod rows;

pub enum Kind {
    /// The rows after it stand in a card of this name; its tip is the text over them
    Card(fn(Theme) -> Rgba),
    /// A heading between rows
    Head,
    Toggle,
    Select(&'static [(&'static str, &'static str)]),
    /// Smallest, largest and the unit behind the box
    Number(f64, f64, &'static str),
    Text,
    Secret,
    /// The first time is the row's key, the second is named here
    Time(&'static str),
    /// Not a setting of its own
    Extra(Extra),
}

pub enum Extra {
    Shape,
    Currency,
    History,
    Memory,
    Pictures,
}

pub struct Row {
    pub section: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub kind: Kind,
}

pub const SECTIONS: [(&str, &str); 12] = [
    ("general", "Genel"),
    ("farming", "Kart Düşürme"),
    ("market", "Pazar"),
    ("inv", "Envanter"),
    ("boost", "Saat Yükseltici"),
    ("achs", "Başarımlar"),
    ("notif", "Bildirimler"),
    ("privacy", "Gizlilik & Güvenlik"),
    ("stats", "İstatistikler"),
    ("advanced", "Gelişmiş & Veri"),
    ("modules", "Modüller"),
    ("about", "Hakkında"),
];
/// Each account keeps its own values in these
const OWN: [&str; 3] = ["farming", "boost", "achs"];
const CREDITS: [(&str, &str, &str); 5] = [
    (
        "Idle Master",
        "jshackles",
        "Programın asıl esin kaynağı. Kart düşürmenin Steam istemcisi açmadan, oyunu \"oynanıyor\" göstererek yapılabileceği fikri buradan geldi. Kuyruk mantığını ve oyunların hangi sırayla ele alınmasının mantıklı olduğunu bu projenin yaklaşımını inceleyerek kavradık.",
    ),
    (
        "Idle Master Extended",
        "JonasNilson",
        "Idle Master'ın sürdürülen çatalı. Özgün proje bırakıldıktan sonra Steam'de nelerin değiştiğini ve hangi davranışların hâlâ geçerli olduğunu buradan izledik; kullanıcıya hangi ayarların sunulmasının işe yaradığını da bu proje gösterdi.",
    ),
    (
        "HourBoostr",
        "ezzpify",
        "Saat yükseltme tarafındaki esin kaynağımız. Birden çok oyunun aynı anda açık tutulabildiğini ve bunun süre işlemesi açısından ne anlama geldiğini bu projenin yaklaşımından öğrendik. Saat Yükseltici sekmesi bu fikirden doğdu.",
    ),
    (
        "Steam Achievement Manager",
        "gibbed",
        "Başarımların oyun açılmadan okunup değiştirilebildiğini gösteren proje. Başarım şemasının ve açılma durumunun Steam'de nasıl tutulduğunu kavramamızı sağladı; Başarımlar sekmesi bu fikir üzerine kendi kodumuzla yazıldı.",
    ),
    (
        "ArchiSteamFarm",
        "JustArchi",
        "Arka planda, arayüzsüz ve uzun süre çalışan bir Steam oturumunun nasıl sağlıklı tutulacağı konusunda esin kaynağı. Birden çok hesabı aynı anda yürütme fikrini de buradan aldık.",
    ),
];
const STEAM64_BASE: u64 = 76_561_197_960_265_728;

#[derive(Default)]
pub struct Settings {
    section: &'static str,
    pub draft: Map<String, Value>,
    /// The boxes have to be written again from the values
    refill: bool,
    defaults: Value,
    profile: Value,
    stats: Value,
    connection: Value,
    history: Value,
    asked: bool,
    asked_details: bool,
    /// Where the user was going when the page had unsaved changes
    pub leaving: Option<Page>,
    saving: bool,
    saved_at: Option<u64>,
    /// The sections whose changes were saved a moment ago
    saved: Vec<&'static str>,
    memory: Value,
    /// The file of the last backup or restore
    backup: String,
    /// The row a search led to, lit for a moment
    lit: Option<usize>,
    /// Which result of the search Enter opens
    hit: usize,
    /// Where the cards start on the page and how far they go
    grid: Rc<Cell<(f32, f32)>>,
}

pub struct SettingsInputs {
    search: Entity<InputState>,
    fields: HashMap<&'static str, Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
}

/// Every single setting with its place in the list, for the searches.
pub fn entries() -> impl Iterator<Item = (usize, &'static Row)> {
    rows::ROWS.iter().enumerate().filter(|(_, r)| match r.kind {
        Kind::Card(_) | Kind::Head => false,
        Kind::Extra(_) => !r.tip.is_empty(),
        _ => true,
    })
}

fn setting_keys() -> impl Iterator<Item = &'static str> {
    rows::ROWS.iter().filter(|r| !r.key.is_empty()).flat_map(|r| match r.kind {
        Kind::Time(to) => vec![r.key, to],
        _ => vec![r.key],
    })
}

fn section_of(key: &str) -> Option<&'static str> {
    if key == "navOrder" {
        return Some("modules");
    }
    rows::ROWS.iter().find(|r| r.key == key || matches!(r.kind, Kind::Time(to) if to == key)).map(|r| r.section)
}

impl Settings {
    /// New boxes start empty.
    pub fn refill_again(&mut self) {
        self.refill = true;
    }

    /// The settings are read again at the next visit; what Steam told about the account stays.
    pub fn leave(&mut self) {
        let old = std::mem::take(self);
        (self.section, self.profile, self.asked_details, self.saved_at) = (old.section, old.profile, old.asked_details, old.saved_at);
    }

    /// Another account is on screen.
    pub fn forget_account(&mut self) {
        (self.profile, self.asked, self.asked_details) = (Value::Null, false, false);
    }

    pub fn connection_heard(&mut self, data: &Value) {
        self.connection = data.clone();
        if data["condition"] == "connected" && self.profile["details"].is_null() {
            self.asked_details = false;
        }
    }
}

impl SettingsInputs {
    pub fn new(search_hint: String, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint));
        let mut subscriptions =
            vec![cx.subscribe_in(&search, window, |shell: &mut Shell, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    shell.settings.hit = 0;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let query = input.read(cx).value().trim().to_owned();
                    let hit = shell.found_settings(&query).get(shell.settings.hit).map(|f| f.0);
                    if let Some(at) = hit.filter(|_| !query.is_empty()) {
                        shell.show_setting(at, window, cx);
                    }
                }
                _ => cx.notify(),
            })];
        let mut fields = HashMap::new();
        for row in rows::ROWS {
            let hint = if row.key.ends_with("roxyUrl") { "socks5://127.0.0.1:1080" } else { "" };
            let keys: &[&'static str] = match row.kind {
                Kind::Number(..) | Kind::Text | Kind::Secret => &[row.key],
                Kind::Time(to) => &[row.key, to],
                _ => &[],
            };
            for &key in keys {
                let secret = matches!(row.kind, Kind::Secret);
                let input = cx.new(|cx| InputState::new(window, cx).masked(secret).placeholder(hint));
                subscriptions.push(cx.subscribe_in(&input, window, move |shell, input, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change | InputEvent::Blur) {
                        let typed = input.read(cx).value().to_string();
                        shell.typed_setting(key, typed, cx);
                    }
                }));
                fields.insert(key, input);
            }
        }
        Self { search, fields, _subscriptions: subscriptions }
    }
}

/// The value as the box shows it: whole numbers without a fraction.
fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map_or_else(String::new, |f| f.to_string()),
        _ => String::new(),
    }
}

/// "15" picked in a list stays a number when the saved value is one.
fn typed_as(sample: &Value, text: &str) -> Option<Value> {
    if sample.is_number() {
        let n: f64 = text.trim().replace(',', ".").parse().ok()?;
        Some(if n.fract() == 0.0 { json!(n as i64) } else { json!(n) })
    } else {
        Some(json!(text))
    }
}

impl Shell {
    fn value_of(&self, key: &str) -> &Value {
        self.settings.draft.get(key).unwrap_or(&self.cards.settings[key])
    }

    fn put(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        if self.cards.settings[key] == value {
            self.settings.draft.remove(key);
        } else {
            self.settings.draft.insert(key.to_owned(), value);
        }
        cx.notify();
    }

    fn typed_setting(&mut self, key: &'static str, typed: String, cx: &mut Context<Self>) {
        // the default reply is shown translated; typing nothing new keeps the saved one
        if key == "chatReplyText" && typed == self.dictionary.t(&shown(self.value_of(key))) {
            return;
        }
        let limits = rows::ROWS.iter().find(|r| r.key == key).and_then(|r| match r.kind {
            Kind::Number(min, max, _) => Some((min, max)),
            _ => None,
        });
        let value = match limits {
            Some((min, max)) => {
                let Ok(n) = typed.trim().replace(',', ".").parse::<f64>() else { return };
                let n = n.clamp(min, max);
                if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }
            }
            None => json!(typed),
        };
        if *self.value_of(key) != value {
            self.put(key, value, cx);
        }
    }

    fn refill_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values: Vec<(Entity<InputState>, String)> = self
            .settings_inputs
            .fields
            .iter()
            .map(|(key, input)| {
                let mut value = shown(self.value_of(key));
                if *key == "chatReplyText" && self.value_of(key) == &self.settings.defaults[*key] {
                    value = self.dictionary.t(&value);
                }
                (input.clone(), value)
            })
            .collect();
        for (input, value) in values {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }

    fn read_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.asked = true;
        self.ask("settings:get", Value::Null, cx, |shell, reply, _| {
            shell.cards.settings = reply;
            shell.settings.refill = true;
        });
        self.ask("settings:defaults", Value::Null, cx, |shell, reply, _| {
            shell.settings.defaults = reply;
            shell.settings.refill = true;
        });
        self.ask("stats:get", Value::Null, cx, |shell, reply, _| shell.settings.stats = reply);
        self.ask("engine:connectionStatus", Value::Null, cx, |shell, reply, _| shell.settings.connection = reply);
        self.ask("log:connectionSummary", Value::Null, cx, |shell, reply, _| shell.settings.history = reply);
        self.ask("settings:info", Value::Null, cx, |shell, reply, _| shell.settings.saved_at = reply["saveTime"].as_u64());
        self.read_memory(cx);
    }

    fn read_memory(&mut self, cx: &mut Context<Self>) {
        self.ask("app:memory", Value::Null, cx, |shell, reply, _| shell.settings.memory = reply);
    }

    // what Steam tells about the account
    fn read_profile(&mut self, cx: &mut Context<Self>) {
        self.settings.asked_details = true;
        self.settings.profile = self.cards.settings["profileInfo"].clone();
        for (channel, key) in [("engine:profile", "profile"), ("engine:accountDetails", "details"), ("engine:vanity", "vanity")] {
            self.ask(channel, Value::Null, cx, move |shell, reply, _| {
                if reply["ok"] != true {
                    return;
                }
                if !shell.settings.profile.is_object() {
                    shell.settings.profile = json!({});
                }
                if key == "profile" {
                    for (k, v) in reply["profile"].as_object().cloned().unwrap_or_default() {
                        shell.settings.profile[k] = v;
                    }
                } else if !reply[key].is_null() {
                    shell.settings.profile[key] = reply[key].clone();
                }
            });
        }
    }

    pub fn stats_heard(&mut self, data: &Value) {
        self.settings.stats = data.clone();
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings.saving || self.settings.draft.is_empty() {
            return;
        }
        self.settings.saving = true;
        let patch = self.settings.draft.clone();
        let keys: Vec<String> = patch.keys().cloned().collect();
        self.ask("settings:save", Value::Object(patch), cx, move |shell, reply, cx| {
            shell.settings.saving = false;
            if reply["ok"] != true {
                let body = shell.dictionary.t(reply["error"].as_str().unwrap_or("Bilinmeyen hata."));
                shell.confirm =
                    Some(Confirm { tag: "Hata", danger: true, title: shell.dictionary.t("Ayarlar kaydedilemedi"), body, ask: None });
                shell.settings.leaving = None;
                return;
            }
            shell.settings.draft.clear();
            shell.settings.saved_at = reply["saveTime"].as_u64().or_else(|| Some(crate::now_ms()));
            shell.settings.saved = keys.iter().filter_map(|k| section_of(k)).collect();
            cx.spawn(async move |shell, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                let _ = shell.update(cx, |s, cx| {
                    s.settings.saved.clear();
                    cx.notify();
                });
            })
            .detach();
            shell.take_settings(reply["settings"].clone(), cx);
            let mut said = vec![fill(shell.dictionary.t("# ayar kaydedildi."), &[keys.len().to_string()])];
            if keys.iter().any(|k| k == "proxyUrl") {
                said.push(shell.dictionary.t("Vekil, hesap yeniden bağlanınca etkili olur."));
            }
            shell.toast(&said.join(" "), true, cx);
            if let Some(page) = shell.settings.leaving.take() {
                shell.page = page;
            }
        });
        cx.notify();
    }

    /// Settings that just changed: the look and the pages follow.
    pub fn take_settings(&mut self, settings: Value, cx: &mut Context<Self>) {
        if settings["sidebarCollapsed"] != self.cards.settings["sidebarCollapsed"] {
            self.collapsed = (settings["sidebarCollapsed"] == true).then_some(true);
        }
        self.look_changed = true;
        self.card_settings(settings);
        self.settings.refill = true;
        cx.notify();
    }

    pub fn leave_unsaved(&mut self, cx: &mut Context<Self>) {
        self.settings.draft.clear();
        self.settings.refill = true;
        if let Some(page) = self.settings.leaving.take() {
            self.open(page, cx);
        }
    }

    pub fn ask_leave(&mut self, page: Page, cx: &mut Context<Self>) {
        self.settings.leaving = Some(page);
        let tr = |s: &str| self.dictionary.t(s);
        let names: Vec<String> = self
            .settings
            .draft
            .keys()
            .take(6)
            .map(|key| rows::ROWS.iter().find(|r| r.key == key).map_or_else(|| key.clone(), |r| tr(r.label)))
            .collect();
        self.confirm = Some(Confirm {
            tag: "Kaydedilmemiş Değişiklik",
            danger: false,
            title: fill(tr("# ayar kaydedilmedi"), &[self.settings.draft.len().to_string()]),
            body: format!("{} {}", tr("Değişen:"), names.join(", ")),
            ask: Some(Ask::Do("Kaydet ve Çık", "Kaydetmezsen bu değişiklikler uygulanmaz ve kaybolur.", |s, cx| s.save_settings(cx))),
        });
        cx.notify();
    }

    fn question(
        &mut self,
        title: &str,
        body: &str,
        yes: &'static str,
        warn: &'static str,
        run: fn(&mut Shell, &mut Context<Shell>),
        cx: &mut Context<Self>,
    ) {
        let tr = |s: &str| self.dictionary.t(s);
        let (tag, danger) = match yes {
            "Dosya Seç" => ("İçe Aktar", false),
            "Varsayılanları Yükle" => ("Sıfırla", true),
            "Sıfırla" => ("İstatistikler", true),
            "Devam" => ("Tehlikeli Bölge", true),
            "Evet, Hepsini Sil" => ("Son Onay", true),
            "Çıkış Yap" => ("Çıkış", true),
            _ => ("Fiyat Önbelleği", false),
        };
        self.confirm = Some(Confirm { tag, danger, title: tr(title), body: tr(body), ask: Some(Ask::Do(yes, warn, run)) });
        cx.notify();
    }

    fn load_default_settings(&mut self, cx: &mut Context<Self>) {
        if !self.settings.defaults.is_object() {
            let why = self.dictionary.t("Varsayılanlar okunamadı.");
            self.toast(&why, false, cx);
            return;
        }
        let keys: Vec<&str> = setting_keys().filter(|k| *k != "language").collect();
        for key in keys {
            let value = self.settings.defaults[key].clone();
            if !value.is_null() {
                self.put(key, value, cx);
            }
        }
        self.settings.refill = true;
        let changed = self.settings.draft.len();
        let said = if changed > 0 {
            fill(self.dictionary.t("# ayar varsayılana döndü. Uygulamak için Kaydet'e bas."), &[changed.to_string()])
        } else {
            self.dictionary.t("Ayarlar zaten varsayılan.")
        };
        self.toast(&said, true, cx);
    }

    fn backup(&mut self, channel: &'static str, cx: &mut Context<Self>) {
        self.ask(channel, Value::Null, cx, move |shell, reply, cx| {
            if reply["canceled"] == true {
                return;
            }
            if reply["ok"] != true {
                let body = shell.dictionary.t(reply["error"].as_str().unwrap_or("Bilinmeyen hata."));
                let title = shell.dictionary.t(if channel == "settings:export" { "Dışa aktarılamadı" } else { "İçe aktarılamadı" });
                shell.confirm = Some(Confirm { tag: "Hata", danger: true, title, body, ask: None });
                return;
            }
            let export = channel == "settings:export";
            let last = shell.dictionary.t(if export { "Son dışa aktarma:" } else { "Son içe aktarma:" });
            shell.settings.backup = format!("{last} {}", text(&reply["file"]));
            let said = if export {
                shell.dictionary.t("Yedek kaydedildi.")
            } else {
                shell.settings.draft.clear();
                shell.take_settings(reply["settings"].clone(), cx);
                fill(shell.dictionary.t("# ayar geri yüklendi."), &[number(&reply["applied"]).to_string()])
            };
            shell.toast(&said, true, cx);
        });
    }

    fn settings_act(&mut self, channel: &'static str, done: &'static str, cx: &mut Context<Self>) {
        self.ask(channel, Value::Null, cx, move |shell, reply, cx| {
            if reply["ok"] == false {
                let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Açılamadı."));
                shell.toast(&why, false, cx);
            } else if !done.is_empty() {
                let said = shell.dictionary.t(done);
                shell.toast(&said, true, cx);
            }
        });
    }

    pub fn show_section(&mut self, id: &'static str) {
        self.settings.section = id;
    }

    fn test_notification(&mut self, cx: &mut Context<Self>) {
        if self.value_of("notifications") == false {
            let why = self.dictionary.t("Önce \"Masaüstü bildirimlerini göster\" anahtarını aç.");
            self.toast(&why, false, cx);
            return;
        }
        let body = self.dictionary.t("Bildirimler çalışıyor ✓");
        crate::sounds::play(self.value_of("notifSound").as_str().unwrap_or("knock"));
        self.ask("notify:show", json!({ "title": "SteamEdge", "body": body }), cx, |shell, reply, cx| {
            let ok = reply["ok"] != false;
            let said = if !ok {
                shell.dictionary.t(reply["error"].as_str().unwrap_or("Bildirim gösterilemedi"))
            } else {
                shell.dictionary.t("Bildirim gönderildi. Görünmediyse Windows > Ayarlar > Bildirimler altında SteamEdge iznini kontrol et.")
            };
            shell.toast(&said, ok, cx);
        });
    }

    /// Why a row does nothing at the moment.
    fn closed(&self, key: &str) -> Option<&'static str> {
        let on = |k: &str| *self.value_of(k) == true;
        let notifications = *self.value_of("notifications") != false;
        let (open, why) = match key {
            "achSpread" => (*self.value_of("achSafeMode") != false, "Güvenli mod kapalıyken açılış aralığı sapmaz."),
            "undercutCents" => {
                (*self.value_of("saleMode") == "undercut", "Yalnızca varsayılan satış fiyatı \"En ucuzun altına in\" iken kullanılır.")
            }
            "sellBatchWaitMin" => {
                (self.value_of("bulkSellLimit").as_f64().unwrap_or(0.0) > 0.0, "Parti büyüklüğü 0 iken satış partilere bölünmez.")
            }
            "shuffleBoost" => (
                self.cards.settings["seqIdle"] == true,
                "Yalnızca Saat Yükseltici'de sıralı bekletme açıkken geçerli; eş zamanlı yükseltmede sıra yoktur.",
            ),
            "boostSyncMode" => (on("boostSync"), "\"Saatleri eşitle\" kapalıyken kullanılmaz."),
            "boostSyncTargetHours" => {
                (on("boostSync") && *self.value_of("boostSyncMode") == "manual", "Yalnızca hedef \"Elle girilen saat\" iken kullanılır.")
            }
            "notifyFarm" | "notifyBoost" | "notifyAch" | "notifyError" | "notifyPriceDrop" | "quietHoursEnabled" | "notifSound"
            | "notifyChat" => (notifications, "Masaüstü bildirimleri kapalıyken hiçbir bildirim gösterilmez."),
            "hideGameName" => {
                (self.cards.settings["personaState"] != "invisible", "Hesap görünürlüğü Görünmez iken oyun adı zaten görünmez.")
            }
            "grScheduleFrom" => (on("grScheduleEnabled"), "\"Gerçekçi Mod zamanlayıcısı\" kapalıyken kullanılmaz."),
            "farmScheduleFrom" => (on("farmScheduleEnabled"), "\"Kart düşürme zamanlayıcısı\" kapalıyken kullanılmaz."),
            "quietFrom" => (notifications && on("quietHoursEnabled"), "\"Sessiz saatler\" kapalıyken kullanılmaz."),
            "chatReplyText" | "chatReplyCooldown" => (on("chatAutoReply"), "\"Otomatik yanıt gönder\" kapalıyken kullanılmaz."),
            _ => return None,
        };
        (!open).then_some(why)
    }

    fn local_moment(&self, at: u64) -> String {
        let Some(when) = Local.timestamp_millis_opt(at as i64).single() else { return "-".into() };
        let time = when.format(if self.language == "en" { "%I:%M %p" } else { "%H:%M" }).to_string();
        if when.date_naive() == Local::now().date_naive() { time } else { format!("{} {time}", self.local_date(at)) }
    }

    fn hours_of(&self, ms: u64) -> String {
        if ms >= 3_600_000 {
            format!("{} {}", self.decimal((ms as f64 / 360_000.0).round() / 10.0), self.dictionary.t("saat"))
        } else {
            format!("{} {}", (ms + 30_000) / 60_000, self.dictionary.t("dk"))
        }
    }

    fn stats_rows(&self) -> [(&'static str, String); 7] {
        let s = &self.settings.stats;
        let tr = |x: &str| self.dictionary.t(x);
        let best = s["dailyCards"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, n)| number(n) > 0)
            .max_by_key(|(_, n)| number(n))
            .map_or_else(|| "-".into(), |(day, n)| format!("{day} · {}", fill(tr("# kart"), &[number(n).to_string()])));
        let priced = s["pricedForSale"].as_f64().unwrap_or(0.0);
        let average = if priced > 0.0 { self.money(s["saleAmount"].as_f64().unwrap_or(0.0) / priced / 100.0) } else { "-".into() };
        let streak = number(&s["longestRunMs"]);
        [
            ("Toplam Çalışma Süresi", self.hours_of(number(&s["totalRuntimeMs"]))),
            ("Düşürülen Kart", number(&s["cardsDropped"]).to_string()),
            ("Satışa Sunulan Öğe", number(&s["cardsSold"]).to_string()),
            ("Toplam Yükseltme Süresi", self.hours_of(number(&s["boostRuntimeMs"]))),
            ("En Verimli Gün", best),
            ("Ortalama Satış", average),
            ("Kesintisiz Çalışma", if streak >= 60_000 { self.hours_of(streak) } else { "-".into() }),
        ]
    }

    /// What was lost of the connection in the last 24 hours.
    fn history_lines(&self) -> Vec<String> {
        let h = &self.settings.history;
        if h["ok"] != true {
            return vec!["-".into()];
        }
        let tr = |s: &str| self.dictionary.t(s);
        let with = |s: &str, n: u64| fill(tr(s), &[n.to_string()]);
        let span = |ms: u64| match (ms + 500) / 1000 {
            s @ 0..60 => with("# sn", s),
            s if s < 3600 => with("# dk", s / 60),
            s => {
                let rest = s / 60 % 60;
                with("# sa", s / 3600) + &if rest > 0 { format!(" {}", with("# dk", rest)) } else { String::new() }
            }
        };
        let mut out = Vec::new();
        let down = number(&h["downSince"]);
        if down > 0 {
            out.push(fill(tr("Şu an kopuk, # süredir."), &[span(crate::now_ms().saturating_sub(down))]));
        }
        if number(&h["drops"]) == 0 && number(&h["abandoned"]) == 0 {
            out.push(tr("Son 24 saatte kopma yok."));
            return out;
        }
        out.push(fill(
            tr("Son 24 saat: # kopma, toplam # kopuk, en uzunu #."),
            &[number(&h["drops"]).to_string(), span(number(&h["downMs"])), span(number(&h["longestMs"]))],
        ));
        let last = number(&h["lastDropAt"]);
        if last > 0 {
            let at = self.local_moment(last);
            out.push(match text(&h["lastCause"]) {
                "" => fill(tr("Son kopma: #"), &[at]),
                cause => fill(tr("Son kopma: # (#)"), &[at, tr(cause)]),
            });
        }
        out
    }

    fn copy_value(&mut self, value: &str, name: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(value.to_owned()));
        let said = format!("{} {}", self.dictionary.t(name), self.dictionary.t("panoya kopyalandı."));
        self.toast(&said, true, cx);
    }

    // ---- the parts of the page ----

    fn card_head(&self, name: &str, color: Rgba) -> Div {
        let t = self.theme;
        div()
            .h(px(44.0))
            .px(px(18.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(9.0))
            .rounded_t(px(11.0))
            .bg(t.bar)
            .border_b_1()
            .border_color(t.line)
            .child(kit::dot(6.0, color))
            .child(kit::label(t, self.dictionary.t(name), 0.16).min_w_0())
    }

    fn setting_name(&self, at: usize, label: &str, tip: &str) -> Div {
        let t = self.theme;
        let name = div().min_w_0().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(t.title);
        div().flex().items_center().gap(px(8.0)).min_w_0().child(name.child(self.dictionary.t(label))).when(!tip.is_empty(), |d| {
            d.child(
                div()
                    .id(("tip", at))
                    .w(px(14.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.muted)
                    .hover(move |s| s.text_color(t.title))
                    .child("?")
                    .tooltip(self.tip(tip)),
            )
        })
    }

    /// A box to write in, as wide as the page of Electron has it.
    #[allow(clippy::too_many_arguments)]
    fn setting_field(&self, key: &str, width: f32, mono: bool, center: bool, off: bool, window: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let Some(input) = self.settings_inputs.fields.get(key) else { return div() };
        let focused = input.focus_handle(cx).is_focused(window);
        let mut inside = Input::new(input)
            .appearance(false)
            .disabled(off)
            .h(px(34.0))
            .px(px(if width < 110.0 { 10.0 } else { 12.0 }))
            .text_size(px(if center { 13.0 } else { 12.0 }));
        if mono {
            inside = inside.font_family(MONO);
        }
        if center {
            inside = inside.text_align(gpui::TextAlign::Center);
        }
        kit::field(t, 36.0, focused).bg(t.bar).w(px(width)).flex_shrink_0().child(inside)
    }

    fn setting_row(&self, at: usize, row: &'static Row, last: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let key = row.key;
        let closed = self.closed(key);
        let off = closed.is_some();
        let open = |id: &'static str, channel: &'static str, cx: &mut Context<Self>| {
            round(t, id, tr("Aç"), 12.0, 0.1).on_click(cx.listener(move |s, _, _, cx| s.settings_act(channel, "", cx)))
        };
        let right = || div().flex().flex_shrink_0().items_center().gap(px(8.0));
        let mono = |said: String, size: f32, color| {
            div().flex_shrink_0().font_family(MONO).text_size(px(size)).font_weight(FontWeight::BOLD).text_color(color).child(said)
        };
        let mut name = self.setting_name(at, row.label, row.tip);
        let control = match row.kind {
            Kind::Head | Kind::Card(_) => div(),
            Kind::Toggle => {
                let on = *self.value_of(key) == true;
                let switch = kit::switch(t, ("toggle", at), on);
                right().child(if off { switch } else { switch.on_click(cx.listener(move |s, _, _, cx| s.put(key, json!(!on), cx))) })
            }
            Kind::Select(options) => {
                let choices = options.iter().map(|(value, label)| ((*value).to_owned(), tr(label))).collect();
                let width = match key {
                    "saleMode" => 200.0,
                    "boostSyncMode" | "reconnectPolicy" => 240.0,
                    _ => 184.0,
                };
                let current = shown(self.value_of(key));
                let list = self.select(format!("setting-{key}"), Look::inner(t), &current, choices, cx, move |s, value, _, cx| {
                    if let Some(picked) = typed_as(&s.cards.settings[key], &value) {
                        s.put(key, picked, cx);
                    }
                });
                right().when(key == "logLevel", |d| d.child(open("log-open", "log:open", cx))).child(list.w(px(width)))
            }
            Kind::Number(_, _, unit) => {
                let unit = match key {
                    "undercutCents" => tr(money::subunit(self.cards.settings["accountCurrency"].as_str())),
                    "invLowValue" => money::symbol(self.cards.settings["accountCurrency"].as_str()),
                    "boostSyncTargetHours" => String::new(),
                    _ => tr(unit),
                };
                if key == "boostSyncTargetHours" {
                    right().child(self.setting_field(key, 120.0, false, false, off, window, cx))
                } else {
                    right()
                        .w(px(184.0))
                        .justify_end()
                        .child(self.setting_field(key, 78.0, true, true, off, window, cx))
                        .child(div().w(px(52.0)).flex_shrink_0().text_size(px(11.0)).text_color(t.muted).child(unit))
                }
            }
            Kind::Text if key == "chatReplyText" => right().child(self.setting_field(key, 250.0, false, false, off, window, cx)),
            Kind::Text => right().child(self.setting_field(key, 260.0, true, false, off, window, cx)),
            Kind::Secret => right().child(self.setting_field(key, 110.0, true, true, off, window, cx)),
            Kind::Time(to) => right()
                .child(self.setting_field(key, 100.0, true, false, off, window, cx))
                .child(div().text_size(px(11.0)).text_color(t.muted).child("-"))
                .child(self.setting_field(to, 100.0, true, false, off, window, cx)),
            Kind::Extra(Extra::Shape) => {
                let mut choices = vec![(String::new(), tr("Şekil seç"))];
                choices.extend(["16:9", "16:10", "4:3", "1:1", "3:4", "9:16"].map(|s| (s.to_owned(), s.to_owned())));
                right().child(
                    self.select("window-shape", Look::inner(t), "", choices, cx, |_, shape, window, cx| {
                        // the window answers at once, which it cannot while this click is still being handled
                        window.spawn(cx, async move |_| crate::desktop::take_shape(&shape)).detach();
                    })
                    .w(px(184.0)),
                )
            }
            Kind::Extra(Extra::Currency) => {
                let code = self.cards.settings["accountCurrency"].as_str();
                let about = tr(match code {
                    Some(_) => "Steam Topluluk Pazarı para birimi. Tutarlar aynen bu birimde gösterilir, dönüşüm yapılmaz.",
                    None => "Pazar para birimi henüz okunmadı - Steam oturumu bekleniyor",
                });
                name = div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .min_w_0()
                    .child(name)
                    .child(div().text_size(px(11.0)).text_color(t.muted).child(about));
                mono(code.unwrap_or("-").to_owned(), 12.0, if code.is_some() { t.ok } else { t.warn })
            }
            Kind::Extra(Extra::History) => {
                // the long text beside it wraps, not the name
                name = div().flex_shrink_0().child(name);
                let mut said = div().min_w_0().max_w(px(340.0)).text_size(px(12.0)).line_height(gpui::relative(1.5)).text_right();
                for line in self.history_lines() {
                    said = said.child(div().child(line));
                }
                right().flex_shrink(1.0).min_w_0().child(said).child(open("connection-open", "log:openConnection", cx))
            }
            Kind::Extra(Extra::Memory) => {
                name = div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .min_w_0()
                    .child(name)
                    .child(div().text_size(px(12.0)).text_color(t.muted).child(tr("Tüm SteamEdge süreçlerinin toplamı")));
                let kb = self.settings.memory["totalKb"].as_f64();
                mono(kb.map_or_else(|| "-".into(), |kb| format!("{} MB", (kb / 1024.0).round())), 15.0, t.title)
            }
            Kind::Extra(Extra::Pictures) => {
                right().child(round(t, "pictures-clear", tr("Boşalt"), 16.0, 0.1).on_click(cx.listener(|s, _, _, cx| {
                    let waiting = s.dictionary.t("Önbellek boşaltılıyor...");
                    let id = s.busy(&waiting, cx);
                    s.ask("app:memoryClear", Value::Null, cx, move |shell, reply, cx| {
                        let mb = (reply["gainKb"].as_f64().unwrap_or(0.0) / 1024.0).round() as u64;
                        let said = if mb > 0 {
                            fill(shell.dictionary.t("# MB geri alındı."), &[mb.to_string()])
                        } else {
                            shell.dictionary.t("Önbellek boşaltıldı.")
                        };
                        shell.settled(id, &said, true, cx);
                        shell.read_memory(cx);
                    });
                })))
            }
        };
        // these stand without a line under them in the page this one follows
        let bare = ["boostSync", "boostSyncMode", "notifyChat", "chatAutoReply", "chatReplyText", "proxyUrl"].contains(&key);
        let lit = self.settings.lit == Some(at);
        div()
            .relative()
            .py(px(13.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .when(!last && !bare, |d| d.border_b_1().border_color(t.hover))
            .when(lit, |d| d.bg(Rgba { a: 0.16, ..t.focus }).rounded(px(10.0)))
            .child(name)
            .child(control)
            .when_some(closed, |d, why| {
                // why it does nothing; nothing under it can be pressed
                d.opacity(0.4).child(div().id(("closed", at)).absolute().inset_0().occlude().tooltip(self.tip(why)))
            })
    }

    /// The cards a section is made of: its rows, then what belongs to one of them.
    fn section_cards(&mut self, section: &'static str, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let mut out = div().flex().flex_col().gap(px(14.0)).min_w_0();
        match section {
            "stats" => return out.child(self.stats_card(cx)),
            "about" => return self.about_cards(out),
            _ => {}
        }
        let list: Vec<(usize, &'static Row)> = rows::ROWS.iter().enumerate().filter(|(_, r)| r.section == section).collect();
        let mut from = 0;
        while from < list.len() {
            let (_, first) = list[from];
            let Kind::Card(color) = first.kind else { break };
            let to = (from + 1..list.len()).find(|n| matches!(list[*n].1.kind, Kind::Card(_))).unwrap_or(list.len());
            let head = self.card_head(first.label, color(t)).when(from == 0 && OWN.contains(&section), |d| {
                d.child(
                    div()
                        .id("scope")
                        .ml_auto()
                        .flex_shrink_0()
                        .px(px(9.0))
                        .py(px(2.0))
                        .rounded_full()
                        .border_1()
                        .border_color(t.accent)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.title)
                        .child(kit::spaced(tr("Bu hesaba özel"), 0.04))
                        .tooltip(self.tip("Her hesabın kendi değeri var; değişiklik yalnızca açık hesabı etkiler.")),
                )
            });
            let mut card = kit::panel(t).flex().flex_col().child(head);
            if first.label == "Yedekleme" {
                card = card.child(self.backup_box(cx));
            }
            let mut body = div().px(px(18.0)).pb(px(4.0)).flex().flex_col();
            if !first.tip.is_empty() {
                let about = div().pt(px(14.0)).text_color(t.muted).line_height(gpui::relative(1.6));
                let small = first.label == "Saat Eşitleme";
                body = body
                    .child(about.pb(px(if small { 4.0 } else { 8.0 })).text_size(px(if small { 11.0 } else { 12.0 })).child(tr(first.tip)));
            }
            if first.label == "Modüller" {
                body = body.child(self.module_rows(cx));
            } else {
                for (n, &(at, row)) in list.iter().enumerate().take(to).skip(from + 1) {
                    body = body.child(if matches!(row.kind, Kind::Head) {
                        let name = div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.off);
                        div().pt(px(17.0)).pb(px(10.0)).child(name.child(kit::caps(tr(row.label), 0.16)))
                    } else {
                        self.setting_row(at, row, n + 1 == to, window, cx)
                    });
                }
            }
            card = card.child(body);
            if from == 0 {
                card = card.children(self.card_buttons(section, cx));
            }
            out = out.child(card);
            from = to;
        }
        if section == "general" { out.child(self.danger_box(cx)) } else { out }
    }

    /// The buttons at the foot of a card.
    fn card_buttons(&self, section: &str, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let button = |id: &'static str, name: &str| kit::plain(t, id, tr(name)).px(px(15.0));
        let foot = div().px(px(18.0)).py(px(14.0)).flex().flex_wrap().gap(px(10.0)).border_t_1().border_color(t.line);
        match section {
            "notif" => {
                Some(foot.child(button("test", "Test Bildirimi Gönder").on_click(cx.listener(|s, _, _, cx| s.test_notification(cx)))))
            }
            "advanced" => Some(
                foot.child(button("price-clear", "Fiyat Önbelleğini Temizle").on_click(cx.listener(|s, _, _, cx| {
                    s.question(
                        "Fiyat önbelleği temizlensin mi?",
                        "Kayıtlı en düşük fiyatlar ve satış geçmişi silinir. Envanter açılınca fiyatlar Steam'den yeniden çekilir; büyük envanterde bu birkaç dakika sürebilir.",
                        "Temizle",
                        "",
                        |s, cx| {
                            s.inventory.prices.clear();
                            s.inventory.history.clear();
                            s.settings_act("settings:clearPriceCache", "Fiyat önbelleği temizlendi.", cx)
                        },
                        cx,
                    )
                })))
                .child(
                    button("folder", "Veri Klasörünü Aç")
                        .on_click(cx.listener(|s, _, _, cx| s.settings_act("settings:openConfigFolder", "", cx))),
                )
                .child(button("export-2", "Ayarları Dışa Aktar").on_click(cx.listener(|s, _, _, cx| s.backup("settings:export", cx))))
                .child(button("import-2", "İçe Aktar").on_click(cx.listener(|s, _, _, cx| s.ask_import(cx)))),
            ),
            _ => None,
        }
    }

    fn ask_import(&mut self, cx: &mut Context<Self>) {
        self.question(
            "Yedekten geri yüklensin mi?",
            "Seçeceğin dosyadaki ayarlar mevcut ayarların ÜZERİNE yazılır ve hemen uygulanır. Bu bilgisayarda kayıtlı hesapların istatistikleri ve seçili oyunları da yedekten geri yüklenir.",
            "Dosya Seç",
            "Steam oturumun ve kayıtlı hesapların etkilenmez.",
            |s, cx| s.backup("settings:import", cx),
            cx,
        );
    }

    fn backup_box(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let about = format!(
            "{} {}.",
            tr(
                "Tüm tercihler, seçili oyunlar ve kalıcı istatistikler tek bir .json dosyasına yazılır. Oturum bilgileri ve şifreler yedeğe"
            ),
            kit::strong(t.text, &tr("dahil edilmez")),
        );
        let info = if self.settings.backup.is_empty() { "-".to_owned() } else { self.settings.backup.clone() };
        div()
            .px(px(18.0))
            .py(px(16.0))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.title)
                            .child(tr("Ayarları dosyaya aktar / geri yükle")),
                    )
                    .child(div().text_size(px(12.0)).child(kit::marked(&about, t.muted)))
                    .child(div().text_size(px(11.0)).text_color(t.off).child(info)),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(8.0))
                    .child(
                        round(t, "export", tr("Dışa Aktar"), 18.0, 0.14)
                            .bg(gpui::transparent_black())
                            .on_click(cx.listener(|s, _, _, cx| s.backup("settings:export", cx))),
                    )
                    .child(
                        kit::primary(t, "import", tr("İçe Aktar"), true).px(px(18.0)).on_click(cx.listener(|s, _, _, cx| s.ask_import(cx))),
                    ),
            )
    }

    fn danger_box(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let name = div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.bad);
        kit::panel(t)
            .border_color(t.danger)
            .p(px(18.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .child(
                div().min_w_0().flex().flex_col().gap(px(5.0)).child(name.child(kit::caps(tr("Tehlikeli Bölge"), 0.16))).child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.muted)
                        .child(tr("Oturum, kayıtlı hesaplar, ayarlar, istatistikler ve fiyat önbelleği kalıcı olarak silinir.")),
                ),
            )
            .child(red(t, "wipe", tr("Tüm Veriyi Sil"), 20.0, 0.14, FontWeight::BOLD).on_click(cx.listener(|s, _, _, cx| {
                s.question(
                    "TÜM YEREL VERİ SİLİNECEK",
                    "Oturum, kayıtlı hesaplar, ayarlar, kalıcı istatistikler ve fiyat önbelleği kalıcı olarak silinir ve giriş ekranına dönülür.",
                    "Devam",
                    "Steam hesabın etkilenmez - sadece bu bilgisayardaki uygulama verisi temizlenir.",
                    |s, cx| {
                        s.question(
                            "Bu işlem geri alınamaz",
                            "Gerçekten tüm veriyi silmek istiyor musun?",
                            "Evet, Hepsini Sil",
                            "",
                            |s, cx| s.settings_act("settings:wipeAll", "", cx),
                            cx,
                        )
                    },
                    cx,
                )
            })))
    }

    fn module_rows(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let order = Page::ordered(&shown(self.value_of("navOrder")));
        let count = order.len();
        let line = |name: &str| {
            div().py(px(11.0)).flex().items_center().gap(px(10.0)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.title)
                    .child(self.dictionary.t(name)),
            )
        };
        let mut out = div().flex().flex_col();
        for (n, page) in order.iter().enumerate() {
            let mut row = line(page.name()).border_b_1().border_color(t.hover);
            for (id, icon, tip, step, possible) in
                [("up", "up.svg", "Yukarı taşı", -1isize, n > 0), ("down", "down.svg", "Aşağı taşı", 1, n + 1 < count)]
            {
                let order = order.clone();
                row = row.child(if possible {
                    kit::button((id, n), 28.0, 0.0)
                        .w(px(28.0))
                        .border_color(t.line_strong)
                        .text_color(t.muted)
                        .hover(move |s| s.border_color(t.accent))
                        .child(svg().path(icon).size(px(12.0)).text_color(t.muted))
                        .tooltip(self.tip(tip))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            let mut order = order.clone();
                            order.swap(n, n.saturating_add_signed(step));
                            let list: Vec<&str> = order.iter().map(|p| p.id()).collect();
                            s.put("navOrder", json!(list.join(",")), cx);
                        }))
                        .into_any_element()
                } else {
                    div().size(px(28.0)).flex_shrink_0().into_any_element()
                });
            }
            out = out.child(row.child(self.module_switch(*page, cx)));
        }
        out.child(line(Page::Chat.name()).child(self.module_switch(Page::Chat, cx)))
    }

    fn module_switch(&self, page: Page, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(key) = page.module() else { return div().w(px(38.0)).flex_shrink_0().into_any_element() };
        let on = *self.value_of(key) != false;
        kit::switch(self.theme, key, on).on_click(cx.listener(move |s, _, _, cx| s.put(key, json!(!on), cx))).into_any_element()
    }

    fn stats_card(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let tile = |(name, value): &(&'static str, String)| {
            div()
                .flex_1()
                .min_w_0()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .rounded(px(12.0))
                .bg(t.bar)
                .border_1()
                .border_color(t.line)
                .child(kit::label(t, tr(name), 0.1))
                .child(div().font_family(MONO).text_size(px(16.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(value.clone()))
        };
        let all = self.stats_rows();
        let pair = |two: &[(&'static str, String)]| {
            let empty = (two.len() == 1).then(|| div().flex_1().p(px(14.0)).border_1().border_color(gpui::transparent_black()));
            div().flex().gap(px(12.0)).children(two.iter().map(tile)).children(empty)
        };
        let block = |some: &[(&'static str, String)]| div().flex().flex_col().gap(px(12.0)).children(some.chunks(2).map(pair));
        let since = number(&self.settings.stats["since"]);
        let since = if since > 0 { self.local_date(since) } else { "-".into() };
        let note = tr(
            "İstatistikler hesaba özeldir; açık olan hesabın toplamları gösterilir. Satış sayısı ve ortalaması satışa sunulan ilanlara aittir; Steam satılıp satılmadığını bildirmez. Ortalama, Steam kesintisi sonrası eline geçecek tutardır. Kesintisiz çalışma, bir işin bir dakikadan uzun ara vermeden sürdüğü en uzun süredir.",
        );
        let head = self
            .card_head("İstatistikler - kalıcı toplamlar", t.title)
            .child(div().ml_auto().min_w_0().truncate().text_size(px(11.0)).text_color(t.off).child(self.display_name()));
        let name = div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(tr("Kayıt başlangıcı"));
        kit::panel(t).flex().flex_col().child(head).child(
            div()
                .p(px(18.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(block(&all[..4]))
                .child(block(&all[4..]))
                .child(
                    div()
                        .pt(px(16.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .border_t_1()
                        .border_color(t.hover)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(name)
                                .child(div().text_size(px(11.0)).text_color(t.muted).child(since)),
                        )
                        .child(red(t, "stats-reset", tr("İstatistikleri Sıfırla"), 16.0, 0.1, FontWeight::SEMIBOLD).on_click(cx.listener(
                            |s, _, _, cx| {
                                s.question(
                                    "Bu hesabın istatistikleri sıfırlansın mı?",
                                    "Toplam çalışma, düşen kart, satış ve rekorlar sıfırlanır. Diğer hesapların istatistikleri etkilenmez.",
                                    "Sıfırla",
                                    "Bu işlem geri alınamaz.",
                                    |s, cx| {
                                        s.ask("stats:reset", Value::Null, cx, |shell, reply, cx| {
                                            shell.settings.stats = reply;
                                            let said = shell.dictionary.t("İstatistikler sıfırlandı.");
                                            shell.toast(&said, true, cx);
                                        })
                                    },
                                    cx,
                                )
                            },
                        ))),
                )
                .child(div().text_size(px(11.0)).line_height(gpui::relative(1.6)).text_color(t.off).child(note)),
        )
    }

    fn about_cards(&self, out: Div) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let name = |said: String| div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(said);
        let line = |label: &str, value: String, bold: bool| {
            let value = div().font_family(MONO).text_size(px(13.0)).text_color(if bold { t.title } else { t.text }).child(value);
            div()
                .py(px(16.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .border_b_1()
                .border_color(t.hover)
                .child(name(tr(label)))
                .child(value.when(bold, |d| d.font_weight(FontWeight::BOLD)))
        };
        let version = env!("CARGO_PKG_VERSION");
        let about =
            kit::panel(t).flex().flex_col().child(self.card_head("Hakkında", t.muted)).child(
                div()
                    .px(px(18.0))
                    .flex()
                    .flex_col()
                    .child(line("Sürüm", format!("SteamEdge v{version}"), true))
                    .child(line("Motor", format!("steam-core {version}"), false))
                    .child(
                        div().py(px(16.0)).flex().flex_col().gap(px(4.0)).child(name(tr("Çalışma tarzı"))).child(
                            div().text_size(px(12.0)).line_height(gpui::relative(1.6)).text_color(t.muted).child(tr(
                                "Kart, saat, pazar ve başarım işlemleri Steam ağ protokolüyle yürütülür; Steam istemcisi gerekmez.",
                            )),
                        ),
                    ),
            );
        let open =
            |who: &'static str| move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(&format!("https://github.com/{who}"));
        let author = div()
            .id("author")
            .px(px(14.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(t.brand_line)
            .bg(t.hover)
            .cursor_pointer()
            .hover(move |s| s.border_color(t.accent))
            .on_click(open("miabeyefendi"))
            .child(
                div()
                    .size(px(34.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0))
                    .bg(t.selected)
                    .border_1()
                    .border_color(t.line_strong)
                    .font_family(MONO)
                    .text_size(px(12.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.title)
                    .child("MB"),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(name("Miabeyefendi".into()).font_weight(FontWeight::BOLD))
                    .child(div().text_size(px(12.0)).text_color(t.muted).child(tr("SteamEdge geliştiricisi · GitHub’da aç"))),
            );
        let thanks = format!(
            "{} {}{} {}{}",
            tr("SteamEdge sıfırdan yazılmış bağımsız bir uygulamadır. Aşağıdaki projelerden"),
            kit::strong(t.title, &tr("kod alınmamıştır")),
            tr("; her biri Steam'in nasıl çalıştığını anlamak için incelenmiş, çözdükleri problemler ve tercih ettikleri yaklaşımlar bize"),
            kit::strong(t.title, &tr("fikir vermiştir")),
            tr(". Emeği geçen herkese teşekkürler."),
        );
        let mut projects = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().text_size(px(12.0)).line_height(gpui::relative(1.6)).child(kit::marked(&thanks, t.text)));
        for (n, (project, who, why)) in CREDITS.into_iter().enumerate() {
            projects = projects.child(
                div()
                    .id(("credit", n))
                    .px(px(14.0))
                    .py(px(12.0))
                    .flex()
                    .items_start()
                    .gap(px(14.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.bar)
                    .cursor_pointer()
                    .hover(move |s| s.border_color(t.accent))
                    .on_click(open(who))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(name(project.into()).text_size(px(12.0)).font_weight(FontWeight::BOLD))
                            .child(div().text_size(px(11.0)).line_height(gpui::relative(1.55)).text_color(t.muted).child(tr(why))),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .pl(px(16.0))
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(2.0))
                            .border_l_1()
                            .border_color(t.line)
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.off)
                                    .child(kit::caps(tr("Yayımcı"), 0.14)),
                            )
                            .child(div().font_family(MONO).text_size(px(11.0)).text_color(t.title).child(format!("@{who}"))),
                    ),
            );
        }
        let credits = kit::panel(t)
            .flex()
            .flex_col()
            .child(self.card_head("Yapımcı & Teşekkürler", t.accent))
            .child(div().px(px(18.0)).py(px(16.0)).flex().flex_col().gap(px(14.0)).child(author).child(projects));
        out.child(about).child(credits)
    }

    /// One line of the cards at the right; a value that is there is copied by a click.
    fn identity(
        &self,
        at: usize,
        name: String,
        value: Result<(String, String), &'static str>,
        color: Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let t = self.theme;
        let line = div()
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .border_t_1()
            .border_color(t.hover)
            .child(div().flex_shrink_0().text_size(px(12.0)).text_color(color).child(name));
        let said = div().min_w_0().truncate().font_family(MONO).text_size(px(12.0));
        match value {
            Ok((shown, copied)) => line
                .id(("identity", at))
                .cursor_pointer()
                .child(said.font_weight(FontWeight::BOLD).text_color(t.title).child(shown))
                .on_click(cx.listener(move |s, _, _, cx| s.copy_value(&copied, "Kimlik", cx)))
                .into_any_element(),
            Err(why) => line.opacity(0.45).child(said.text_color(t.off).child(self.dictionary.t(why))).into_any_element(),
        }
    }

    /// Who the account is, in every form Steam writes it; all of it is worked out from the one number.
    fn identities(&self) -> Option<[(&'static str, String); 5]> {
        let sid: u64 = self.account_id().parse().ok()?;
        let n = sid.checked_sub(STEAM64_BASE)?;
        Some([
            ("SteamID64", sid.to_string()),
            ("SteamID2", format!("STEAM_1:{}:{}", n % 2, n / 2)),
            ("SteamID3", format!("[U:1:{n}]")),
            ("Hesap No", n.to_string()),
            ("Hex", format!("0x{sid:016X}")),
        ])
    }

    fn account_cards(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let (status, color) = match text(&self.settings.connection["condition"]) {
            "connected" => ("Bağlı", t.ok),
            "connecting" => ("Yeniden bağlanıyor", t.warn),
            "dropped" => ("Bağlantı koptu", t.bad),
            "abandoned" => ("Bağlantı kurulamadı", t.bad),
            _ => ("Bağlı değil", t.muted),
        };
        let line = |name: &str, value: Div| {
            div()
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .border_t_1()
                .border_color(t.hover)
                .child(div().flex_shrink_0().text_size(px(11.0)).text_color(t.muted).child(tr(name)))
                .child(value)
        };
        let level = self.profile["level"].as_u64().map_or_else(|| "-".into(), |l| l.to_string());
        let id = self.account_id();
        let known = self.identities();
        let vanity = self.settings.profile["vanity"].as_str().map(|v| (format!("/id/{v}"), format!("https://steamcommunity.com/id/{v}")));
        let bold = |size: f32, color| div().font_weight(FontWeight::BOLD).text_size(px(size)).text_color(color);
        let mut list = div()
            .flex()
            .flex_col()
            .child(line("Steam Seviyesi", bold(13.0, t.title).font_family(MONO).child(level)))
            .child(line("Hesap Durumu", bold(12.0, color).child(tr(status))))
            .child(line(
                "SteamID64",
                div().child(
                    bold(12.0, t.title)
                        .id("steam-id")
                        .font_family(MONO)
                        .cursor_pointer()
                        .child(if id.is_empty() { "-".to_owned() } else { id.clone() })
                        .on_click(cx.listener(move |s, _, _, cx| s.copy_value(&id, "SteamID64", cx))),
                ),
            ));
        for (at, name) in ["SteamID2", "SteamID3", "Hesap No", "Hex"].into_iter().enumerate() {
            let value = known.as_ref().and_then(|k| k.iter().find(|i| i.0 == name)).map(|i| (i.1.clone(), i.1.clone()));
            list = list.child(self.identity(at, tr(name), value.ok_or("hesap bağlı değil"), t.off, cx));
        }
        let custom = match (known.is_some(), vanity) {
            (true, Some(v)) => Ok(v),
            (true, None) => Err("tanımlı değil"),
            _ => Err("hesap bağlı değil"),
        };
        list = list.child(self.identity(4, tr("Özel Adres"), custom, t.off, cx));
        let version = div().font_family(MONO).text_size(px(12.0)).text_color(t.text).child(format!("v{}", env!("CARGO_PKG_VERSION")));
        list = list.child(line("Sürüm", version));

        let half = |id: &'static str, name: &str, on: bool| {
            kit::button(id, 28.0, 12.0)
                .flex_auto()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .border_color(t.line)
                .text_color(if on { t.muted } else { kit::faded(t, t.off, 0.4) })
                .map(|d| if on { d.hover(move |s| s.border_color(t.accent).text_color(t.title)) } else { d.cursor_default() })
                .child(kit::spaced(tr(name), 0.08))
        };
        let on = known.is_some();
        let everything =
            known.as_ref().map(|k| k.iter().map(|(name, value)| format!("{}: {value}", tr(name))).collect::<Vec<_>>().join("\n"));
        let address = known.as_ref().map(|k| format!("https://steamcommunity.com/profiles/{}", k[0].1));
        let account =
            kit::panel(t).flex().flex_col().child(self.card_head("Hesap", t.title)).child(
                div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div().flex().items_center().gap(px(12.0)).child(self.avatar(44.0, 12.0)).child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(bold(14.0, t.title).truncate().child(self.display_name()))
                                .child(kit::label(t, tr("Steam hesabı"), 0.12)),
                        ),
                    )
                    .child(list)
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(half("identity-copy", "Kopyala", on).when_some(everything, |d, all| {
                                d.on_click(cx.listener(move |s, _, _, cx| s.copy_value(&all, "Kimlik", cx)))
                            }))
                            .child(
                                half("identity-open", "Profili Aç", on)
                                    .when_some(address, |d, address| d.on_click(move |_, _, cx| cx.open_url(&address))),
                            ),
                    )
                    .child(
                        kit::button("sign-out", 36.0, 16.0)
                            .bg(t.danger)
                            .border_color(t.danger)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.on_danger)
                            .hover(move |s| s.bg(t.danger_hover).border_color(t.danger_hover))
                            .child(kit::caps(tr("Çıkış Yap"), 0.12))
                            .on_click(cx.listener(|s, _, _, cx| s.ask_sign_out(cx))),
                    ),
            );

        let mut details = div().px(px(16.0)).pb(px(6.0)).flex().flex_col();
        for (at, (name, value)) in self.account_details().into_iter().enumerate() {
            details = details.child(self.identity(10 + at, tr(name), Ok((value.clone(), value)), t.off, cx));
        }
        let details = kit::panel(t).flex().flex_col().child(self.card_head("Profil ayrıntıları", t.ok)).child(details);

        let changes = self.settings.draft.len();
        let different = self.different_settings();
        let state = [
            ("Son kayıt", self.settings.saved_at.map_or_else(|| "-".into(), |at| self.local_moment(at)), t.info),
            ("Kaydedilmemiş", if changes > 0 { fill(tr("# değişiklik"), &[changes.to_string()]) } else { tr("yok") }, t.warn),
            (
                "Profil",
                match different {
                    None => "-".into(),
                    Some(0) => tr("Varsayılan"),
                    Some(n) => fill(tr("Özel · # ayar"), &[n.to_string()]),
                },
                t.ok,
            ),
        ];
        let mut saved = div().pt(px(4.0)).px(px(16.0)).pb(px(12.0)).flex().flex_col();
        for (at, (name, value, color)) in state.into_iter().enumerate() {
            saved = saved.child(
                kit::row(t, 11.0, at == 2)
                    .gap(px(12.0))
                    .child(div().flex_shrink_0().text_size(px(12.0)).text_color(t.muted).child(tr(name)))
                    .child(bold(12.0, color).min_w_0().truncate().font_family(MONO).child(value)),
            );
        }
        let saved = kit::panel(t).flex().flex_col().child(self.card_head("Yapılandırma", t.info)).child(saved);
        div().flex().flex_col().gap(px(14.0)).child(account).child(details).child(saved)
    }

    /// What Steam tells about the account. What it does not tell is not a line.
    fn account_details(&self) -> Vec<(&'static str, String)> {
        let d = &self.settings.profile["details"];
        let tr = |s: &str| self.dictionary.t(s);
        let plain = |key: &str| Some(shown(&d[key])).filter(|v| !v.is_empty());
        let since = d["memberSince"].as_f64().map(|ms| ms as u64).filter(|ms| *ms > 0).map(|ms| self.local_date(ms)).or_else(|| {
            let said = plain("memberSince")?;
            let day = said.get(..10).and_then(|day| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok());
            let at = day.and_then(|day| Local.from_local_datetime(&day.and_hms_opt(12, 0, 0)?).single());
            Some(at.map_or(said, |at| self.local_date(at.timestamp_millis() as u64)))
        });
        let privacy = match d["privacy"].as_str() {
            Some("public") => Some(tr("Herkese açık")),
            Some("friendsonly") => Some(tr("Yalnızca arkadaşlar")),
            Some("private") => Some(tr("Gizli")),
            other => other.map(str::to_owned),
        };
        [
            ("Üyelik tarihi", since),
            ("Ülke", d["country"].as_str().filter(|c| !c.is_empty()).map(|c| country_name(c, self.language.as_str()))),
            ("Gerçek ad", plain("realName")),
            ("Konum", plain("location")),
            ("Gizlilik", privacy),
            ("Yetkili cihaz", plain("authedMachines")),
            ("Hesap türü", d["limited"].as_bool().map(|l| tr(if l { "Sınırlı hesap" } else { "Tam hesap" }))),
            ("Arkadaş sayısı", plain("friends")),
            ("Grup sayısı", plain("groups")),
            ("Son 2 hafta", d["hours2Weeks"].as_f64().map(|h| self.hours_of((h * 3_600_000.0) as u64))),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }

    /// How many saved settings are not what they start as.
    fn different_settings(&self) -> Option<usize> {
        if !self.settings.defaults.is_object() {
            return None;
        }
        let keys = setting_keys().filter(|k| *k != "language");
        Some(
            keys.filter(|key| {
                let (now, start) = (&self.cards.settings[*key], &self.settings.defaults[*key]);
                !start.is_null()
                    && now != start
                    && !matches!((now.as_f64(), start.as_f64()), (Some(a), Some(b)) if a == b)
                    && shown(now) != shown(start)
            })
            .count(),
        )
    }

    /// Opens the section of a setting and lights it for a moment.
    pub fn show_setting(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = rows::ROWS.get(at) else { return };
        self.show_section(target.section);
        self.settings.lit = Some(at);
        self.settings_inputs.search.update(cx, |input, cx| input.set_value("", window, cx));
        // how far down it stands: the heights of what is above it
        let above: f32 = rows::ROWS[..at]
            .iter()
            .filter(|r| r.section == target.section)
            .map(|r| match r.kind {
                Kind::Card(_) => 62.0,
                Kind::Head => 41.0,
                Kind::Toggle => 49.0,
                _ => 63.0,
            })
            .sum();
        let handle = self.selects.handle("settings");
        let view = f32::from(handle.bounds().size.height) / kit::zoom();
        let down = (self.settings.grid.get().0 + above - view / 2.0).max(0.0);
        handle.set_offset(gpui::point(gpui::px(0.0), -px(down)));
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1800)).await;
            let _ = shell.update(cx, |s, cx| {
                s.settings.lit = None;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The settings a search finds, best first: their place in the list of all rows.
    fn found_settings(&self, query: &str) -> Vec<(usize, &'static Row, String)> {
        let tr = |s: &str| self.dictionary.t(s);
        let mut out: Vec<(u32, usize, &'static Row, String)> = entries()
            .map(|(at, row)| {
                let section = SECTIONS.iter().find(|s| s.0 == row.section).map_or_else(String::new, |s| tr(s.1));
                let keywords = format!("{section} {}", tr(row.tip));
                (crate::extras::score(query, &tr(row.label), &keywords), at, row, section)
            })
            .filter(|f| f.0 > 0)
            .collect();
        out.sort_by_key(|f| std::cmp::Reverse(f.0));
        out.into_iter().take(8).map(|(_, at, row, section)| (at, row, section)).collect()
    }

    fn settings_menu(&self, section: &str, row: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let input = &self.settings_inputs.search;
        let focused = input.focus_handle(cx).is_focused(window);
        let query = input.read(cx).value().trim().to_owned();
        let mut search = div().relative().flex_shrink_0().child(
            kit::field(t, 36.0, focused)
                .rounded_full()
                .bg(t.bar)
                .child(Input::new(input).appearance(false).text_size(px(12.0)).h(px(34.0)).px(px(14.0))),
        );
        if !query.is_empty() && focused {
            let mut list = div().flex().flex_col().p(px(6.0));
            let found = self.found_settings(&query);
            if found.is_empty() {
                list = list
                    .child(div().px(px(12.0)).py(px(18.0)).text_center().text_size(px(12.0)).text_color(t.muted).child(tr("Sonuç yok.")));
            }
            for (n, (at, row, name)) in found.into_iter().enumerate() {
                let on = n == self.settings.hit;
                list = list.child(
                    div()
                        .id(("found", n))
                        .min_h(px(36.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .gap(px(2.0))
                        .rounded(px(10.0))
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .text_color(if on { t.title } else { t.text })
                        .when(on, |d| d.bg(t.selected))
                        .hover(move |s| s.bg(t.selected))
                        .child(div().w_full().truncate().child(tr(row.label)))
                        .child(div().font_family(MONO).text_size(px(12.0)).text_color(if on { t.title } else { t.muted }).child(name))
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |s, _, window, cx| s.show_setting(at, window, cx))),
                );
            }
            let handle = self.selects.handle("settings-found");
            search = search.child(gpui::deferred(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(40.0))
                    .occlude()
                    .rounded(px(12.0))
                    .bg(t.boxed)
                    .border_1()
                    .border_color(t.line_strong)
                    .shadow_lg()
                    .child(kit::scroll("settings-found", &handle, list).max_h(px(300.0))),
            ));
        }
        let mut menu = div().flex().flex_shrink_0();
        menu = if row {
            menu.flex_wrap().items_start().gap(px(6.0)).child(search.w(px(194.0)).mb(px(6.0)))
        } else {
            menu.flex_col().gap(px(4.0)).child(search.mb(px(6.0)))
        };
        for (n, (id, label)) in SECTIONS.into_iter().enumerate() {
            let changed = self.settings.draft.keys().any(|k| section_of(k) == Some(id));
            let mark = if self.settings.saved.contains(&id) {
                Some(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(t.ok).child("✓"))
            } else {
                changed.then(|| kit::dot(7.0, t.warn))
            };
            menu = menu.child(kit::choice(t, ("section", n), tr(label), section == id).gap(px(8.0)).children(mark).on_click(cx.listener(
                move |s, _, _, cx| {
                    s.show_section(id);
                    if id == "advanced" {
                        s.read_memory(cx);
                    }
                    cx.notify();
                },
            )));
        }
        menu
    }

    pub fn settings_page(&mut self, room: Room, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.settings.asked {
            self.read_settings(cx);
        }
        if !self.settings.asked_details {
            self.read_profile(cx);
        }
        if std::mem::take(&mut self.settings.refill) {
            self.refill_settings(window, cx);
        }
        let t = self.theme;
        let section = if self.settings.section.is_empty() { "general" } else { self.settings.section };
        let changes = self.settings.draft.len();
        let cards = self.section_cards(section, window, cx);
        let tr = |s: &str| self.dictionary.t(s);

        let shade = |color| if changes > 0 { color } else { kit::faded(t, color, 0.55) };
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(10.0))
            .child(round(t, "set-reset", tr("Varsayılana Sıfırla"), 16.0, 0.12).font_weight(FontWeight::SEMIBOLD).on_click(cx.listener(
                |s, _, _, cx| {
                    s.question(
                        "Bu sayfadaki ayarlar varsayılana dönecek",
                        "Varsayılan değerler sayfaya yüklenir; Kaydet'e basana kadar hiçbir şey uygulanmaz. Uygulama dili, seçili oyunlar, istatistikler ve Steam oturumun etkilenmez.",
                        "Varsayılanları Yükle",
                        "",
                        |s, cx| s.load_default_settings(cx),
                        cx,
                    )
                },
            )))
            .when(changes > 0, |d| {
                d.child(
                    round(t, "set-discard", tr("Değişiklikleri Geri Al"), 16.0, 0.12)
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(gpui::transparent_black())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.settings.draft.clear();
                            s.settings.refill = true;
                            let said = s.dictionary.t("Değişiklikler geri alındı.");
                            s.toast(&said, true, cx);
                        })),
                )
            })
            .child(
                kit::button("set-save", 36.0, 18.0)
                    .bg(shade(t.button))
                    .border_color(shade(t.brand_line))
                    .font_weight(FontWeight::BOLD)
                    .text_color(shade(t.button_text))
                    .child(kit::caps(tr("Kaydet"), 0.12))
                    .map(|d| {
                        if changes > 0 {
                            d.hover(move |s| s.bg(t.focus)).on_click(cx.listener(|s, _, _, cx| s.save_settings(cx)))
                        } else {
                            d.cursor_default().tooltip(self.tip("Kaydedilecek değişiklik yok."))
                        }
                    }),
            );
        let head = div()
            .when(!room.compact, |d| d.pt(px(16.0)))
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap_x(px(20.0))
            .gap_y(px(10.0))
            .child(kit::title(t, room, "", tr("Ayarlar")))
            .child(buttons);
        let scope = format!(
            "{} {}",
            tr(
                "Ayarlar tüm uygulama için geçerlidir. \"Bu hesaba özel\" bölümlerde her hesabın kendi değeri vardır; yalnızca açık hesap değişir."
            ),
            kit::strong(
                t.title,
                &tr("Değişiklikler Kaydet'e basınca uygulanır; çalışan işler birkaç saniye duraklayıp yeni ayarla sürer."),
            ),
        );
        let scope = div()
            .px(px(16.0))
            .py(px(11.0))
            .flex()
            .items_center()
            .gap(px(9.0))
            .rounded(px(12.0))
            .bg(t.hover)
            .border_1()
            .border_color(t.line_strong)
            .child(svg().path("info.svg").size(px(14.0)).flex_shrink_0().text_color(t.text))
            .child(div().flex_1().min_w_0().text_size(px(12.0)).line_height(gpui::relative(1.55)).child(kit::marked(&scope, t.text)));

        let handle = self.selects.handle("settings");
        let [_, right, bottom, left] = room.around();
        let wide = (room.page - left - right - 12.0).min(1560.0 - left - right);
        // the two columns beside the cards stay in sight while the cards scroll, as far as the cards go
        let (grid_top, grid_height) = self.settings.grid.get();
        let stuck = (f32::from(-handle.offset().y) / kit::zoom() - grid_top).max(0.0);
        let held = |tall: f32| px(stuck.min((grid_height - tall).max(0.0)));
        let menu = self.settings_menu(section, wide <= 700.0, window, cx);
        let account = self.account_cards(cx);
        let gap = px(room.gap(18.0));
        let grid = if wide > 1000.0 {
            let side = self.selects.handle("settings-account");
            let tall = f32::from(side.bounds().size.height) / kit::zoom();
            div()
                .flex()
                .items_start()
                .gap(gap)
                .child(menu.w(px(194.0)).relative().top(held(522.0)))
                .child(cards.flex_1())
                .child(kit::scroll("settings-account", &side, account).w(px(282.0)).max_h(px(room.h)).flex_shrink_0().top(held(tall)))
        } else if wide > 700.0 {
            let column = div().flex_1().min_w_0().flex().flex_col().gap(gap).child(cards).child(account);
            div().flex().items_start().gap(gap).child(menu.w(px(176.0)).relative().top(held(522.0))).child(column)
        } else {
            div().flex().flex_col().gap(gap).child(menu).child(cards).child(account)
        };
        let (measured, scrolled) = (self.settings.grid.clone(), handle.clone());
        let measure = gpui::canvas(
            move |bounds, _, _| {
                let top = bounds.origin.y - scrolled.bounds().origin.y - scrolled.offset().y;
                measured.set((f32::from(top) / kit::zoom(), f32::from(bounds.size.height) / kit::zoom()));
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0();
        let inside = kit::pad(div(), room.around())
            .pb(px(bottom))
            .max_w(px(1560.0))
            .flex()
            .flex_col()
            .gap(gap)
            .child(head)
            .child(scope)
            .child(div().relative().child(measure).child(grid));
        div().flex().flex_col().child(kit::scroll("settings", &handle, div().child(inside)).flex_1())
    }
}

/// A round button as high as the boxes beside it.
fn round(t: Theme, id: &'static str, said: String, side: f32, em: f32) -> gpui::Stateful<Div> {
    kit::button(id, 36.0, side)
        .bg(t.bar)
        .border_color(t.raised)
        .font_weight(FontWeight::BOLD)
        .text_color(t.text)
        .hover(move |s| s.border_color(t.accent).text_color(t.title))
        .child(kit::caps(said, em))
}

/// The same for what cannot be taken back.
fn red(t: Theme, id: &'static str, said: String, side: f32, em: f32, weight: FontWeight) -> gpui::Stateful<Div> {
    kit::button(id, 36.0, side)
        .border_color(t.danger)
        .font_weight(weight)
        .text_color(t.bad)
        .hover(move |s| s.bg(t.danger_hover).border_color(t.danger_hover).text_color(t.on_danger))
        .child(kit::caps(said, em))
}

/// The name of a country in the language of the app; Windows knows them all.
fn country_name(code: &str, language: &str) -> String {
    let region = std::ffi::CString::new(format!("und_{code}"));
    let (Ok(region), Ok(language)) = (region, std::ffi::CString::new(language)) else { return code.to_owned() };
    let mut out = [0u16; 128];
    let mut error = windows::Win32::Globalization::UErrorCode::default();
    // SAFETY: both names end with a zero and outlive the call; the buffer is passed with its size.
    let long = unsafe {
        windows::Win32::Globalization::uloc_getDisplayCountry(
            windows::core::PCSTR(region.as_ptr().cast()),
            windows::core::PCSTR(language.as_ptr().cast()),
            out.as_mut_ptr(),
            out.len() as i32,
            &mut error,
        )
    };
    match usize::try_from(long) {
        Ok(long) if error.0 <= 0 && (1..=out.len()).contains(&long) => String::from_utf16_lossy(&out[..long]),
        _ => code.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_keeps_the_type_of_the_saved_value() {
        assert_eq!(typed_as(&json!(30), "60"), Some(json!(60)));
        assert_eq!(typed_as(&json!("30"), "60"), Some(json!("60")));
        assert_eq!(typed_as(&json!(1), "x"), None);
    }

    #[test]
    fn every_row_belongs_to_a_section() {
        assert!(rows::ROWS.iter().all(|r| SECTIONS.iter().any(|s| s.0 == r.section)));
    }
}
