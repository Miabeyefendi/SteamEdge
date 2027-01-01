//! The Inventory & Market page of src/main/pages/inventory.html and js/inventory.js, with js/prices.js.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{ClickEvent, ClipboardItem, Context, Div, Entity, FontWeight, Rgba, Subscription, Window, div, prelude::*, svg};
use gpui_component::input::{InputEvent, InputState};
use serde_json::{Value, json};

use crate::confirm::{Ask, Confirm};
use crate::kit::{self, Look, MONO, Room, px};
use crate::overview::fill;
use crate::shell::{Page, Shell};
use crate::{backend, images, money, now_ms};

pub const COMMUNITY: &str = "753:6";
const ROW_H: f32 = 46.0;
const TYPES: [(&str, &str); 9] = [
    ("", "Tüm türler"),
    ("card", "Kartlar"),
    ("background", "Arka Planlar"),
    ("emoticon", "İfadeler"),
    ("coupon", "Kuponlar"),
    ("profile", "Profil Öğeleri"),
    ("booster", "Booster Paketleri"),
    ("gems", "Gemler"),
    ("other", "Diğer"),
];
const STATES: [(&str, &str); 5] = [
    ("", "Tüm durumlar"),
    ("marketable", "Satılabilir"),
    ("notmarketable", "Satılamaz"),
    ("tradable", "Takaslanabilir"),
    ("nottradable", "Takaslanamaz"),
];
const PRICES: [(&str, f64, f64); 4] = [("0-1", 0.0, 1.0), ("1-5", 1.0, 5.0), ("5-10", 5.0, 10.0), ("10-", 10.0, f64::INFINITY)];
pub const STRATEGIES: [(&str, &str); 5] =
    [("median", "Ortalamadan"), ("undercut", "Altına in"), ("match", "En ucuzla aynı"), ("instant", "Hemen sat"), ("manual", "Kendim")];

/// The filters and the order of the list.
#[derive(Default, Clone)]
pub struct View {
    pub kind: &'static str,
    pub state: Option<&'static str>,
    pub price: &'static str,
    pub game: String,
    pub grid: bool,
    sort: &'static str,
    ascending: bool,
    group: Option<bool>,
}

#[derive(Default)]
pub struct Inventory {
    /// "app:context" of the inventory on screen; empty is the community one
    source: String,
    /// The games with items: (id, name)
    sources: Vec<(String, String)>,
    asked_sources: bool,
    /// What was read, per source; one line per item kind with its count and asset ids
    pub kept: HashMap<String, Rc<Vec<Value>>>,
    loading: bool,
    failed: Option<String>,
    incomplete: bool,
    pub view: View,
    pub selected: HashSet<String>,
    anchor: Option<String>,
    detail: Option<String>,
    strategy: &'static str,
    pub prices: HashMap<String, Value>,
    /// The realised sales per item; null where Steam gave none
    pub history: HashMap<String, Value>,
    pub orders: HashMap<String, Value>,
    asking_history: HashSet<String>,
    asking_orders: HashSet<String>,
    fetching: bool,
    /// The averages being fetched: done and total
    average: Option<(u64, u64)>,
    progress: String,
    asked_prices: bool,
    /// The message of "refresh the inventory" on the Overview, until the answer is here
    refreshing: Option<u64>,
    /// The indexes on screen, worked out once per draw
    shown: Vec<usize>,
}

