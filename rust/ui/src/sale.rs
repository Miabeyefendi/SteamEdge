//! Selling and the account's own listings: js/sell.js and js/listings.js.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{Context, Div, FontWeight, div, prelude::*};
use serde_json::{Value, json};

use crate::confirm::{Ask, Confirm};
use crate::inventory_page::{merge, number, text};
use crate::kit::{self, px};
use crate::overview::fill;
use crate::shell::Shell;
use crate::{backend, images, money, now_ms};

/// One asset of a sale and where its request stands.
#[derive(Clone)]
pub struct Line {
    asset: Value,
    tag: String,
    app: u64,
    context: String,
    seller: u64,
    buyer: u64,
    name: String,
    state: &'static str,
    message: String,
}

pub struct Job {
    plan: Vec<Line>,
    /// The account the items belong to; batches wait minutes, the one on screen may change
    owner: String,
    at: usize,
    sold: usize,
    mobile: usize,
    email: usize,
    skipped: usize,
    failures: Vec<String>,
    limit: Option<String>,
    stopped: bool,
    resume: bool,
    waiting: Option<u64>,
    pub done: bool,
}

#[derive(Default)]
pub struct Listings {
    data: Option<Value>,
    selected: HashSet<String>,
    busy: Option<String>,
}

#[derive(Default)]
pub struct Sale {
    /// buyer cents -> (seller cents, buyer cents)
    pub fees: HashMap<u64, (u64, u64)>,
    asking_fees: bool,
    fees_failed: u64,
    preparing: bool,
    pub job: Option<Job>,
    /// "app:asset" put on sale in this session
    listed: HashSet<String>,
    pub listings: Option<Listings>,
    /// When each item was last reported as dropped
    drops: HashMap<String, u64>,
    /// Auto-sell: the card counts before the next drop
    seen: Option<HashMap<String, u64>>,
}

impl Sale {
    pub fn busy(&self) -> bool {
        self.preparing || self.job.as_ref().is_some_and(|j| !j.done)
    }
}

// an asset number is only unique inside its game
fn tag(item: &Value, asset: &Value) -> String {
    let id = asset.as_str().map_or_else(|| asset.to_string(), str::to_owned);
    match item["invApp"].as_u64() {
        Some(app) if app != 753 => format!("{app}:{id}"),
        _ => id,
    }
}

impl Shell {
    pub fn sold_here(&self, item: &Value, asset: &Value) -> bool {
        self.sale.listed.contains(&tag(item, asset))
    }

    fn take_fees(&mut self, reply: &Value) {
        for x in reply["outcomeData"].as_array().into_iter().flatten() {
            self.sale.fees.insert(number(&x["totalSum"]), (number(&x["seller"]), number(&x["buyer"])));
        }
    }

    /// The exact amounts of the selection, asked once and drawn when they arrive.
    pub fn wanted_fees(&mut self, cx: &mut Context<Self>) {
        let (strategy, manual) = (self.strategy(), self.manual_price(cx));
        let prices = self.selected_items().iter().filter_map(|it| self.strategy_price(it, strategy, manual)).collect();
        self.ask_fees(prices, cx);
    }

    /// The same for the whole community inventory, whose worth the Overview shows.
    pub fn worth_fees(&mut self, cx: &mut Context<Self>) {
        let Some(items) = self.inventory.kept.get(crate::inventory_page::COMMUNITY) else { return };
        let prices = items.iter().filter(|i| i["marketable"] == true).filter_map(|i| self.worth(i)).collect();
        self.ask_fees(prices, cx);
    }

    fn ask_fees(&mut self, prices: Vec<f64>, cx: &mut Context<Self>) {
        if self.sale.asking_fees || now_ms().saturating_sub(self.sale.fees_failed) < 60_000 {
            return;
        }
        let mut wanted: Vec<u64> = prices.into_iter().map(money::cents).filter(|c| *c > 0 && !self.sale.fees.contains_key(c)).collect();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.is_empty() {
            return;
        }
        self.sale.asking_fees = true;
        self.ask("engine:saleFee", json!(wanted), cx, |shell, reply, _| {
            shell.sale.asking_fees = false;
            if reply["ok"] != true {
                shell.sale.fees_failed = now_ms();
            }
            shell.take_fees(&reply);
        });
    }

    /// Sell: the amounts are worked out by Steam's rules, one question, then the listing starts.
    pub fn sell(&mut self, items: Vec<Value>, cx: &mut Context<Self>) {
        if self.sale.busy() {
            let why = self.dictionary.t("Önceki satış işlemi sürüyor.");
            self.toast(&why, false, cx);
            return;
        }
        self.sell_at(self.strategy(), items, cx);
    }

    fn sell_at(&mut self, strategy: &str, items: Vec<Value>, cx: &mut Context<Self>) {
        if self.sale.busy() {
            return;
        }
        let manual = self.manual_price(cx);
        let priced: Vec<(Value, u64)> = items
            .into_iter()
            .filter(|i| i["marketable"] == true && !text(&i["marketHashName"]).is_empty())
            .filter_map(|i| {
                let price = self.strategy_price(&i, strategy, manual)?;
                Some((i, money::cents(price)))
            })
            .collect();
        if priced.is_empty() {
            let why = self.dictionary.t("Seçilen öğelerin fiyatı henüz yüklenmedi veya satılabilir değil.");
            self.toast(&why, false, cx);
            return;
        }
        self.sale.preparing = true;
        let totals: Vec<u64> = priced.iter().map(|p| p.1).collect();
        self.ask("engine:saleFee", json!(totals), cx, move |shell, reply, cx| {
            shell.sale.preparing = false;
            shell.take_fees(&reply);
            if reply["ok"] != true {
                let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Steam ücret hesabı yüklenemedi."));
                shell.toast(&why, false, cx);
                return;
            }
            shell.plan_sale(priced, cx);
        });
    }

    fn plan_sale(&mut self, priced: Vec<(Value, u64)>, cx: &mut Context<Self>) {
        let tr = |s: &str| self.dictionary.t(s);
        let mut plan = Vec::new();
        let mut rows = Vec::new();
        for (item, total) in priced {
            let Some(&(seller, buyer)) = self.sale.fees.get(&total).filter(|f| f.0 > 0) else { continue };
            let assets: Vec<&Value> = item["assetIds"].as_array().into_iter().flatten().filter(|a| !self.sold_here(&item, a)).collect();
            if assets.is_empty() {
                continue;
            }
            for asset in &assets {
                plan.push(Line {
                    asset: (*asset).clone(),
                    tag: tag(&item, asset),
                    app: item["invApp"].as_u64().unwrap_or(753),
                    context: item["invContext"].as_str().unwrap_or("6").to_owned(),
                    seller,
                    buyer,
                    name: text(&item["name"]).to_owned(),
                    state: "Sırada",
                    message: String::new(),
                });
            }
            let mine = self.money(buyer as f64 / 100.0);
            let said = match self.lowest(&item).filter(|l| *l > 0.0) {
                Some(low) => fill(tr("Pazardaki en düşük fiyat #, siz # fiyatından satıyorsunuz."), &[self.money(low), mine]),
                None => fill(tr("Siz # fiyatından satıyorsunuz."), &[mine]),
            };
            rows.push(format!("• {} ×{}: {said}", text(&item["name"]), assets.len()));
        }
        if plan.is_empty() {
            let why = tr("Listelenecek geçerli fiyat bulunamadı.");
            self.toast(&why, false, cx);
            return;
        }
        if self.cards.settings["confirmBeforeSell"] == false {
            self.run_sale(plan, cx);
            return;
        }
        if rows.len() > 12 {
            let more = rows.len() - 12;
            rows.truncate(12);
            rows.push(fill(tr("… ve # tane daha"), &[more.to_string()]));
        }
        let title = fill(tr("# öğe satışa sunulacak"), &[plan.len().to_string()]);
        self.confirm = Some(Confirm { tag: "Pazarda Sat", danger: true, title, body: rows.join("\n"), ask: Some(Ask::Sell(plan)) });
    }