pub struct InventoryInputs {
    pub search: Entity<InputState>,
    pub manual: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl InventoryInputs {
    pub fn new(search_hint: String, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint));
        let manual = cx.new(|cx| InputState::new(window, cx).placeholder("0,00"));
        let subscriptions = [&search, &manual]
            .map(|input| {
                cx.subscribe_in(input, window, |_, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .into();
        Self { search, manual, _subscriptions: subscriptions }
    }
}

pub fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub fn number(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

/// One line per item kind: the copies add up, their asset ids are kept.
pub fn merge(items: &[Value]) -> Vec<Value> {
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut out: Vec<Value> = Vec::new();
    for item in items {
        let amount = item["amount"].as_u64().unwrap_or(1);
        match at.get(text(&item["dedupKey"])) {
            Some(&i) => {
                let one = &mut out[i];
                one["count"] = json!(number(&one["count"]) + amount);
                if let Some(ids) = one["assetIds"].as_array_mut() {
                    ids.push(item["assetId"].clone());
                }
            }
            None => {
                at.insert(text(&item["dedupKey"]), out.len());
                let mut one = item.clone();
                one["count"] = json!(amount);
                one["assetIds"] = json!([item["assetId"]]);
                out.push(one);
            }
        }
    }
    out
}

fn status(item: &Value) -> (&'static str, u8) {
    if item["marketable"] == true {
        ("Satılabilir", 2)
    } else if item["tradable"] == true {
        ("Takas", 1)
    } else {
        ("Satılamaz", 0)
    }
}

fn foil(item: &Value) -> bool {
    text(&item["name"]).to_lowercase().contains("(foil)")
}

impl Shell {
    pub fn inv_source(&self) -> &str {
        if self.inventory.source.is_empty() { COMMUNITY } else { &self.inventory.source }
    }

    pub fn inv_items(&self) -> Rc<Vec<Value>> {
        self.inventory.kept.get(self.inv_source()).cloned().unwrap_or_default()
    }

    pub fn money(&self, value: f64) -> String {
        money::format(value, self.cards.settings["accountCurrency"].as_str())
    }

    pub fn lowest(&self, item: &Value) -> Option<f64> {
        self.inventory.prices.get(text(&item["marketHashName"]))?["lowestValue"].as_f64()
    }

    /// The middle of the realised sales if known, otherwise Steam's 24 hour figure. Never a listing price.
    pub fn median_shown(&self, item: &Value) -> Option<f64> {
        let hash = text(&item["marketHashName"]);
        self.inventory
            .history
            .get(hash)
            .and_then(|h| h["stats"]["median"].as_f64())
            .or_else(|| self.inventory.prices.get(hash)?["medianValue"].as_f64())
    }

    /// For totals and order the lowest listing is the last resort.
    pub fn worth(&self, item: &Value) -> Option<f64> {
        self.median_shown(item).or_else(|| self.lowest(item))
    }

    /// The price a buyer pays under a strategy, never below the market's smallest.
    pub fn strategy_price(&self, item: &Value, strategy: &str, manual: Option<f64>) -> Option<f64> {
        let hash = text(&item["marketHashName"]);
        let orders = self.inventory.orders.get(hash);
        let low = orders.and_then(|o| o["lowestSell"].as_f64()).or_else(|| self.lowest(item));
        let cut = self.cards.settings["undercutCents"].as_f64().filter(|v| *v > 0.0).unwrap_or(1.0) / 100.0;
        let price = match strategy {
            "manual" => manual,
            "undercut" => low.map(|l| l - cut),
            "match" => low,
            // the highest waiting order; without one the last sale, then the average
            "instant" => orders
                .and_then(|o| o["highestBuy"].as_f64())
                .or_else(|| self.inventory.history.get(hash).and_then(|h| h["last"].as_f64()))
                .or_else(|| self.worth(item)),
            _ => self.worth(item),
        };
        price.map(|p| p.max(money::smallest(self.cards.settings["accountCurrency"].as_str())))
    }

    pub fn strategy(&self) -> &'static str {
        if !self.inventory.strategy.is_empty() {
            return self.inventory.strategy;
        }
        match self.cards.settings["saleMode"].as_str() {
            Some("lowest" | "match") => "match",
            Some("undercut") => "undercut",
            Some("manual") => "manual",
            _ => "median",
        }
    }

    pub fn manual_price(&self, cx: &Context<Self>) -> Option<f64> {
        self.inventory_inputs.manual.read(cx).value().trim().replace(',', ".").parse().ok().filter(|v: &f64| *v > 0.0)
    }

    fn inv_state_filter(&self) -> &'static str {
        self.inventory.view.state.unwrap_or(if self.cards.settings["hideUnsellable"] == true { "marketable" } else { "" })
    }

    fn inv_sort(&self) -> (&str, bool) {
        let v = &self.inventory.view;
        if !v.sort.is_empty() {
            return (v.sort, v.ascending);
        }
        (self.cards.settings["invDefaultSort"].as_str().filter(|s| !s.is_empty()).unwrap_or("value"), false)
    }

    fn inv_grouped(&self) -> bool {
        self.inventory.view.group.unwrap_or_else(|| self.cards.settings["groupByGame"] == true)
    }

    fn arrange(&self, items: &[Value], query: &str) -> Vec<usize> {
        let query = query.to_lowercase();
        let v = &self.inventory.view;
        let state = self.inv_state_filter();
        let bucket = PRICES.iter().find(|p| p.0 == v.price);
        let hide_sold = self.cards.settings["hideAfterSell"] == true;
        let mut out: Vec<usize> = (0..items.len())
            .filter(|&i| {
                let it = &items[i];
                let marketable = it["marketable"] == true;
                let tradable = it["tradable"] == true;
                !(hide_sold && it["assetIds"].as_array().is_some_and(|a| a.iter().all(|id| self.sold_here(it, id))))
                    && (v.kind.is_empty() || it["type"] == v.kind)
                    && (v.game.is_empty() || it["gameName"] == v.game.as_str())
                    && match state {
                        "marketable" => marketable,
                        "notmarketable" => !marketable,
                        "tradable" => tradable,
                        "nottradable" => !tradable,
                        _ => true,
                    }
                    && (query.is_empty()
                        || text(&it["name"]).to_lowercase().contains(&query)
                        || text(&it["gameName"]).to_lowercase().contains(&query))
                    && bucket.is_none_or(|b| self.worth(it).is_some_and(|p| p >= b.1 && p <= b.2))
            })
            .collect();
        let (sort, ascending) = self.inv_sort();
        let lower = |i: usize, key: &str| text(&items[i][key]).to_lowercase();
        let price = |v: Option<f64>| v.unwrap_or(-1.0);
        match sort {
            "name" => out.sort_by_cached_key(|&i| lower(i, "name")),
            "game" => out.sort_by_cached_key(|&i| lower(i, "gameName")),
            "qty" => out.sort_by_key(|&i| number(&items[i]["count"])),
            "low" => out.sort_by(|&a, &b| price(self.lowest(&items[a])).total_cmp(&price(self.lowest(&items[b])))),
            "status" => out.sort_by_key(|&i| status(&items[i]).1),
            "steam" => out.sort_by_key(|&i| number(&items[i]["order"])),
            _ => out.sort_by(|&a, &b| price(self.worth(&items[a])).total_cmp(&price(self.worth(&items[b])))),
        }
        if !ascending && sort != "steam" {
            out.reverse();
        }
        if self.inv_grouped() {
            out.sort_by_cached_key(|&i| lower(i, "gameName"));
        }
        out
    }

    /// The marketable items the price button works on: what the filter shows.
    fn hashes(&self) -> Vec<String> {
        let items = self.inv_items();
        let mut seen = HashSet::new();
        let indexes: Vec<usize> = if self.inventory.shown.is_empty() { (0..items.len()).collect() } else { self.inventory.shown.clone() };
        indexes
            .into_iter()
            .filter_map(|i| items.get(i))
            .filter(|it| it["marketable"] == true)
            .map(|it| text(&it["marketHashName"]).to_owned())
            .filter(|h| !h.is_empty() && seen.insert(h.clone()))
            .collect()
    }

    /// Asks a channel and hands the reply back to the page.
    pub fn ask(
        &mut self,
        channel: &str,
        arg: Value,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Value, &mut Context<Self>) + 'static,
    ) {
        let asked = backend::call(&self.app, channel, arg);
        cx.spawn(async move |shell, cx| {
            let reply = match asked.await {
                Ok(Ok(reply)) => reply,
                Ok(Err(why)) => json!({ "ok": false, "error": why }),
                Err(why) => json!({ "ok": false, "error": why.to_string() }),
            };
            let _ = shell.update(cx, |shell, cx| {
                then(shell, reply, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_inventory(&mut self, cx: &mut Context<Self>) {
        let source = self.inv_source().to_owned();
        if self.inventory.loading {
            return;
        }
        self.inventory.loading = true;
        self.inventory.failed = None;
        let account = self.account_id();
        self.ask("engine:connect", Value::Null, cx, move |shell, connected, cx| {
            if connected["ok"] != true {
                shell.inventory_read(&source, &account, connected, cx);
                return;
            }
            let arg = match source.split_once(':') {
                Some((app, context)) if source != COMMUNITY => {
                    let name = shell.inventory.sources.iter().find(|s| s.0 == source).map(|s| s.1.clone());
                    json!({ "appid": app.parse::<u32>().unwrap_or(0), "contextId": context, "appName": name })
                }
                _ => Value::Null,
            };
            shell.ask("engine:inventory", arg, cx, move |shell, reply, cx| shell.inventory_read(&source, &account, reply, cx));
        });
        cx.notify();
    }

    fn inventory_read(&mut self, source: &str, account: &str, reply: Value, cx: &mut Context<Self>) {
        if self.account_id() != account {
            return;
        }
        self.inventory.loading = false;
        if reply["ok"] != true {
            self.inventory.failed = Some(reply["error"].as_str().unwrap_or("Envanter okunamadı.").to_owned());
            if let Some(id) = self.inventory.refreshing.take() {
                let why = self.dictionary.t("Envanter alınamadı. Envanter sekmesindeki hatayı kontrol et.");
                self.settled(id, &why, false, cx);
            }
            return;
        }
        let items = merge(reply["items"].as_array().map(Vec::as_slice).unwrap_or_default());
        if let Some(id) = self.inventory.refreshing.take() {
            let said = self.dictionary.t("Envanter Steam'den yeniden çekildi.");
            self.push_feed("Envanter", &said, "Başarılı", cx);
            let said = fill(self.dictionary.t("# çeşit öğe yüklendi."), &[items.len().to_string()]);
            self.settled(id, &said, true, cx);
        }
        self.inventory.kept.insert(source.to_owned(), Rc::new(items));
        self.inventory.incomplete = reply["incomplete"] == true;
        if self.inventory.incomplete {
            let why =
                self.dictionary.t("Envanterin yalnızca bir bölümü okunabildi (Steam istek sınırı). Birkaç dakika sonra yeniden dene.");
            self.toast(&why, false, cx);
        }
        self.inventory.shown.clear();
        self.load_sources(cx);
        // what is on disk shows at once, without a request to Steam
        let hashes = self.hashes();
        if hashes.is_empty() {
            return;
        }
        let cached = json!({ "hashNames": hashes, "cacheOnly": true });
        let community = source == COMMUNITY;
        self.ask("engine:pricesFor", cached.clone(), cx, move |shell, reply, cx| {
            shell.take_prices(&reply);
            let lacking = reply["lacking"].as_array().map_or(0, Vec::len);
            if community && lacking > 0 {
                shell.ask_fetch(cx);
            }
        });
        self.ask("engine:historyFor", cached, cx, |shell, reply, _| {
            for (hash, h) in reply["history"].as_object().into_iter().flatten() {
                if h.is_object() {
                    shell.inventory.history.insert(hash.clone(), h.clone());
                }
            }
        });
    }

    fn take_prices(&mut self, reply: &Value) {
        for (hash, price) in reply["prices"].as_object().into_iter().flatten() {
            self.inventory.prices.insert(hash.clone(), price.clone());
        }
    }

    // once per account: the games with items fill the choice next to the filters
    fn load_sources(&mut self, cx: &mut Context<Self>) {
        if self.inventory.asked_sources || self.cards.settings["featOtherGames"] == false {
            return;
        }
        self.inventory.asked_sources = true;
        self.ask("engine:inventorySources", Value::Null, cx, |shell, reply, _| {
            if reply["ok"] != true {
                shell.inventory.asked_sources = false;
                return;
            }
            for game in reply["list"].as_array().into_iter().flatten() {
                let contexts = game["contexts"].as_array().cloned().unwrap_or_default();
                for context in &contexts {
                    let id = context["id"].as_str().map_or_else(|| context["id"].to_string(), str::to_owned);
                    let mut label = text(&game["name"]).to_owned();
                    if contexts.len() > 1 && !text(&context["name"]).is_empty() {
                        label = format!("{label} · {}", text(&context["name"]));
                    }
                    if number(&context["assetCount"]) > 0 {
                        label = format!("{label} ({})", number(&context["assetCount"]));
                    }
                    shell.inventory.sources.push((format!("{}:{id}", game["appid"]), label));
                }
            }
        });
    }

    fn switch_source(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.sale.job.as_ref().is_some_and(|j| !j.done) {
            let why = self.dictionary.t("Önceki satış işlemi sürüyor.");
            self.toast(&why, false, cx);
            return;
        }
        let inv = &mut self.inventory;
        inv.source = id;
        inv.selected.clear();
        inv.anchor = None;
        inv.detail = None;
        inv.failed = None;
        inv.loading = false;
        inv.shown.clear();
        inv.view = View { grid: inv.view.grid, ..Default::default() };
        self.inventory_inputs.search.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    /// The items on screen changed on Steam (sold, unpacked, a listing taken back): read again.
    pub fn reload_inventory(&mut self, cx: &mut Context<Self>) {
        self.inventory.kept.clear();
        self.inventory.selected.clear();
        self.inventory.detail = None;
        self.inventory.shown.clear();
        self.load_inventory(cx);
    }

    /// "Refresh inventory" of the Overview: read again without leaving the page.
    pub fn refresh_inventory(&mut self, cx: &mut Context<Self>) {
        if self.inventory.refreshing.is_some() {
            return;
        }
        let waiting = self.dictionary.t("Envanter yenileniyor…");
        self.inventory.refreshing = Some(self.busy(&waiting, cx));
        self.inventory.source.clear();
        self.inventory.loading = false;
        self.reload_inventory(cx);
    }

    /// "Refresh market": the prices are fetched again, not the items.
    pub fn refresh_market(&mut self, cx: &mut Context<Self>) {
        if self.inventory.fetching || self.inventory.average.is_some() {
            return;
        }
        self.inventory.source.clear();
        self.inventory.shown.clear();
        if self.inv_items().is_empty() {
            let why = self.dictionary.t("Önce envanteri yükle.");
            self.toast(&why, false, cx);
            return;
        }
        self.ask("settings:clearPriceCache", Value::Null, cx, |shell, _, cx| {
            shell.inventory.prices.clear();
            shell.fetch_prices(cx);
            let said = shell.dictionary.t("Pazar fiyatları yeniden çekiliyor.");
            shell.push_feed("Pazar", &said, "Çalışıyor", cx);
            let said = shell.dictionary.t("Fiyatlar çekiliyor; ilerlemeyi Envanter sekmesinden izleyebilirsin.");
            shell.toast(&said, true, cx);
        });
    }

    fn ask_fetch(&mut self, cx: &mut Context<Self>) {
        if self.inventory.asked_prices || self.page != Page::Inventory || self.confirm.is_some() {
            return;
        }
        let all = self.hashes();
        let lacking = all.iter().filter(|h| !self.inventory.prices.contains_key(*h)).count();
        if lacking == 0 {
            return;
        }
        self.inventory.asked_prices = true;
        let tr = |s: &str| self.dictionary.t(s);
        let mut lines = Vec::new();
        if lacking < all.len() {
            lines.push(fill(
                tr("Toplam # öğenin # tanesinin fiyatı önbellekte."),
                &[all.len().to_string(), (all.len() - lacking).to_string()],
            ));
            lines.push(fill(tr("Kalan # öğe için Steam pazar fiyatı çekilecek."), &[lacking.to_string()]));
        } else {
            lines.push(fill(tr("Envanterindeki # farklı öğe için Steam pazar fiyatı çekilecek."), &[all.len().to_string()]));
        }
        let title = tr("Fiyatlar hemen getirilsin mi?");
        self.confirm = Some(Confirm { tag: "Pazar Fiyatları", danger: false, title, body: lines.join("\n"), ask: Some(Ask::FetchPrices) });
        cx.notify();
    }

    pub fn fetch_prices(&mut self, cx: &mut Context<Self>) {
        if self.inventory.average.is_some() {
            self.tell("engine:historyCancel", Value::Null, cx);
            return;
        }
        if self.inventory.fetching {
            return;
        }
        let hashes = self.hashes();
        if hashes.is_empty() {
            let why = self.dictionary.t("Bu filtrede satılabilir öğe yok.");
            self.toast(&why, false, cx);
            return;
        }
        self.inventory.fetching = true;
        self.ask("engine:pricesFor", json!(hashes), cx, |shell, reply, cx| {
            shell.take_prices(&reply);
            if reply["ok"] != true {
                shell.inventory.fetching = false;
                let why = shell.dictionary.t(text(&reply["error"]));
                shell.toast(&why, false, cx);
            } else if number(&reply["queued"]) == 0 {
                shell.inventory.fetching = false;
                shell.fetch_averages(cx);
            }
        });
        cx.notify();
    }

    // the averages need one request per item; they follow the list prices
    fn fetch_averages(&mut self, cx: &mut Context<Self>) {
        let lacking: Vec<String> = self.hashes().into_iter().filter(|h| !self.inventory.history.contains_key(h)).collect();
        if self.inventory.average.is_some() || lacking.is_empty() {
            return;
        }
        self.inventory.average = Some((0, lacking.len() as u64));
        self.ask("engine:historyFor", json!(lacking), cx, |shell, reply, cx| {
            if reply["ok"] != true {
                shell.inventory.average = None;
                let why = shell.dictionary.t(text(&reply["error"]));
                shell.toast(&why, false, cx);
            }
        });
    }

    /// The events of the price queue.
    pub fn heard_market(&mut self, channel: &str, data: &Value, cx: &mut Context<Self>) {
        match channel {
            "price:one" => {
                let hash = text(&data["hashName"]).to_owned();
                self.price_dropped(&hash, &data["price"], cx);
                self.inventory.prices.insert(hash, data["price"].clone());
            }
            "price:progress" => {
                let remaining = number(&data["remaining"]);
                self.inventory.progress = if remaining == 0 {
                    money::clock(now_ms(), self.cards.settings["timeFormat"].as_str() == Some("12"))
                } else {
                    let mut out = fill(self.dictionary.t("# kaldı"), &[remaining.to_string()]);
                    if data["cooldown"] == true {
                        out = format!("{out} · {}", self.dictionary.t("Steam sınırı"));
                    }
                    out
                };
                if remaining == 0 && std::mem::take(&mut self.inventory.fetching) {
                    self.fetch_averages(cx);
                }
            }
            "history:one" => {
                if data["history"].is_object() {
                    self.inventory.history.insert(text(&data["hashName"]).to_owned(), data["history"].clone());
                }
            }
            "history:progress" => {
                if data["isFinished"] == true {
                    if let Some((done, _)) = self.inventory.average.take() {
                        let key = if data["abandon"] == true {
                            "İptal edildi · # öğe alındı."
                        } else {
                            "# öğenin ortalaması güncellendi."
                        };
                        let said = fill(self.dictionary.t(key), &[done.to_string()]);
                        self.toast(&said, true, cx);
                    }
                } else if let Some(average) = &mut self.inventory.average {
                    *average = (number(&data["doneOnes"]), number(&data["totalSum"]).max(average.1));
                }
            }
            _ => return,
        }
        cx.notify();
    }

    fn ensure_details(&mut self, hash: &str, cx: &mut Context<Self>) {
        if !self.inventory.history.contains_key(hash) && self.inventory.asking_history.insert(hash.to_owned()) {
            let hash = hash.to_owned();
            self.ask("engine:priceHistory", json!(hash), cx, move |shell, reply, _| {
                shell.inventory.asking_history.remove(&hash);
                let found = &reply["history"];
                let usable = reply["ok"] == true && found.is_object() && found["rateLimited"] != true;
                shell.inventory.history.insert(hash, if usable { found.clone() } else { Value::Null });
            });
        }
        if !self.inventory.orders.contains_key(hash) && self.inventory.asking_orders.insert(hash.to_owned()) {
            let hash = hash.to_owned();
            self.ask("engine:itemOrders", json!(hash), cx, move |shell, reply, _| {
                shell.inventory.asking_orders.remove(&hash);
                let orders = &reply["orders"];
                let failed = |why: &str| json!({ "failed": why });
                let kept = if reply["ok"] != true {
                    failed(reply["error"].as_str().unwrap_or("Uygulama içi iletişim hatası"))
                } else if orders.is_null() {
                    failed("Steam boş yanıt döndürdü")
                } else if orders["noCurrency"] == true {
                    failed("hesabın pazar para birimi henüz okunmadı")
                } else if orders["error"].is_string() || orders["rateLimited"] == true {
                    failed(orders["error"].as_str().unwrap_or("Steam istek sınırı"))
                } else {
                    orders.clone()
                };
                shell.inventory.orders.insert(hash, kept);
            });
        }
    }

    fn open_detail(&mut self, key: String, cx: &mut Context<Self>) {
        let items = self.inv_items();
        if let Some(it) = items.iter().find(|i| i["dedupKey"] == key.as_str())
            && it["marketable"] == true
        {
            let hash = text(&it["marketHashName"]).to_owned();
            if !hash.is_empty() {
                self.ensure_details(&hash, cx);
            }
        }
        self.inventory.detail = Some(key);
        cx.notify();
    }

    fn toggle_item(&mut self, key: String, range: bool, cx: &mut Context<Self>) {
        let items = self.inv_items();
        let keys: Vec<&str> = self.inventory.shown.iter().filter_map(|&i| items.get(i)).map(|i| text(&i["dedupKey"])).collect();
        let on = !self.inventory.selected.contains(&key);
        let ends = self
            .inventory
            .anchor
            .as_deref()
            .filter(|_| range)
            .and_then(|a| Some((keys.iter().position(|k| *k == a)?, keys.iter().position(|k| *k == key)?)));
        // Shift: every row between the last one and this one gets the same state
        let touched: Vec<String> = match ends {
            Some((a, b)) => keys[a.min(b)..=a.max(b)].iter().map(|k| (*k).to_owned()).collect(),
            None => vec![key.clone()],
        };
        for k in touched {
            if on {
                self.inventory.selected.insert(k);
            } else {
                self.inventory.selected.remove(&k);
            }
        }
        self.inventory.anchor = Some(key);
        self.wanted_fees(cx);
        cx.notify();
    }

    fn clicked(&mut self, key: String, event: &ClickEvent, cx: &mut Context<Self>) {
        if event.modifiers().shift {
            self.toggle_item(key, true, cx);
            return;
        }
        self.open_detail(key.clone(), cx);
        if event.click_count() != 2 {
            return;
        }
        let items = self.inv_items();
        let Some(it) = items.iter().find(|i| i["dedupKey"] == key.as_str()) else { return };
        match self.cards.settings["dblAction"].as_str().unwrap_or("open") {
            "sell" | "now" => self.sell(vec![it.clone()], cx),
            "copy" => cx.write_to_clipboard(ClipboardItem::new_string(text(&it["name"]).to_owned())),
            "detail" => {}
            _ => {
                let app = it["invApp"].as_u64().unwrap_or(753);
                let name = it["hashName"].as_str().unwrap_or_else(|| text(&it["marketHashName"]));
                let mut url = format!("https://steamcommunity.com/market/listings/{app}/");
                for b in name.bytes() {
                    match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => url.push(b as char),
                        _ => url.push_str(&format!("%{b:02X}")),
                    }
                }
                cx.open_url(&url);
            }
        }
    }

    pub fn selected_items(&self) -> Vec<Value> {
        self.inv_items().iter().filter(|i| self.inventory.selected.contains(text(&i["dedupKey"]))).cloned().collect()
    }

    fn ask_unpack(&mut self, item: &Value, cx: &mut Context<Self>) {
        let asset = item["assetIds"][0].clone();
        let tr = |s: &str| self.dictionary.t(s);
        let title = tr("Booster paketi açılsın mı?");
        let body = tr("Paket kalıcı olarak açılır, içinden çıkan kartlar envanterine eklenir. Bu işlem geri alınamaz.");
        let arg = json!({ "assetId": asset, "appid": item["appid"] });
        self.confirm = Some(Confirm {
            tag: "Booster Paketi",
            danger: false,
            title,
            body,
            ask: Some(Ask::Unpack(arg, text(&item["name"]).to_owned())),
        });
        cx.notify();
    }

    pub fn unpack(&mut self, arg: Value, name: String, cx: &mut Context<Self>) {
        let waiting = self.dictionary.t("Booster paketi açılıyor…");
        let id = self.busy(&waiting, cx);
        self.ask("engine:unpackBooster", arg, cx, move |shell, reply, cx| {
            if reply["ok"] != true {
                let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Booster paketi açılamadı."));
                shell.settled(id, &why, false, cx);
                return;
            }
            let cards: Vec<String> = reply["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| if c["foil"] == true { format!("{} (Foil)", text(&c["name"])) } else { text(&c["name"]).to_owned() })
                .collect();
            let said = fill(shell.dictionary.t("Çıkan kartlar: #"), &[if cards.is_empty() { "-".into() } else { cards.join(", ") }]);
            shell.settled(id, &said, true, cx);
            shell.push_feed("Booster Paketi", &name, "Başarılı", cx);
            shell.reload_inventory(cx);
        });
    }

    /// The rows as filtered, with the prices already fetched, into a file the user picks. Column names stay English.
    fn export_csv(&mut self, cx: &mut Context<Self>) {
        let items = self.inv_items();
        if self.inventory.shown.is_empty() {
            let why = self.dictionary.t("Dışa aktarılacak eşya yok.");
            self.toast(&why, false, cx);
            return;
        }
        let header =
            ["Name", "Game", "Type", "Quantity", "Marketable", "Tradable", "Lowest price", "Median price", "Unit value", "Total value"];
        let mut rows = vec![json!(header)];
        let yes = |v: &Value| if *v == true { "yes" } else { "no" };
        for it in self.inventory.shown.iter().filter_map(|&i| items.get(i)) {
            let price = self.inventory.prices.get(text(&it["marketHashName"]));
            let unit = price.and_then(|p| p["medianValue"].as_f64().or_else(|| p["lowestValue"].as_f64()));
            let count = number(&it["count"]);
            rows.push(json!([
                it["name"],
                it["gameName"],
                it["typeText"].as_str().unwrap_or_else(|| text(&it["type"])),
                count,
                yes(&it["marketable"]),
                yes(&it["tradable"]),
                price.map(|p| p["lowest"].clone()),
                price.map(|p| p["median"].clone()),
                unit,
                unit.map(|u| (u * count as f64 * 100.0).round() / 100.0),
            ]));
        }
        let stamp = chrono::Local::now().format("%Y-%m-%d");
        let folder = std::env::var_os("USERPROFILE").map(|h| std::path::PathBuf::from(h).join("Documents")).unwrap_or_default();
        let asked = cx.prompt_for_new_path(&folder, Some(&format!("steamedge-inventory-{stamp}.csv")));
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(file))) = asked.await else { return };
            // the BOM makes Excel read the text as UTF-8
            let written = std::fs::write(&file, format!("\u{feff}{}", crate::market::to_csv(&rows)));
            let _ = shell.update(cx, |shell, cx| {
                match written {
                    Ok(()) => {
                        let said = fill(shell.dictionary.t("# satır dışa aktarıldı."), &[(rows.len() - 1).to_string()]);
                        shell.toast(&said, true, cx);
                    }
                    Err(why) => shell.toast(&why.to_string(), false, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn inventory_page(&mut self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        let source = self.inv_source().to_owned();
        if !self.inventory.kept.contains_key(&source) && !self.inventory.loading && self.inventory.failed.is_none() {
            self.load_inventory(cx);
        }
        let t = self.theme;
        let items = self.inv_items();
        let query = self.inventory_inputs.search.read(cx).value();
        self.inventory.shown = self.arrange(&items, query.trim());
        let head = self.inv_head(room, &items, window, cx).flex_shrink_0();
        let handle = self.selects.handle("inventory");
        let inside = if room.stacked() {
            // the item panel follows below a list with a height of its own
            let list = self.inv_list(&items, room, room.page, cx).h(px((room.h * 0.56).max(340.0)));
            let detail = self.inv_detail(cx).bg(t.bar).border_t_1().border_color(t.line);
            div().flex().flex_col().child(head).child(list.flex_shrink_0()).child(detail.flex_shrink_0())
        } else {
            let column = room.column(320.0);
            let detail = kit::scroll("inv-detail", &self.selects.handle("inv-detail"), self.inv_detail(cx)).flex_1();
            div().flex().flex_col().child(head).child(
                div()
                    .flex_grow(1.0)
                    .flex_shrink(0.0)
                    .flex_basis(px(300.0))
                    .max_h(px((room.h * 2.0).max(300.0)))
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .child(self.inv_list(&items, room, room.page - column, cx).flex_1().min_w_0().h_full())
                            .child(kit::side_column(t, column).h_full().child(detail)),
                    ),
            )
        };
        div().flex().flex_col().child(kit::scroll("inventory", &handle, inside).flex_1()).child(self.inv_bar(cx).flex_shrink_0())
    }

    /// The title, the figures, the two buttons and the filters.
    fn inv_head(&self, room: Room, items: &[Value], window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let (mut total, mut sellable, mut tradable, mut value) = (0, 0, 0, 0.0);
        for it in items {
            let count = number(&it["count"]);
            total += count;
            if it["marketable"] == true {
                sellable += count;
                value += self.worth(it).unwrap_or(0.0) * count as f64;
            }
            if it["tradable"] == true {
                tradable += count;
            }
        }
        let read = self.inventory.kept.contains_key(self.inv_source());
        let or_dash = |v: String| if read { v } else { "-".into() };
        let figures = div()
            .ml_auto()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(26.0))
            .gap_y(px(12.0))
            .child(self.ach_figure("Toplam Öğe", or_dash(total.to_string()), t.title))
            .child(self.ach_figure("Satılabilir", or_dash(sellable.to_string()), t.ok))
            .child(self.ach_figure("Takaslanabilir", or_dash(tradable.to_string()), t.info))
            .child(self.ach_figure("Envanter Değeri", or_dash(self.money(value)), t.accent));
        let threshold = self.cards.settings["invLowValue"].as_f64().unwrap_or(0.0);
        let faded = self.inventory.shown.iter().filter(|&&i| self.is_low(&items[i], threshold)).count();
        let note = (threshold > 0.0 && faded > 0).then(|| {
            div()
                .id("inv-threshold")
                .flex()
                .items_center()
                .gap(px(7.0))
                .text_size(px(12.0))
                .text_color(t.muted)
                .child(kit::dot(6.0, t.off))
                .child(fill(tr("Soluk satırlar: # altındaki # öğe"), &[self.money(threshold), faded.to_string()]))
                .tooltip(self.tip("Ayarlar > Envanter > Düşük değer eşiğinden değiştirilir."))
        });
        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .when(self.cards.settings["featListings"] != false, |d| {
                d.child(
                    kit::plain(t, "inv-listings", tr("İlanlarım"))
                        .font_weight(FontWeight::BOLD)
                        .on_click(cx.listener(|s, _, _, cx| s.open_listings(cx))),
                )
            })
            .when(self.cards.settings["featCsv"] != false, |d| {
                d.child(
                    kit::plain(t, "inv-csv", tr("CSV Aktar"))
                        .font_weight(FontWeight::BOLD)
                        .on_click(cx.listener(|s, _, _, cx| s.export_csv(cx))),
                )
            })
            .children(note);
        kit::pad(div(), room.head())
            .flex()
            .flex_col()
            .gap(px(room.gap(14.0)))
            .bg(t.bar)
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .justify_between()
                    .gap(px(24.0))
                    .child(kit::title(t, room, &tr("Birleşik Envanter"), tr("Envanter & Pazar")))
                    .child(figures)
                    .child(buttons),
            )
            .child(self.inv_filters(items, window, cx))
    }

    fn inv_filters(&self, items: &[Value], window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let v = &self.inventory.view;
        let look = Look::open(t);
        let community = self.inv_source() == COMMUNITY;
        let words = |list: &[(&str, &str)]| list.iter().map(|(id, text)| ((*id).to_owned(), tr(text))).collect::<Vec<_>>();
        let mut out = div().flex().flex_wrap().items_center().gap(px(8.0));
        if !self.inventory.sources.is_empty() && self.cards.settings["featOtherGames"] != false {
            let all = std::iter::once((COMMUNITY.to_owned(), tr("Steam (kartlar, arka planlar, ifadeler)")))
                .chain(self.inventory.sources.iter().cloned())
                .collect();
            let source = self.inv_source().to_owned();
            out = out.child(
                self.select("inv-source", look, &source, all, cx, |s, id, window, cx| s.switch_source(id, window, cx)).min_w(px(210.0)),
            );
        }
        if community {
            let mut games: Vec<&str> = items.iter().map(|i| text(&i["gameName"])).filter(|g| !g.is_empty()).collect();
            games.sort_by_key(|g| g.to_lowercase());
            games.dedup();
            let games = std::iter::once((String::new(), tr("Tüm oyunlar")))
                .chain(games.into_iter().map(|g| (g.to_owned(), g.to_owned())))
                .collect();
            out = out.child(
                self.select("inv-game", look, &v.game, games, cx, |s, game, _, cx| {
                    s.inventory.view.game = game;
                    cx.notify();
                })
                .min_w(px(230.0)),
            );
        }
        out = out.child(div().flex_grow(1.0).flex_shrink(1.0).flex_basis(px(180.0)).min_w(px(150.0)).child(kit::search_field(
            t,
            &self.inventory_inputs.search,
            window,
            cx,
        )));
        if community {
            out = out.child(
                self.select("inv-kind", look, v.kind, words(&TYPES), cx, |s, id, _, cx| {
                    s.inventory.view.kind = TYPES.iter().find(|(key, _)| *key == id).map_or("", |(key, _)| key);
                    cx.notify();
                })
                .min_w(px(132.0)),
            );
        }
        let symbol = money::symbol(self.cards.settings["accountCurrency"].as_str());
        let prices = std::iter::once((String::new(), tr("Tüm fiyatlar")))
            .chain(PRICES.into_iter().map(|(id, from, to)| {
                let label = if to.is_finite() {
                    format!("{symbol}{from} - {symbol}{to}")
                } else {
                    fill(tr("# ve üzeri"), &[format!("{symbol}{from}")])
                };
                (id.to_owned(), label)
            }))
            .collect();
        out = out
            .child(
                self.select("inv-state", look, self.inv_state_filter(), words(&STATES), cx, |s, id, _, cx| {
                    s.inventory.view.state = STATES.iter().find(|(key, _)| *key == id).map(|(key, _)| *key);
                    cx.notify();
                })
                .min_w(px(120.0)),
            )
            .child(
                self.select("inv-price", look, v.price, prices, cx, |s, id, _, cx| {
                    s.inventory.view.price = PRICES.iter().find(|p| p.0 == id).map_or("", |p| p.0);
                    cx.notify();
                })
                .min_w(px(130.0)),
            );
        let view = |id: &'static str, grid: bool, cx: &mut Context<Self>| {
            let on = v.grid == grid;
            kit::segment_icon(t, id, if grid { "grid.svg" } else { "list.svg" }, on).on_click(cx.listener(move |s, _, _, cx| {
                s.inventory.view.grid = grid;
                cx.notify();
            }))
        };
        out = out.child(kit::segments(t).flex_shrink_0().child(view("inv-list", false, cx)).child(view("inv-grid", true, cx)));
        if community {
            let on = self.inv_grouped();
            let color = if on { t.button_text } else { t.muted };
            out = out.child(
                kit::small(t, "inv-group", "")
                    .h(px(36.0))
                    .px(px(14.0))
                    .gap(px(0.0))
                    .when(on, |d| d.bg(t.button).border_color(t.brand_line))
                    .text_color(color)
                    .child(svg().path("group.svg").size(px(14.0)).mr(px(7.0)).text_color(color))
                    .child(kit::caps(tr("Grupla"), 0.1))
                    .tooltip(self.tip("Oyuna göre grupla"))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.inventory.view.group = Some(!on);
                        cx.notify();
                    })),
            );
        }
        out.child(kit::small(t, "inv-reset", tr("Sıfırla")).h(px(36.0)).px(px(14.0)).on_click(cx.listener(|s, _, window, cx| {
            s.inventory.view = View { state: Some(""), group: Some(false), grid: s.inventory.view.grid, ..Default::default() };
            s.inventory_inputs.search.update(cx, |input, cx| input.set_value("", window, cx));
            cx.notify();
        })))
    }

    /// The heading, the line with the count and the prices, and the rows. `width` is that of the column.
    fn inv_list(&self, items: &Rc<Vec<Value>>, room: Room, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let shown = &self.inventory.shown;
        let game_column = width > 700.0;
        let hashes = self.hashes();
        let done = hashes.iter().filter(|h| self.inventory.prices.contains_key(*h)).count();
        let total = hashes.len();
        let (label, color) = if let Some((d, n)) = self.inventory.average {
            (fill(tr("İptal Et · # / #"), &[d.to_string(), n.to_string()]), t.warn)
        } else if self.inventory.fetching {
            (fill(tr("Getiriliyor # / #"), &[done.to_string(), total.to_string()]), t.warn)
        } else if total > 0 && done >= total && hashes.iter().all(|h| self.inventory.history.contains_key(h)) {
            (fill(tr("Fiyatlar Güncel · #"), &[total.to_string()]), t.ok)
        } else {
            (fill(tr("Fiyatları Getir · #"), &[total.to_string()]), t.info)
        };
        let legend = |text: &str, color: Rgba| {
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(kit::dot(6.0, color))
                .child(kit::caps(tr(text), 0.08))
        };
        let read = self.inventory.kept.contains_key(self.inv_source());
        let count = if read { fill(tr("# / # öğe"), &[shown.len().to_string(), items.len().to_string()]) } else { "-".into() };
        let progress = if self.inventory.progress.is_empty() { "-" } else { &self.inventory.progress };
        let tools = div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_x(px(12.0))
            .gap_y(px(6.0))
            .pt(px(8.0))
            .pr(px(22.0))
            .pb(px(8.0))
            .pl(px(44.0))
            .border_b_1()
            .border_color(t.line)
            .text_color(t.off)
            .child(
                div().flex().flex_wrap().items_center().gap(px(14.0)).child(div().font_family(MONO).text_size(px(11.0)).child(count)).when(
                    width > 760.0,
                    |d| {
                        d.child(div().w(gpui::px(1.0)).h(px(11.0)).bg(t.line_strong))
                            .child(legend("Satılabilir", t.ok))
                            .child(legend("Takas", t.info))
                            .child(legend("Satılamaz", t.danger))
                    },
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().font_family(MONO).text_size(px(11.0)).child(format!("{} {progress}", tr("Fiyatlar ·"))))
                    .child(kit::outlined(t, "inv-fetch", label, color).on_click(cx.listener(|s, _, _, cx| s.fetch_prices(cx)))),
            );
        let out = div().flex().flex_col().child(self.inv_columns(room, game_column, width <= 700.0, cx)).child(tools);
        let note = |message: String, color: Rgba| div().p(px(20.0)).text_size(px(12.0)).text_color(color).child(message);
        if let Some(why) = &self.inventory.failed {
            return out.child(note(tr(why), t.bad)).child(
                div()
                    .px(px(20.0))
                    .flex()
                    .child(kit::small(t, "inv-retry", tr("Tekrar Dene")).on_click(cx.listener(|s, _, _, cx| s.load_inventory(cx)))),
            );
        }
        if self.inventory.loading && items.is_empty() {
            return out.child(note(tr("Steam'e bağlanılıyor..."), t.muted));
        }
        let out = out.when(self.inventory.incomplete, |d| {
            d.child(
                note(tr("Envanterin yalnızca bir bölümü okunabildi (Steam istek sınırı). Birkaç dakika sonra yeniden dene."), t.warn)
                    .py(px(8.0))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(t.line),
            )
        });
        if shown.is_empty() {
            return out.child(
                kit::empty(t, tr("Filtrelere uyan öğe yok"), tr("Fiyat aralığını genişlet ya da filtreleri sıfırla."))
                    .border_0()
                    .bg(gpui::transparent_black()),
            );
        }
        let handle = self.selects.handle("inv-rows");
        // the room of the scroll bar is always kept
        let gutter = if kit::scrolls(&handle) { 0.0 } else { 12.0 };
        let mut rows = div().flex().flex_col();
        if self.inventory.view.grid {
            let inner = width - 66.0 - 12.0 / kit::zoom();
            let columns = (((inner + 12.0) / 162.0) as usize).max(1);
            let side = (inner - 12.0 * (columns - 1) as f32) / columns as f32;
            let tall = side + 82.0;
            let (range, before, after) = kit::on_screen(&handle, 16.0, shown.len().div_ceil(columns), tall, room.h);
            rows = rows.pt(px(16.0)).pb(px(4.0)).pl(px(44.0)).pr(px(22.0)).child(div().flex_shrink_0().h(px(before)));
            for row in range {
                let mut line = div().flex_shrink_0().h(px(tall)).pb(px(12.0)).flex().gap(px(12.0));
                for &i in shown.iter().skip(row * columns).take(columns) {
                    line = line.child(self.inv_card(i, &items[i], side, cx));
                }
                rows = rows.child(line);
            }
            rows = rows.child(div().flex_shrink_0().h(px(after)));
        } else {
            let (range, before, after) = kit::on_screen(&handle, 0.0, shown.len(), ROW_H, room.h);
            rows = rows.child(div().flex_shrink_0().h(px(before)));
            for row in range {
                rows = rows.child(self.inv_row(row, items, room, game_column, cx));
            }
            rows = rows.child(div().flex_shrink_0().h(px(after)));
        }
        out.child(kit::scroll("inv-rows", &handle, rows).flex_1().pr(gpui::px(gutter)).when(gutter == 0.0, |d| d.pr(gpui::px(12.0))))
    }

    fn is_low(&self, item: &Value, threshold: f64) -> bool {
        threshold > 0.0 && self.worth(item).is_some_and(|v| v < threshold)
    }

    /// The heading of the list: tick all and sort by a column.
    fn inv_columns(&self, room: Room, game_column: bool, tight: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let items = self.inv_items();
        let keys: Vec<String> = self.inventory.shown.iter().map(|&i| text(&items[i]["dedupKey"]).to_owned()).collect();
        let some = keys.iter().any(|k| self.inventory.selected.contains(k));
        let all = some && keys.iter().all(|k| self.inventory.selected.contains(k));
        let (sort, ascending) = self.inv_sort();
        let sort = sort.to_owned();
        let cell = |id: &'static str, key: &'static str, label: &str| {
            // the order the list opens with has no arrow
            let arrow = (sort == key && !label.is_empty() && !(key == "value" && self.inventory.view.sort.is_empty()))
                .then(|| div().text_color(t.title).child(if ascending { "▲" } else { "▼" }));
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .when(!label.is_empty(), |d| d.child(kit::caps(tr(label), if tight { 0.02 } else { 0.1 })))
                .children(arrow)
                .on_click(cx.listener(move |s, _, _, cx| {
                    let (current, ascending) = s.inv_sort();
                    let next = if current == key { !ascending } else { key == "name" || key == "game" };
                    s.inventory.view.sort = key;
                    s.inventory.view.ascending = next;
                    cx.notify();
                }))
        };
        let middle = |id, key, label, width: f32| {
            cell(id, key, label).w(px(width)).h(px(16.0)).flex_shrink_0().justify_center().border_l_1().border_color(t.line)
        };
        let [right, left] = room.strip();
        let (few, wide) = if game_column { (76.0, 104.0) } else { (70.0, 96.0) };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(34.0))
            .pr(px(right))
            .pl(px(left))
            .border_b_1()
            .border_color(t.line)
            .text_size(px(11.0))
            .font_weight(FontWeight::BOLD)
            .text_color(t.off)
            .child(div().w(px(34.0)).flex_shrink_0().child(
                self.tick_box("inv-all".into(), all).when(some, |d| d.border_color(t.brand_line)).on_click(cx.listener(
                    move |s, _, _, cx| {
                        for k in &keys {
                            if all {
                                s.inventory.selected.remove(k);
                            } else {
                                s.inventory.selected.insert(k.clone());
                            }
                        }
                        s.wanted_fees(cx);
                        cx.notify();
                    },
                )),
            ))
            .child(
                cell("sort-status", "status", "")
                    .w(px(14.0))
                    .h_full()
                    .flex_shrink_0()
                    .child(kit::dot(7.0, t.off))
                    .tooltip(self.tip("Duruma göre sırala")),
            )
            .child(div().w(px(44.0)).flex_shrink_0())
            .child(name_cell(game_column).child(cell("sort-name", "name", "Eşya")))
            .when(game_column, |d| d.child(game_cell().border_l_1().border_color(t.line).child(cell("sort-game", "game", "Oyun"))))
            .child(middle("sort-qty", "qty", "Adet", few))
            .child(middle("sort-low", "low", "En Düşük", wide))
            .child(middle("sort-med", "value", "Ortalama", wide))
    }

    fn tick_box(&self, id: gpui::ElementId, on: bool) -> gpui::Stateful<Div> {
        let t = self.theme;
        div()
            .id(id)
            .size(px(16.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if on { t.accent } else { t.line_strong })
            .when(on, |d| d.bg(t.accent).child(svg().path("check.svg").size(px(10.0)).text_color(t.button_text)))
            .cursor_pointer()
    }

    fn item_parts(&self, at: usize, item: &Value, cx: &mut Context<Self>) -> (gpui::Stateful<Div>, Rgba, &'static str) {
        let key = text(&item["dedupKey"]).to_owned();
        let on = self.inventory.selected.contains(&key);
        let check = self.tick_box(("inv-check", at).into(), on).on_click(cx.listener(move |s, event: &ClickEvent, _, cx| {
            cx.stop_propagation();
            s.toggle_item(key.clone(), event.modifiers().shift, cx);
        }));
        let t = self.theme;
        let (label, rank) = status(item);
        (check, [t.danger, t.info, t.ok][rank as usize], label)
    }

    fn inv_row(&self, row: usize, items: &[Value], room: Room, game_column: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let at = self.inventory.shown.get(row).copied().unwrap_or(0);
        let it = items.get(at).cloned().unwrap_or_default();
        let (check, color, label) = self.item_parts(at, &it, cx);
        let key = text(&it["dedupKey"]).to_owned();
        let known = self.inventory.prices.contains_key(text(&it["marketHashName"]));
        let shown = |v: Option<f64>| match v {
            Some(v) => self.money(v),
            None if known || it["marketable"] != true => "-".into(),
            None => "…".into(),
        };
        let drop = self.drop_of(&it);
        let mono = |w: f32, value: String, color: Rgba| {
            div()
                .w(px(w))
                .flex_shrink_0()
                .text_center()
                .font_family(MONO)
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(value)
        };
        let low = shown(self.lowest(&it));
        let threshold = self.cards.settings["invLowValue"].as_f64().unwrap_or(0.0);
        let [right, left] = room.strip();
        let (few, wide) = if game_column { (76.0, 104.0) } else { (70.0, 96.0) };
        div()
            .id(("inv-row", at))
            .w_full()
            .h(px(ROW_H))
            .flex()
            .flex_shrink_0()
            .items_center()
            .pr(px(right))
            .pl(px(left))
            .border_b_1()
            .border_color(t.hover)
            .when(self.inventory.selected.contains(&key), |d| d.bg(t.hover))
            .when(self.is_low(&it, threshold), |d| d.opacity(0.55))
            .cursor_pointer()
            .hover(move |s| s.bg(t.hover))
            .child(div().w(px(34.0)).flex_shrink_0().child(check))
            .child(div().id(("inv-state", at)).w(px(14.0)).flex_shrink_0().child(kit::dot(7.0, color)).tooltip(self.tip(label)))
            .child(
                div().w(px(44.0)).flex_shrink_0().child(
                    kit::striped(t, 12.0)
                        .size(px(32.0))
                        .child(images::picture(vec![text(&it["iconUrl"]).to_owned()]).size_full().rounded(px(11.0))),
                ),
            )
            .child(
                name_cell(game_column)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pr(px(12.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.title)
                            .child(text(&it["name"]).to_owned()),
                    )
                    .when(foil(&it), |d| d.child(kit::badge("Foil", t.title).px(px(7.0)).border_color(t.accent))),
            )
            .when(game_column, |d| {
                let game = text(&it["gameName"]);
                d.child(game_cell().pr(px(12.0)).truncate().text_size(px(12.0)).text_color(t.muted).child(if game.is_empty() {
                    "-".to_owned()
                } else {
                    game.to_owned()
                }))
            })
            .child(mono(few, number(&it["count"]).to_string(), t.title))
            .child(mono(wide, if drop.is_some() { format!("▼ {low}") } else { low }, if drop.is_some() { t.bad } else { t.title }))
            .child(mono(wide, shown(self.median_shown(&it)), t.title))
            .on_click(cx.listener(move |s, event: &ClickEvent, _, cx| s.clicked(key.clone(), event, cx)))
    }

    fn inv_card(&self, at: usize, item: &Value, side: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let (check, color, label) = self.item_parts(at, item, cx);
        let key = text(&item["dedupKey"]).to_owned();
        let on = self.inventory.selected.contains(&key);
        let price = self.median_shown(item).map_or_else(|| "-".into(), |v| self.money(v));
        div()
            .id(("inv-card", at))
            .w(px(side))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(10.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(if on { t.accent } else { t.line_strong })
            .bg(t.boxed)
            .cursor_pointer()
            .hover(move |s| s.border_color(t.brand_line))
            .child(
                kit::striped(t, 12.0)
                    .size(px(side - 22.0))
                    .flex_shrink_0()
                    .border_color(t.line)
                    .child(images::picture(vec![text(&item["iconUrl"]).to_owned()]).size_full().object_fit(gpui::ObjectFit::Contain))
                    .child(div().absolute().top(px(6.0)).left(px(6.0)).child(check.when(!on, |d| d.bg(t.bar))))
                    .when(foil(item), |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(6.0))
                                .right(px(6.0))
                                .child(kit::badge("Foil", t.title).px(px(6.0)).bg(t.bar).border_color(t.accent)),
                        )
                    }),
            )
            .child(
                div()
                    .h(px(16.0))
                    .line_height(px(16.0))
                    .truncate()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.title)
                    .child(text(&item["name"]).to_owned()),
            )
            .child(
                div()
                    .h(px(16.0))
                    .line_height(px(16.0))
                    .flex()
                    .justify_between()
                    .font_family(MONO)
                    .text_size(px(12.0))
                    .font_weight(FontWeight::BOLD)
                    .child(div().text_color(t.info).child(price))
                    .child(div().text_color(t.title).child(format!("×{}", number(&item["count"])))),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(kit::caps(self.dictionary.t(label), 0.08)),
            )
            .on_click(cx.listener(move |s, event: &ClickEvent, _, cx| s.clicked(key.clone(), event, cx)))
    }

    /// One of the three boxes of an item: a sentence, then prices with their counts.
    fn price_box(&self, title: &str, color: Rgba, said: String, rows: &[Value], none: Option<gpui::AnyElement>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let depth = self.cards.settings["bookDepth"].as_u64().unwrap_or(5).max(3) as usize;
        let rows: Vec<&Value> = rows.iter().filter(|r| r["qty"].as_f64().unwrap_or(0.0) > 0.0).take(depth).collect();
        let out = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(12.0))
            .border_1()
            .border_color(t.line_strong)
            .bg(t.bar)
            .child(
                div()
                    .h(px(34.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .bg(t.boxed)
                    .border_b_1()
                    .border_color(t.line)
                    .child(kit::dot(6.0, color))
                    .child(kit::label(t, tr(title), 0.14).font_weight(FontWeight::BOLD)),
            )
            .child(
                div()
                    .px(px(14.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_size(px(12.0))
                    .line_height(gpui::relative(1.5))
                    .text_color(t.muted)
                    .child(kit::marked(&said, t.muted)),
            );
        if rows.is_empty() {
            return out.child(div().px(px(14.0)).pb(px(12.0)).text_size(px(12.0)).text_color(t.off).children(none));
        }
        let name = |text: &str| kit::label(t, tr(text), 0.12).font_weight(FontWeight::BOLD).text_color(t.off);
        let mut list = div().px(px(14.0)).pb(px(10.0)).flex().flex_col();
        for r in rows {
            list = list.child(
                div()
                    .flex()
                    .justify_between()
                    .py(px(5.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .font_family(MONO)
                    .text_size(px(12.0))
                    .child(div().text_color(color).child(self.money(r["price"].as_f64().unwrap_or(0.0))))
                    .child(div().text_color(t.muted).child(r["qty"].to_string())),
            );
        }
        out.child(div().px(px(14.0)).pt(px(2.0)).pb(px(4.0)).flex().justify_between().child(name("Fiyat")).child(name("Miktar")))
            .child(list)
    }

    /// The selected item with the listings, the buy orders and the realised sales.
    fn inv_detail(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let out = div().p(px(20.0)).flex().flex_col().gap(px(16.0)).child(kit::label(t, tr("Eşya İncelemesi"), 0.16).flex_shrink_0());
        let frame = || kit::striped_by(t, 12.0, 8.0).h(px(150.0)).flex_shrink_0().flex().items_center().justify_center();
        let items = self.inv_items();
        let picked = self.inventory.detail.as_deref().and_then(|k| items.iter().find(|i| i["dedupKey"] == k));
        let Some(it) = picked else {
            return out
                .child(frame().child(div().font_family(MONO).text_size(px(12.0)).text_color(t.off).child(tr("ÖĞE SEÇİLMEDİ"))))
                .child(div().text_size(px(12.0)).text_color(t.muted).child(tr("Detay için listeden bir öğeye tıkla.")));
        };
        let hash = text(&it["marketHashName"]).to_owned();
        let kind = it["typeText"].as_str().map(str::to_owned).unwrap_or_else(|| {
            let label = TYPES.iter().find(|x| !x.0.is_empty() && it["type"] == x.0).map_or("Diğer", |x| x.1);
            tr(label)
        });
        let rows = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let bold = |value: String| kit::strong(t.title, &value);
        let money_of = |v: &Value| bold(self.money(v.as_f64().unwrap_or(0.0)));
        let plain = |text: &str| Some(div().child(tr(text)).into_any_element());
        let game = text(&it["gameName"]);
        let booster = (it["type"] == "booster" && number(&it["appid"]) > 0).then(|| {
            let booster = it.clone();
            kit::plain(t, "inv-unpack", tr("Booster Paketini Aç"))
                .border_color(t.brand_line)
                .text_color(t.title)
                .font_weight(FontWeight::BOLD)
                .on_click(cx.listener(move |s, _, _, cx| s.ask_unpack(&booster, cx)))
        });
        let out = out
            .child(frame().child(images::picture(vec![text(&it["iconUrl"]).to_owned()]).size_full().object_fit(gpui::ObjectFit::Contain)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(6.0))
                    .child(div().text_size(px(16.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(text(&it["name"]).to_owned()))
                    .child(div().text_size(px(12.0)).text_color(t.muted).child(format!(
                        "{} · {kind} · ×{}",
                        if game.is_empty() { "-" } else { game },
                        number(&it["count"])
                    ))),
            )
            .children(booster);
        let boxes = div().flex().flex_col().flex_shrink_0().gap(px(10.0));
        if it["marketable"] != true {
            let one = |title| self.price_box(title, t.off, tr("Bu öğe pazarda satılamaz."), &[], plain("-"));
            return out.child(boxes.child(one("Satıştaki İlanlar")).child(one("Hemen Sat")).child(one("Gerçekleşen Satışlar")));
        }
        let (selling, buying) = match self.inventory.orders.get(&hash) {
            None => (
                self.price_box("Satıştaki İlanlar", t.ok, tr("Sipariş defteri yükleniyor…"), &[], None),
                self.price_box("Hemen Sat", t.info, tr("Alım talimatları yükleniyor…"), &[], None),
            ),
            Some(o) if o["failed"].is_string() => {
                let why = |text_of: &str| format!("{} {}", tr(text_of), kit::strong(t.warn, &tr(text(&o["failed"]))));
                let again = |id: &'static str, cx: &mut Context<Self>| {
                    let hash = hash.clone();
                    let button = kit::outlined(t, id, tr("Tekrar Dene"), t.info).on_click(cx.listener(move |s, _, _, cx| {
                        s.inventory.orders.remove(&hash);
                        s.ensure_details(&hash, cx);
                        cx.notify();
                    }));
                    Some(div().flex().child(button).into_any_element())
                };
                (
                    self.price_box("Satıştaki İlanlar", t.warn, why("Sipariş defteri alınamadı:"), &[], again("inv-sell-again", cx)),
                    self.price_box("Hemen Sat", t.warn, why("Alım talimatları alınamadı:"), &[], again("inv-buy-again", cx)),
                )
            }
            Some(o) => {
                let said = if o["lowestSell"].is_number() {
                    let count = bold(number(&o["sellCount"]).to_string());
                    fill(tr("# fiyatından başlayan # ilan var"), &[money_of(&o["lowestSell"]), count])
                } else {
                    tr("Satışta ilan yok.")
                };
                let selling = self.price_box("Satıştaki İlanlar", t.ok, said, &rows(&o["sell"]), plain("Satışta ilan yok."));
                let buying = if o["highestBuy"].is_number() {
                    let count = bold(number(&o["buyCount"]).to_string());
                    let said =
                        fill(tr("Şu an # fiyatına anında satabilirsin · toplam # alım talimatı"), &[money_of(&o["highestBuy"]), count]);
                    self.price_box("Hemen Sat", t.info, said, &rows(&o["buy"]), plain("Bekleyen alım talimatı yok."))
                } else {
                    self.no_buyer(it)
                };
                (selling, buying)
            }
        };
        let sales = match self.inventory.history.get(&hash) {
            None => self.price_box("Gerçekleşen Satışlar", t.title, tr("Satış geçmişi yükleniyor…"), &[], None),
            Some(Value::Null) => {
                let button = kit::outlined(t, "inv-sales-again", tr("Tekrar Dene"), t.title).on_click(cx.listener(move |s, _, _, cx| {
                    s.inventory.history.remove(&hash);
                    s.ensure_details(&hash, cx);
                    cx.notify();
                }));
                let said = tr("Satış geçmişi alınamadı (Steam istek sınırı olabilir).");
                self.price_box("Gerçekleşen Satışlar", t.warn, said, &[], Some(div().flex().child(button).into_any_element()))
            }
            Some(h) => {
                let stats = &h["stats"];
                let window = if number(&stats["days"]) > 0 {
                    fill(tr("son # gün"), &[number(&stats["days"]).to_string()])
                } else {
                    tr("tüm zamanlar")
                };
                let mut said = fill(
                    tr("Gerçek piyasa değeri # · # içinde # adet satılmış"),
                    &[money_of(&stats["median"]), window, bold(number(&stats["volume"]).to_string())],
                );
                if let (Some(low), Some(high)) = (stats["min"].as_f64(), stats["max"].as_f64()) {
                    said = format!("{said}\n{}", fill(tr("aralık # - #"), &[self.money(low), self.money(high)]));
                }
                let mut recent = rows(&h["recent"]);
                recent.reverse();
                self.price_box("Gerçekleşen Satışlar", t.title, said, &recent, plain("Kayıtlı satış yok."))
            }
        };
        out.child(boxes.child(selling).child(buying).child(sales))
    }

    /// Nobody waits to buy: the last sale, or the average, is shown for what it is.
    fn no_buyer(&self, item: &Value) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let history = self.inventory.history.get(text(&item["marketHashName"]));
        let last = history.and_then(|h| h["last"].as_f64());
        let Some(value) = last.or_else(|| self.worth(item)) else {
            let said = tr("Bekleyen alım talimatı yok ve referans alınacak satış geçmişi de yok.");
            return self.price_box("Hemen Sat", t.off, said, &[], Some(div().child("-").into_any_element()));
        };
        let value = kit::strong(t.title, &self.money(value));
        let source = if last.is_some() {
            let at = history.map_or(0, |h| number(&h["lastDate"]));
            let when = if at > 0 { format!(" ({})", self.local_date(at)) } else { String::new() };
            fill(tr("son satış #"), &[value]) + &when
        } else {
            fill(tr("satış ortalaması #"), &[value])
        };
        let said = format!(
            "{}\n{}",
            kit::strong(t.warn, &tr("Şu an bekleyen alım talimatı yok.")),
            fill(tr("Referans: #. Bu fiyata anında satamazsın; satışa koyup bir alıcı beklemen gerekir."), &[source])
        );
        self.price_box("Hemen Sat", t.warn, said, &[], None)
    }

    /// The selection, what it brings and the one place selling starts from.
    fn inv_bar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let items = self.selected_items();
        let strategy = self.strategy();
        let manual = self.manual_price(cx);
        let (mut units, mut gross, mut net, mut missing) = (0, 0.0, 0.0, false);
        let (mut unpriced, mut high, mut low) = (0, 0, 0);
        for it in &items {
            let count = number(&it["count"]);
            units += count;
            let Some(price) = self.strategy_price(it, strategy, manual) else {
                unpriced += 1;
                continue;
            };
            gross += price * count as f64;
            match self.sale.fees.get(&money::cents(price)) {
                Some(fee) => net += fee.0 as f64 / 100.0 * count as f64,
                None => missing = true,
            }
            if let Some(real) = self.worth(it).filter(|v| *v > 0.0) {
                let off = (price - real) / real;
                if off > 0.25 {
                    high += 1;
                } else if off < -0.25 {
                    low += 1;
                }
            }
        }
        let mut warnings = Vec::new();
        for (n, key) in [
            (unpriced, "# öğenin fiyatı yok (önce fiyatları getir)"),
            (high, "# öğe piyasanın %25+ üstünde, geç satılabilir"),
            (low, "# öğe piyasanın %25+ altında, zararına gidebilir"),
        ] {
            if n > 0 {
                warnings.push(fill(tr(key), &[n.to_string()]));
            }
        }
        let figure = |id: &'static str, label: &str, value: String, color: Rgba, tip: &str| {
            div()
                .id(id)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(kit::label(t, tr(label), 0.14))
                .child(
                    div()
                        .font_family(MONO)
                        .text_size(px(19.0))
                        .line_height(px(19.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .child(value),
                )
                .when(!tip.is_empty(), |d| d.tooltip(self.tip(tip)))
        };
        let net = if missing { "…".into() } else { self.money(net) };
        let net_tip = "Steam kesintisi sonrası eline geçecek tutar; Steam'in kendi ücret hesabıyla";
        let figures = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(28.0))
            .child(figure("inv-units", "Seçili Öğe", units.to_string(), t.warn, ""))
            .child(div().w(gpui::px(1.0)).h(px(34.0)).bg(t.line_strong))
            .child(figure("inv-gross", "Brüt Fiyat", self.money(gross), t.accent, "Alıcının ödeyeceği toplam"))
            .child(figure("inv-net", "Eline Geçecek", net, t.title, net_tip));
        let mut ways = kit::segments(t).flex_wrap().rounded(px(19.0)).bg(t.bar);
        for (n, (id, label)) in STRATEGIES.into_iter().enumerate() {
            ways = ways.child(kit::segment(t, ("inv-strategy", n), tr(label), strategy == id).px(px(11.0)).on_click(cx.listener(
                move |s, _, window, cx| {
                    s.inventory.strategy = id;
                    // the empty box starts from what the first picked item is worth
                    if id == "manual"
                        && s.inventory_inputs.manual.read(cx).value().is_empty()
                        && let Some(worth) = s.selected_items().first().and_then(|it| s.worth(it))
                    {
                        s.inventory_inputs.manual.update(cx, |input, cx| input.set_value(format!("{worth:.2}"), window, cx));
                    }
                    s.wanted_fees(cx);
                    cx.notify();
                },
            )));
        }
        let warning = (!warnings.is_empty()).then(|| {
            div()
                .max_w(px(330.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(12.0))
                .line_height(gpui::relative(1.4))
                .text_color(t.warn)
                .child(kit::dot(6.0, t.warn))
                .child(div().min_w_0().child(warnings.join(" · ")))
        });
        let look = Look { height: 38.0, side: 10.0, ..Look::inner(t) };
        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .children(warning)
            .child(kit::small(t, "inv-clear", tr("Temizle")).h(px(36.0)).px(px(14.0)).on_click(cx.listener(|s, _, _, cx| {
                s.inventory.selected.clear();
                cx.notify();
            })))
            .child(ways)
            .when(strategy == "manual", |d| {
                d.child(kit::number_field(t, &self.inventory_inputs.manual, look, 13.0).w(px(96.0)).border_color(t.focus))
            })
            .child(kit::primary(t, "inv-sell", format!("{} {units}", tr("Sat ·")), !self.sale.busy()).on_click(cx.listener(
                |s, _, _, cx| {
                    let items = s.selected_items();
                    s.sell(items, cx);
                },
            )));
        div()
            .min_h(px(76.0))
            .pt(px(8.0))
            .pr(px(26.0))
            .pb(px(8.0))
            .pl(px(44.0))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(24.0))
            .gap_y(px(10.0))
            .bg(t.boxed)
            .border_t_1()
            .border_color(t.line_strong)
            .child(figures)
            .child(actions)
    }
}

/// The two columns of the list that share what the others leave.
fn name_cell(with_game: bool) -> Div {
    div().flex_grow(1.6).flex_shrink(1.0).flex_basis(px(0.0)).min_w(px(if with_game { 130.0 } else { 0.0 }))
}

fn game_cell() -> Div {
    div().flex_grow(1.1).flex_shrink(1.0).flex_basis(px(0.0)).min_w(px(90.0)).pl(px(9.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_of_one_item_make_one_line() {
        let item = |key: &str, id: &str, amount: u64| json!({ "dedupKey": key, "assetId": id, "amount": amount });
        let out = merge(&[item("a", "1", 1), item("b", "2", 5), item("a", "3", 1)]);
        assert_eq!(out.len(), 2);
        assert_eq!((number(&out[0]["count"]), out[0]["assetIds"].clone()), (2, json!(["1", "3"])));
        assert_eq!(number(&out[1]["count"]), 5);
    }
}