    /// One request per asset; Steam stopping the listing ends the job.
    pub fn run_sale(&mut self, plan: Vec<Line>, cx: &mut Context<Self>) {
        if self.sale.busy() {
            return;
        }
        self.sale.job = Some(Job {
            plan,
            owner: self.account_id(),
            at: 0,
            sold: 0,
            mobile: 0,
            email: 0,
            skipped: 0,
            failures: Vec::new(),
            limit: None,
            stopped: false,
            resume: false,
            waiting: None,
            done: false,
        });
        cx.spawn(async move |shell, cx| {
            let (mut batch_from, mut in_a_row) = (0, 0);
            loop {
                let asked = shell.update(cx, |shell, cx| {
                    let job = shell.sale.job.as_mut().filter(|j| !j.stopped && j.at < j.plan.len())?;
                    let line = &mut job.plan[job.at];
                    line.state = "Gönderiliyor";
                    let arg = json!({ "assetId": line.asset, "priceCents": line.seller, "amount": 1, "appid": line.app,
                                      "contextId": line.context, "steamID": job.owner });
                    cx.notify();
                    Some(backend::call(&shell.app, "engine:sellItem", arg))
                });
                let Ok(Some(asked)) = asked else { break };
                let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
                let wait = shell.update(cx, |shell, cx| {
                    let lot = shell.cards.settings["bulkSellLimit"].as_u64().unwrap_or(0) as usize;
                    let minutes = shell.cards.settings["sellBatchWaitMin"].as_u64().unwrap_or(5).max(1);
                    let why = shell.dictionary.t(text(&reply["error"]));
                    let stop_words = shell.dictionary.t("Steam listelemeyi durdurdu.");
                    let job = shell.sale.job.as_mut()?;
                    let line = &mut job.plan[job.at];
                    job.at += 1;
                    cx.notify();
                    if reply["ok"] == true {
                        job.sold += 1;
                        in_a_row = 0;
                        shell.sale.listed.insert(line.tag.clone());
                        let result = &reply["result"];
                        line.state = "Satışa sunuldu";
                        if result["needs_mobile_confirmation"] == true || result["requires_confirmation"] == true {
                            job.mobile += 1;
                            line.state = "Onay bekliyor";
                        }
                        if result["needs_email_confirmation"] == true {
                            job.email += 1;
                            line.state = "Onay bekliyor";
                        }
                    } else {
                        line.message = why.clone();
                        job.failures.push(format!("  · {}: {why}", line.name));
                        let kind = reply["typeName"].as_str().unwrap_or("general");
                        if kind == "skip" {
                            job.skipped += 1;
                            line.state = "Atlandı";
                        } else {
                            in_a_row += 1;
                            line.state = "Reddedildi";
                            // going on would only pile up errors and narrow the account's limit
                            if kind == "limit" || in_a_row >= 2 {
                                job.limit = Some(if why.is_empty() { stop_words } else { why });
                                job.at -= 1;
                                return None;
                            }
                        }
                    }
                    // the batch size is read live
                    if lot == 0 || job.at >= job.plan.len() || job.at - batch_from < lot {
                        return Some(0);
                    }
                    batch_from = job.at;
                    job.waiting = Some(now_ms() + minutes * 60_000);
                    Some(minutes * 60)
                });
                let Ok(Some(seconds)) = wait else { break };
                for _ in 0..seconds {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let go_on = shell.update(cx, |shell, cx| {
                        cx.notify();
                        shell.sale.job.as_ref().is_some_and(|j| !j.stopped && !j.resume)
                    });
                    if !go_on.unwrap_or(false) {
                        break;
                    }
                }
                let _ = shell.update(cx, |shell, _| {
                    if let Some(job) = &mut shell.sale.job {
                        (job.waiting, job.resume) = (None, false);
                    }
                });
            }
            let _ = shell.update(cx, |shell, cx| shell.sale_done(cx));
        })
        .detach();
        cx.notify();
    }

    fn sale_done(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &mut self.sale.job else { return };
        job.done = true;
        let tr = |s: &str| self.dictionary.t(s);
        let mut rows = Vec::new();
        let mut counted = |n: usize, key: &str| {
            if n > 0 {
                rows.push(fill(tr(key), &[n.to_string(), "e-posta".into()]));
            }
        };
        counted(job.mobile, "# ilan Steam Guard onayı bekliyor: Steam mobil uygulamasında Onaylar bölümünden onayla.");
        counted(job.email, "# ilan e-posta onayı bekliyor (#).");
        counted(job.skipped, "# öğe atlandı (zaten onay bekleyen ilanı var ya da envanterde yok).");
        counted(job.plan.len() - job.at, "# öğe listelenmedi.");
        if !job.failures.is_empty() {
            rows.extend([String::new(), tr("Steam yanıtları:")]);
            rows.extend(job.failures.iter().take(5).cloned());
        }
        let title = if job.sold > 0 {
            fill(tr("# öğe satışa sunuldu"), &[job.sold.to_string()])
        } else {
            tr("Hiçbir öğe satışa sunulamadı")
        };
        if let Some(limit) = &job.limit {
            rows.extend([
                String::new(),
                format!("{} {limit}", tr("Steam listelemeyi durdurdu:")),
                tr("Steam bu sınırı hesabın yaşına, seviyesine ve güvenilirliğine göre belirliyor. Onay bekleyen ilanları onayla ya da birkaç saat sonra kalanları tekrar dene. Ayarlar > Pazar > Parti büyüklüğü ile daha küçük partiler seçebilirsin."),
            ]);
        } else if job.stopped {
            rows.extend([String::new(), tr("İşlemi sen durdurdun.")]);
        }
        if rows.is_empty() {
            rows.push(tr("Tüm ilanlar gönderildi."));
        }
        let mut said = title.clone();
        if job.mobile > 0 {
            said = format!("{said} · {}", fill(tr("# Steam Guard onayı bekliyor"), &[job.mobile.to_string()]));
        }
        let status = if job.limit.is_some() { "Uyarı" } else { "Başarılı" };
        self.confirm = Some(Confirm {
            tag: if job.limit.is_some() { "Steam Sınırı" } else { "Satış" },
            danger: job.limit.is_some(),
            title,
            body: rows.join("\n"),
            ask: None,
        });
        self.push_feed("Satış", &said, status, cx);
        // the sold ones are gone
        self.reload_inventory(cx);
        cx.notify();
    }

    /// The progress of the running sale, over every page until closed.
    pub fn sale_panel(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let job = self.sale.job.as_ref()?;
        let open = job.plan.iter().filter(|p| matches!(p.state, "Sırada" | "Gönderiliyor")).count();
        let good = job.plan.iter().filter(|p| matches!(p.state, "Satışa sunuldu" | "Onay bekliyor")).count();
        let bad = job.plan.len() - open - good;
        let title = if job.done {
            if job.sold > 0 {
                fill(tr("# öğe satışa sunuldu"), &[job.sold.to_string()])
            } else {
                tr("Hiçbir öğe satışa sunulamadı")
            }
        } else if let Some(until) = job.waiting {
            let s = until.saturating_sub(now_ms()) / 1000;
            let wait = fill(tr("Parti tamamlandı · sonraki parti # sonra"), &[format!("{}:{:02}", s / 60, s % 60)]);
            format!("{wait} · {}", fill(tr("# öğe bekliyor"), &[open.to_string()]))
        } else {
            fill(tr("Satışa sunuluyor · # / #"), &[job.at.to_string(), job.plan.len().to_string()])
        };
        let mut buttons = div().flex().flex_shrink_0().gap(px(6.0));
        if job.done {
            buttons = buttons.child(kit::outlined(t, "sale-close", tr("Kapat"), t.title).border_color(t.brand_line).on_click(cx.listener(
                |s, _, _, cx| {
                    s.sale.job = None;
                    cx.notify();
                },
            )));
        } else {
            if job.waiting.is_some() {
                buttons =
                    buttons.child(kit::outlined(t, "sale-resume", tr("Şimdi Devam Et"), t.title).border_color(t.brand_line).on_click(
                        cx.listener(|s, _, _, _| {
                            if let Some(job) = &mut s.sale.job {
                                job.resume = true;
                            }
                        }),
                    ));
            }
            buttons = buttons.child(kit::small_danger(t, "sale-stop", tr("Durdur")).on_click(cx.listener(|s, _, _, cx| {
                if let Some(job) = &mut s.sale.job {
                    job.stopped = true;
                }
                cx.notify();
            })));
        }
        let mut list = div().flex().flex_col();
        for line in &job.plan {
            let color = match line.state {
                "Gönderiliyor" => t.title,
                "Satışa sunuldu" => t.ok,
                "Onay bekliyor" | "Atlandı" => t.warn,
                "Reddedildi" => t.bad,
                _ => t.off,
            };
            list = list.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .when(line.state == "Gönderiliyor", |d| d.bg(t.selected))
                    .text_size(px(12.0))
                    .child(kit::dot(6.0, color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().text_color(t.title).child(line.name.clone()))
                            .when(!line.message.is_empty(), |d| d.child(div().truncate().text_color(t.warn).child(line.message.clone()))),
                    )
                    .child(div().font_family(kit::MONO).text_color(t.muted).child(self.money(line.buyer as f64 / 100.0)))
                    .child(
                        div()
                            .min_w(px(92.0))
                            .flex()
                            .justify_end()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(color)
                            .child(kit::caps(tr(line.state), 0.06)),
                    ),
            );
        }
        let mut counts = fill(tr("# satışta · # hata · # kaldı"), &[good.to_string(), bad.to_string(), open.to_string()]);
        if job.mobile > 0 {
            counts = format!("{counts} · {}", fill(tr("# ilan Steam Guard onayı bekliyor"), &[job.mobile.to_string()]));
        }
        let share = (good + bad) as f32 / job.plan.len().max(1) as f32;
        Some(
            kit::panel(t)
                .id("sale-panel")
                .occlude()
                .absolute()
                .right(px(24.0))
                .bottom(px(24.0))
                .w(px(440.0))
                .max_w_full()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(14.0))
                .border_color(t.brand_line)
                .shadow_lg()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(kit::dot(7.0, t.accent))
                        .child(
                            div().flex_1().min_w_0().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(title),
                        )
                        .child(buttons),
                )
                .child(kit::progress(t, 5.0, share, t.accent))
                .child(div().text_size(px(12.0)).text_color(t.muted).child(counts))
                .child(
                    div()
                        .overflow_hidden()
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(t.line)
                        .bg(t.bar)
                        .child(kit::scroll("sale-list", &self.selects.handle("sale-list"), list).max_h(px(238.0))),
                ),
        )
    }

    // ---- the account's own listings ----

    pub fn open_listings(&mut self, cx: &mut Context<Self>) {
        self.sale.listings = Some(Listings::default());
        self.ask("market:myListings", Value::Null, cx, |shell, reply, _| {
            let Some(listings) = &mut shell.sale.listings else { return };
            listings.data = Some(if reply["ok"] == true {
                reply["data"].clone()
            } else {
                json!({ "error": reply["error"].as_str().unwrap_or("Pazar ilanları alınamadı.") })
            });
        });
        cx.notify();
    }

    fn ask_unlist(&mut self, cx: &mut Context<Self>) {
        let Some(listings) = &self.sale.listings else { return };
        let chosen: Vec<Value> = listings
            .data
            .as_ref()
            .and_then(|d| d["listings"].as_array())
            .into_iter()
            .flatten()
            .filter(|l| listings.selected.contains(text(&l["listingId"])))
            .cloned()
            .collect();
        if chosen.is_empty() || listings.busy.is_some() {
            return;
        }
        let tr = |s: &str| self.dictionary.t(s);
        let title = fill(tr("# ilan iptal edilecek"), &[chosen.len().to_string()]);
        let body = tr("İlan Steam pazarından kaldırılır; eşyalar envanterine geri döner.");
        self.confirm = Some(Confirm { tag: "Pazar İlanları", danger: true, title, body, ask: Some(Ask::Unlist(chosen)) });
        cx.notify();
    }

    pub fn unlist(&mut self, chosen: Vec<Value>, cx: &mut Context<Self>) {
        let owner = self.account_id();
        cx.spawn(async move |shell, cx| {
            let (mut done, mut failures) = (0usize, Vec::new());
            for (at, listing) in chosen.iter().enumerate() {
                let asked = shell.update(cx, |shell, cx| {
                    if let Some(listings) = &mut shell.sale.listings {
                        let said = fill(shell.dictionary.t("İptal ediliyor · # / #"), &[at.to_string(), chosen.len().to_string()]);
                        listings.busy = Some(said);
                    }
                    cx.notify();
                    backend::call(&shell.app, "market:removeListing", json!({ "listingId": listing["listingId"], "steamID": owner }))
                });
                let Ok(asked) = asked else { return };
                let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
                if reply["ok"] == true {
                    done += 1;
                    let asset = listing["assetId"].as_str().map(str::to_owned);
                    let _ = shell.update(cx, |shell, _| {
                        if let Some(asset) = asset {
                            shell.sale.listed.remove(&asset);
                        }
                    });
                } else {
                    failures.push(format!("{}: {}", text(&listing["name"]), text(&reply["error"])));
                    // the rest would fail the same way
                    if reply["rateLimited"] == true {
                        break;
                    }
                }
            }
            let _ = shell.update(cx, |shell, cx| {
                if !failures.is_empty() {
                    let title = fill(shell.dictionary.t("# ilan iptal edilemedi"), &[failures.len().to_string()]);
                    failures.truncate(5);
                    shell.confirm = Some(Confirm { tag: "Pazar İlanları", danger: true, title, body: failures.join("\n"), ask: None });
                }
                if done > 0 {
                    let said = fill(shell.dictionary.t("# ilan iptal edildi."), &[done.to_string()]);
                    shell.push_feed("Pazar", &said, "Başarılı", cx);
                    shell.toast(&said, true, cx);
                    // the items are back in the inventory
                    shell.reload_inventory(cx);
                }
                if shell.sale.listings.is_some() {
                    shell.open_listings(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn listings_box(&self, room: kit::Room, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let listings = self.sale.listings.as_ref()?;
        let idle = listings.busy.is_none();
        let mut body = div().px(px(18.0)).pt(px(4.0)).pb(px(10.0)).flex().flex_col();
        let note = |message: String, color| div().py(px(40.0)).text_center().text_size(px(12.0)).text_color(color).child(message);
        match &listings.data {
            None => body = body.child(note(tr("Pazardaki ilanların yükleniyor…"), t.muted)),
            Some(d) if d["error"].is_string() => body = body.child(note(tr(text(&d["error"])), t.bad)),
            Some(d) => {
                let mut any = false;
                let mut n = 0;
                for (title, key, pickable) in [
                    ("Satıştaki ilanlar", "listings", true),
                    ("Onay bekleyenler", "toConfirm", false),
                    ("Bekletmedeki ilanlar", "onHold", false),
                ] {
                    let list = d[key].as_array().map(Vec::as_slice).unwrap_or_default();
                    if list.is_empty() {
                        continue;
                    }
                    any = true;
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px(px(4.0))
                            .pt(px(12.0))
                            .pb(px(4.0))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.off)
                            .child(kit::caps(format!("{} · {}", tr(title), list.len()), 0.14)),
                    );
                    for l in list {
                        n += 1;
                        let id = text(&l["listingId"]).to_owned();
                        let on = listings.selected.contains(&id);
                        let cents = |key: &str| self.money(l[key].as_f64().unwrap_or(0.0) / 100.0);
                        let row = div()
                            .id(("listing", n as usize))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(4.0))
                            .py(px(9.0))
                            .border_b_1()
                            .border_color(t.hover)
                            .text_size(px(12.0))
                            .child(if pickable { kit::tick(t, on) } else { div().w(px(16.0)).flex_shrink_0() })
                            .child(
                                div()
                                    .size(px(34.0))
                                    .flex_shrink_0()
                                    .rounded(px(10.0))
                                    .border_1()
                                    .border_color(t.line_strong)
                                    .bg(t.hover)
                                    .overflow_hidden()
                                    .child(images::picture(vec![text(&l["iconUrl"]).to_owned()]).size_full()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.title)
                                    .child(text(&l["name"]).to_owned()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .items_end()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .font_family(kit::MONO)
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.title)
                                            .child(cents("buyerCents")),
                                    )
                                    .child(div().text_color(t.muted).child(format!("{} {}", tr("eline geçecek"), cents("sellerCents")))),
                            )
                            .child(div().w(px(74.0)).flex_shrink_0().text_right().font_family(kit::MONO).text_color(t.off).child(
                                match l["created"].as_f64() {
                                    Some(at) if at > 0.0 => self.local_date(at as u64),
                                    _ => String::new(),
                                },
                            ));
                        // only active listings can be taken back here
                        body = body.child(row.when(pickable && idle, |d| {
                            d.cursor_pointer().on_click(cx.listener(move |s, _, _, cx| {
                                if let Some(listings) = &mut s.sale.listings
                                    && !listings.selected.remove(&id)
                                {
                                    listings.selected.insert(id.clone());
                                }
                                cx.notify();
                            }))
                        }));
                    }
                }
                if !any {
                    body = body.child(note(tr("Aktif ilan yok."), t.off));
                }
            }
        }
        let n = listings.selected.len();
        let cancel = match &listings.busy {
            Some(said) => said.clone(),
            None if n > 0 => fill(tr("# İlanı İptal Et"), &[n.to_string()]),
            None => tr("İlanı İptal Et"),
        };
        let ready = n > 0 && idle;
        let foot = kit::modal_foot(t)
            .child(
                kit::cancel(t, "listings-refresh", tr("Yenile")).when(idle, |d| d.on_click(cx.listener(|s, _, _, cx| s.open_listings(cx)))),
            )
            .child(
                kit::cancel(t, "listings-close", tr("Kapat")).when(idle, |d| d.on_click(cx.listener(|s, _, _, cx| s.close_listings(cx)))),
            )
            .child(
                kit::danger(t, "listings-cancel", cancel, ready)
                    .px(px(18.0))
                    .when(ready, |d| d.on_click(cx.listener(|s, _, _, cx| s.ask_unlist(cx)))),
            );
        let list = kit::scroll("listings", &self.selects.handle("listings"), body).max_h(px(room.h * 0.56));
        let window = kit::modal(t, 760.0, t.accent, tr("Aktif İlanlarım"))
            .child(list)
            .child(foot)
            .when(idle && self.confirm.is_none(), |d| d.on_mouse_down_out(cx.listener(|s, _, _, cx| s.close_listings(cx))));
        Some(kit::modal_back(window))
    }

    pub fn close_listings(&mut self, cx: &mut Context<Self>) {
        if self.sale.listings.as_ref().is_some_and(|l| l.busy.is_none()) {
            self.sale.listings = None;
            cx.notify();
        }
    }

    // ---- price drop and auto-sell ----

    fn drop_threshold(&self) -> f64 {
        self.cards.settings["priceDropThreshold"].as_f64().unwrap_or(10.0).max(1.0) / 100.0
    }

    /// How far the lowest listing is under Steam's 24 hour figure, when past the threshold.
    pub fn drop_of(&self, item: &Value) -> Option<f64> {
        let price = self.inventory.prices.get(text(&item["marketHashName"]))?;
        dropped(price, self.drop_threshold())
    }

    // once a day per item
    pub fn price_dropped(&mut self, hash: &str, price: &Value, cx: &mut Context<Self>) {
        let Some(off) = dropped(price, self.drop_threshold()) else { return };
        let last = self.sale.drops.get(hash).copied().unwrap_or(0);
        if now_ms().saturating_sub(last) < 24 * 3600 * 1000 || self.cards.settings["notifyPriceDrop"] != true {
            return;
        }
        self.sale.drops.insert(hash.to_owned(), now_ms());
        let items = self.inv_items();
        let name = items.iter().find(|i| i["marketHashName"] == hash).map_or(hash, |i| text(&i["name"]));
        let title = fill(self.dictionary.t("Fiyat düştü · #"), &[format!("{}%", (off * 100.0).round())]);
        let value = |key: &str| self.money(price[key].as_f64().unwrap_or(0.0));
        let body = format!("{name} · {} → {}", value("medianValue"), value("lowestValue"));
        self.notify("notifyPriceDrop", title.clone(), body.clone(), cx);
        self.push_feed(&title, &body, "Hata", cx);
    }

    /// Card farming started: what the inventory holds now is not sold.
    pub fn auto_sell_floor(&mut self, cx: &mut Context<Self>) {
        self.sale.seen = None;
        if self.cards.settings["farmAutoSell"] != true {
            return;
        }
        self.ask("engine:inventory", Value::Null, cx, |shell, reply, _| {
            if let Some(items) = reply["items"].as_array() {
                shell.sale.seen = Some(counts(&merge(items)));
            }
        });
    }

    /// A card dropped: the new sellable cards of that game are listed at the average price.
    pub fn auto_sell_dropped(&mut self, game: Option<String>, cx: &mut Context<Self>) {
        if self.cards.settings["farmAutoSell"] != true {
            return;
        }
        self.ask("engine:inventory", Value::Null, cx, move |shell, reply, cx| {
            let Some(items) = reply["items"].as_array() else { return };
            let merged = merge(items);
            // without a baseline this round only makes one
            let Some(before) = shell.sale.seen.replace(counts(&merged)) else { return };
            let fresh: Vec<Value> = merged
                .into_iter()
                .filter(|i| {
                    i["type"] == "card"
                        && i["marketable"] == true
                        && !text(&i["marketHashName"]).is_empty()
                        && game.as_deref().is_none_or(|g| i["gameName"] == g)
                        && number(&i["count"]) > before.get(text(&i["dedupKey"])).copied().unwrap_or(0)
                })
                .collect();
            if fresh.is_empty() {
                return;
            }
            let hashes: Vec<&str> = fresh.iter().map(|i| text(&i["marketHashName"])).collect();
            let arg = json!(hashes);
            shell.ask("engine:pricesFor", arg, cx, move |shell, _, cx| {
                // the queue answers one by one; wait for the prices before selling
                shell.sell_when_priced(fresh, cx);
            });
        });
    }

    fn sell_when_priced(&mut self, fresh: Vec<Value>, cx: &mut Context<Self>) {
        cx.spawn(async move |shell, cx| {
            for _ in 0..60 {
                let ready =
                    shell.update(cx, |shell, _| fresh.iter().all(|i| shell.inventory.prices.contains_key(text(&i["marketHashName"]))));
                if ready.unwrap_or(true) {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
            let _ = shell.update(cx, |shell, cx| {
                let priced: Vec<Value> = fresh.into_iter().filter(|i| shell.worth(i).is_some()).collect();
                if priced.is_empty() {
                    return;
                }
                let said = fill(shell.dictionary.t("# yeni kart ortalama fiyattan satışa sunuluyor."), &[priced.len().to_string()]);
                shell.push_feed("Otomatik satış", &said, "Çalışıyor", cx);
                shell.sell_at("median", priced, cx);
            });
        })
        .detach();
    }
}

fn counts(items: &[Value]) -> HashMap<String, u64> {
    items.iter().map(|i| (text(&i["dedupKey"]).to_owned(), number(&i["count"]))).collect()
}

fn dropped(price: &Value, threshold: f64) -> Option<f64> {
    let (low, median) = (price["lowestValue"].as_f64()?, price["medianValue"].as_f64()?);
    let off = (median - low) / median;
    (low > 0.0 && median > 0.0 && off >= threshold).then_some(off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_past_the_threshold() {
        assert_eq!(dropped(&json!({ "lowestValue": 0.8, "medianValue": 1.0 }), 0.1).map(|d| (d * 100.0).round()), Some(20.0));
        assert_eq!(dropped(&json!({ "lowestValue": 0.95, "medianValue": 1.0 }), 0.1), None);
        assert_eq!(tag(&json!({ "invApp": 730 }), &json!("5")), "730:5");
        assert_eq!(tag(&json!({}), &json!("5")), "5");
    }
}
