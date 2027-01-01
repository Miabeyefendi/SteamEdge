//! The title bar, the top bar, the side menu and the menus that open from them (src/main/main.html, style/edge.css).

use gpui::{Context, Div, FontWeight, Rgba, Stateful, WindowControlArea, anchored, deferred, div, img, prelude::*, svg};
use serde_json::{Value, json};

use crate::confirm::{Ask, Confirm};
use crate::kit::{self, MONO, caps, dot, label, px, spaced};
use crate::overview::fill;
use crate::shell::{Page, Shell};

/// Between the bar of the window and the page.
pub const TOP: f32 = 36.0;

impl Shell {
    pub fn title_bar(&self) -> Div {
        let t = self.theme;
        let button = |id: &'static str, icon: &'static str, area: WindowControlArea, hover: Rgba| {
            div()
                .id(id)
                .w(px(38.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .window_control_area(area)
                .hover(move |s| s.bg(hover))
                .child(svg().path(icon).size(px(13.0)).text_color(t.muted))
        };
        div()
            .h(px(TOP))
            .flex_shrink_0()
            .flex()
            .bg(t.bar)
            .border_b_1()
            .border_color(t.line)
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(button("min", "min.svg", WindowControlArea::Min, t.hover))
            .child(button("max", "max.svg", WindowControlArea::Max, t.hover))
            .child(button("close", "close.svg", WindowControlArea::Close, t.danger))
    }

    /// What Steam calls the account on screen, its account name until the profile is there.
    pub fn display_name(&self) -> String {
        let named = self.profile["persona"].as_str().filter(|n| !n.is_empty());
        named.map_or_else(|| self.account_name(), str::to_owned)
    }

    /// The picture of the account, or the first two letters of its name.
    pub fn avatar(&self, size: f32, text: f32) -> Div {
        let t = self.theme;
        let initials: String = self.display_name().chars().filter(char::is_ascii_alphanumeric).take(2).collect();
        let initials = if initials.is_empty() { "-".to_owned() } else { initials.to_uppercase() };
        let out = kit::striped(t, 12.0)
            .size(px(size))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .font_family(MONO)
            .text_size(px(text))
            .font_weight(FontWeight::BOLD)
            .text_color(t.title)
            .child(initials);
        match self.profile["avatar"].as_str().filter(|a| a.starts_with("https://")) {
            Some(url) => out.child(crate::images::picture(vec![url.to_owned()]).absolute().inset_0().size_full().rounded(px(12.0))),
            None => out,
        }
    }

    pub fn header(&self, width: f32, compact: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let round = |id: &'static str, icon: &'static str, news: bool| {
            div()
                .id(id)
                .relative()
                .size(px(36.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(t.boxed)
                .border_1()
                .border_color(t.line_strong)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent))
                .child(svg().path(icon).size(px(16.0)).text_color(t.muted))
                .when(news, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(7.0))
                            .right(px(8.0))
                            .size(px(8.0))
                            .rounded_full()
                            .bg(t.danger)
                            .border_2()
                            .border_color(t.bar),
                    )
                })
        };
        let brand = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(12.0))
            .child(img(t.logo).h(px(26.0)).w(px(53.7)))
            .child(
                div()
                    .flex()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::BOLD)
                    .child(div().text_color(t.title).child(spaced("Steam", -0.01)))
                    .child(div().text_color(t.accent).child(spaced("Edge", -0.01))),
            )
            .when(width > 760.0, |d| {
                d.child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(t.line)
                        .font_family(MONO)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(12.0))
                        .text_color(t.off)
                        .child(spaced(concat!("v", env!("CARGO_PKG_VERSION")), 0.08)),
                )
            })
            .child(self.visibility_button(width > 1280.0, cx));
        let search = div()
            .w(px(if width > 1280.0 { 300.0 } else { 300.0_f32.min(width * 0.24) }))
            .min_w(px(if width > 760.0 { 110.0 } else { 84.0 }))
            .h(px(36.0))
            .px(px(11.0))
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(t.field)
            .flex()
            .items_center()
            .gap(px(10.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .child(svg().path("search.svg").size(px(14.0)).flex_shrink_0().text_color(t.text))
            .child(
                div().min_w_0().truncate().text_size(px(12.0)).text_color(t.off).child(self.dictionary.t("Oyun, eşya veya AppID ara...")),
            );
        let level = match self.profile["level"].as_u64() {
            Some(level) => self.dictionary.t(&format!("Seviye {level}")),
            None => self.dictionary.t("Çevrimiçi"),
        };
        let account = div()
            .id("account")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(10.0))
            .p(px(4.0))
            .pr(px(10.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(if self.menu_open { t.accent } else { gpui::transparent_black().into() })
            .cursor_pointer()
            .hover(move |s| s.border_color(t.accent))
            .child(self.avatar(28.0, 12.0))
            .when(width > 860.0, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .max_w(px(140.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.title)
                                .truncate()
                                .child(self.display_name()),
                        )
                        .child(label(t, level, 0.12).line_height(px(11.0)).whitespace_nowrap()),
                )
            })
            .child(svg().path("down.svg").size(px(12.0)).flex_shrink_0().text_color(t.muted))
            .on_click(cx.listener(|s, _, _, cx| s.toggle_accounts(cx)));
        let small = width <= 1080.0;
        div()
            .h(px(if compact { 52.0 } else { 60.0 }))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(if small { 12.0 } else { 24.0 }))
            .pl(px(if small { 10.0 } else { 18.0 }))
            .pr(px(if small { 12.0 } else { 20.0 }))
            .bg(t.bar)
            .border_b_1()
            .border_color(t.line)
            .child(brand)
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(10.0))
                    .when(width > 640.0 && self.feature("topSearch"), |d| d.child(search))
                    .when(self.has(Page::Chat), |d| {
                        d.child(
                            round("chat", "chat.svg", self.unread_messages() > 0)
                                .on_click(cx.listener(|s, _, _, cx| s.open(Page::Chat, cx))),
                        )
                    })
                    .when(self.feature("topNotif"), |d| {
                        d.child(
                            round("notifications", "bell.svg", self.unread_notifications())
                                .on_click(cx.listener(|s, _, _, cx| s.toggle_notifications(cx))),
                        )
                    })
                    .when(self.feature("topUpdate"), |d| {
                        d.child(
                            round("update", "update.svg", self.update["isUpToDate"] == false)
                                .on_click(cx.listener(|s, _, _, cx| s.check_update(cx))),
                        )
                    })
                    .child(round("settings", "settings.svg", false).on_click(cx.listener(|s, _, _, cx| s.open(Page::Settings, cx))))
                    .children(self.running_chip(width, cx))
                    .child(kit::upright(t, 24.0).mx(px(4.0)))
                    .child(account),
            )
    }

    /// "Running accounts: 2", once one of the saved accounts runs something.
    fn running_chip(&self, width: f32, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t = self.theme;
        let running = self.saved_accounts().iter().filter(|a| a["running"] == true).count();
        let ended = self.saved_accounts().iter().filter(|a| a["running"] != true && a["finished"].is_object()).count();
        if running + ended == 0 {
            return None;
        }
        let part = |key: &str, n: usize| (n > 0).then(|| fill(self.dictionary.t(key), &[n.to_string()]));
        let said: Vec<String> = [part("Çalışan hesap: #", running), part("Biten: # hesap", ended)].into_iter().flatten().collect();
        Some(
            div()
                .id("running")
                .h(px(32.0))
                .px(px(if width > 1100.0 { 12.0 } else { 10.0 }))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(8.0))
                .rounded_full()
                .border_1()
                .border_color(if running > 0 { t.ok } else { t.line_strong })
                .bg(t.boxed)
                .hover(move |s| s.bg(t.selected))
                .cursor_pointer()
                .whitespace_nowrap()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if running > 0 { t.title } else { t.text })
                .child(dot(7.0, if running > 0 { t.ok } else { t.muted }))
                .when(width > 1100.0, |d| d.child(said.join(" · ")))
                .on_click(cx.listener(|s, _, _, cx| s.toggle_accounts(cx))),
        )
    }

    /// What an account runs, or when its last job ended.
    pub fn job_line(&self, account: &Value) -> String {
        let name = |kind: &Value| match kind.as_str() {
            Some("card") => self.dictionary.t("Kart Düşürme"),
            Some("hours") => self.dictionary.t("Saat Yükseltme"),
            Some("realistic") => self.dictionary.t("Gerçekçi Mod"),
            other => other.unwrap_or_default().to_owned(),
        };
        if account["running"] == true {
            let detail = account["detail"].as_array().filter(|d| !d.is_empty());
            if let Some(detail) = detail {
                let line = |job: &Value| {
                    let games: Vec<&str> = job["games"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    let more = job["more"].as_u64().filter(|n| *n > 0).map_or_else(String::new, |n| format!(" +{n}"));
                    if games.is_empty() { name(&job["kind"]) } else { format!("{}: {}{more}", name(&job["kind"]), games.join(", ")) }
                };
                return detail.iter().map(line).collect::<Vec<_>>().join(" · ");
            }
            return account["jobs"].as_array().into_iter().flatten().map(name).collect::<Vec<_>>().join(" · ");
        }
        match account["finished"]["ts"].as_u64() {
            Some(at) => fill(self.dictionary.t("Bitti · #"), &[crate::overview::clock(at).chars().take(5).collect()]),
            None => String::new(),
        }
    }

    /// Where a menu of the top bar hangs: under it, `right` from the edge.
    fn hanging(&self, width: f32, right: f32, name: &'static str, inside: Div, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let handle = self.selects.handle(name.to_owned());
        div()
            .absolute()
            .top(px(100.0))
            .right(px(right))
            .w(px(width))
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .overflow_hidden()
            .occlude()
            .on_mouse_down_out(cx.listener(move |s, _, _, cx| {
                s.menu_closed = Some((name, std::time::Instant::now()));
                (s.menu_open, s.extras.notifications_open) = (false, false);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .child(div().px(px(14.0)).pt(px(12.0)).pb(px(8.0)).child(label(t, self.dictionary.t(name), 0.14).text_color(t.off)))
            .child(kit::scroll(gpui::SharedString::from(format!("menu-{name}")), &handle, inside).max_h(px(320.0)))
    }

    /// True for the click whose press closed that menu a moment ago.
    pub fn just_closed(&mut self, name: &str) -> bool {
        self.menu_closed.take().is_some_and(|(closed, at)| closed == name && at.elapsed().as_millis() < 400)
    }

    fn toggle_accounts(&mut self, cx: &mut Context<Self>) {
        self.menu_open = !self.just_closed("Hesaplar") && !self.menu_open;
        self.extras.notifications_open = false;
        self.read_accounts(cx);
        cx.notify();
    }

    pub fn account_menu(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let mut rows = div().flex().flex_col().gap(px(2.0)).px(px(6.0)).pb(px(8.0));
        for (at, account) in self.saved_accounts().iter().enumerate() {
            let id = account["steamID"].as_str().unwrap_or_default().to_owned();
            let (active, running) = (account["active"] == true, account["running"] == true);
            // its saved sign-in ended: a click signs in again instead of switching
            let ended = account["needsLogin"] == true;
            let line = if ended { tr("Oturum kapandı") } else { self.job_line(account) };
            rows = rows.child(
                div()
                    .id(("account", at))
                    .px(px(10.0))
                    .py(px(8.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .hover(move |s| s.bg(t.selected))
                    .when(active, |d| d.bg(t.selected))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.title)
                                    .truncate()
                                    .child(account["accountName"].as_str().unwrap_or("-").to_owned()),
                            )
                            .when(!line.is_empty(), |d| {
                                d.child(
                                    div()
                                        .truncate()
                                        .text_color(if ended {
                                            t.bad
                                        } else if running {
                                            t.ok
                                        } else {
                                            t.muted
                                        })
                                        .child(line),
                                )
                            }),
                    )
                    .when(ended, |d| {
                        d.child(
                            div()
                                .h(px(24.0))
                                .px(px(10.0))
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .rounded_full()
                                .border_1()
                                .border_color(t.bad)
                                .text_color(t.bad)
                                .font_weight(FontWeight::BOLD)
                                .child(tr("Giriş yap")),
                        )
                    })
                    .when(running, |d| d.child(dot(7.0, t.ok)))
                    .when(!running && account["connected"] == true, |d| d.child(dot(7.0, t.info)))
                    .when(active, |d| {
                        d.child(
                            div()
                                .px(px(7.0))
                                .py(px(2.0))
                                .flex_shrink_0()
                                .rounded_full()
                                .border_1()
                                .border_color(t.brand_line)
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.title)
                                .child(tr("Aktif")),
                        )
                    })
                    .child({
                        let id = id.clone();
                        div()
                            .id(("forget", at))
                            .size(px(18.0))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .hover(move |s| s.bg(t.line_strong))
                            .child(svg().path("close.svg").size(px(12.0)).text_color(t.off))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.menu_open = false;
                                s.ask_forget(id.clone(), cx);
                            }))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.menu_open = false;
                        if ended || !active {
                            if ended { s.relogin(json!(id), cx) } else { s.switch_account(id.clone(), cx) }
                        }
                        cx.notify();
                    })),
            );
        }
        let line = || div().h(gpui::px(1.0)).flex_shrink_0().bg(t.line);
        self.hanging(268.0, 20.0, "Hesaplar", rows, cx)
            .child(line())
            .child(
                div()
                    .id("add-account")
                    .px(px(14.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.selected))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.title)
                    .child(svg().path("plus.svg").size(px(12.0)).text_color(t.title))
                    .child(caps(tr("Hesap Ekle"), 0.1))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.menu_open = false;
                        s.tell("accounts:startAdd", Value::Null, cx);
                    })),
            )
            .child(line())
            .child(
                div()
                    .id("sign-out")
                    .px(px(14.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .cursor_pointer()
                    .rounded_b(px(11.0))
                    .bg(t.danger)
                    .hover(move |s| s.bg(t.danger_hover))
                    .text_color(gpui::white())
                    .child(dot(7.0, gpui::white().into()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).child(caps(tr("Bu hesaptan çık"), 0.12)))
                            .child(
                                div().text_size(px(12.0)).opacity(0.85).child(tr("Aktif kart toplama ve saat yükseltme işlemleri durur")),
                            ),
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.menu_open = false;
                        s.ask_sign_out(cx);
                    })),
            )
    }

    pub fn notification_list(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let mut rows = div().flex().flex_col().p(px(6.0));
        if self.feed().is_empty() {
            rows = rows.child(div().p(px(14.0)).text_size(px(12.0)).text_color(t.muted).child(self.dictionary.t("Henüz bildirim yok.")));
        }
        for (at, entry) in self.feed().iter().take(8).enumerate() {
            let text = |key: &str| self.dictionary.t(entry[key].as_str().unwrap_or_default());
            rows = rows.child(
                div()
                    .id(("news", at))
                    .px(px(10.0))
                    .py(px(9.0))
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .rounded(px(12.0))
                    .hover(move |s| s.bg(t.hover))
                    .text_size(px(12.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(text("title")))
                    .child(div().mt(px(2.0)).text_color(t.muted).child(text("text")))
                    .child(div().mt(px(4.0)).text_color(t.off).child(self.local_time(entry["ts"].as_u64().unwrap_or(0)))),
            );
        }
        self.hanging(320.0, 20.0, "Bildirimler", rows, cx)
    }

    /// What friends see on Steam for the account on screen.
    pub fn visibility_button(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let open = self.extras.visibility_open;
        let (state, name) = self.visibility();
        let button = div()
            .id("visibility")
            .h(px(26.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(7.0))
            .rounded_full()
            .border_1()
            .border_color(if open { t.line_strong } else { t.line })
            .when(open, |d| d.bg(t.selected))
            .hover(move |s| s.bg(t.selected).border_color(t.line_strong))
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.text)
            .when(wide, |d| {
                d.child(
                    div().font_weight(FontWeight::MEDIUM).text_color(t.off).child(format!("{}:", self.dictionary.t("Hesap görünürlüğü"))),
                )
            })
            .child(self.visibility_dot(state))
            .child(self.dictionary.t(name))
            .child(svg().path(if open { "up.svg" } else { "down.svg" }).size(px(11.0)).flex_shrink_0().text_color(t.off))
            .on_click(cx.listener(|s, _, _, cx| {
                let just = s.extras.visibility_closed.take().is_some_and(|at| at.elapsed().as_millis() < 400);
                s.extras.visibility_open = !just && !s.extras.visibility_open;
                cx.notify();
            }));
        let out = div().relative().flex_shrink_0().child(button);
        if !open {
            return out;
        }
        let mut list = div()
            .occlude()
            .mt(px(6.0))
            .min_w(px(92.0))
            .p(px(4.0))
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.extras.visibility_open = false;
                s.extras.visibility_closed = Some(std::time::Instant::now());
                cx.notify();
            }));
        for (n, (key, name)) in crate::extras::STATES.into_iter().enumerate() {
            let on = key == state;
            list = list.child(
                div()
                    .id(("visibility", n))
                    .px(px(10.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .text_color(if on { t.title } else { t.text })
                    .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .hover(move |s| s.bg(t.selected))
                    .child(self.visibility_dot(key))
                    .child(self.dictionary.t(name))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.extras.visibility_open = false;
                        let before = std::mem::replace(&mut s.cards.settings["personaState"], json!(key));
                        s.ask("settings:set", json!({ "personaState": key }), cx, move |s, reply, cx| {
                            if !reply.is_object() {
                                s.cards.settings["personaState"] = before;
                                let said = s.dictionary.t("Görünürlük değiştirilemedi.");
                                s.toast(&said, false, cx);
                            }
                        });
                        cx.notify();
                    })),
            );
        }
        out.child(deferred(anchored().snap_to_window_with_margin(gpui::px(8.0)).child(list)).with_priority(2))
    }

    fn visibility_dot(&self, state: &str) -> Div {
        let t = self.theme;
        match state {
            "online" => dot(8.0, t.ok),
            "away" => dot(8.0, t.away),
            _ => div().size(px(8.0)).flex_shrink_0().rounded_full().border_1().border_color(t.muted),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn menu_item(
        &self,
        id: &'static str,
        icon: &'static str,
        color: Rgba,
        name: &str,
        wide: bool,
        compact: bool,
        width: f32,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .relative()
            .h(px(if compact { 34.0 } else { 40.0 }))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .text_size(px(14.0))
            .line_height(px(16.1))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(svg().path(icon).size(px(18.0)).flex_shrink_0().text_color(color))
            .when(wide, |d| d.child(div().w(px(if width > 1080.0 { 128.0 } else { 104.0 })).child(self.dictionary.t(name))))
            .when(!wide, |d| d.justify_center())
    }

    pub fn side_menu(&mut self, collapsed: bool, width: f32, height: f32, compact: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let wide = !collapsed;
        let running = self.jobs_running();
        let status = if running { t.ok } else { t.warn };
        let step = if compact { 37.0 } else { 43.0 };
        let mut nav = div().flex().flex_col().gap(px(3.0)).pt(px(6.0));
        let shown: Vec<Page> = self.menu_pages();
        // the chat has no place in the menu, the toggle stays where it was
        if self.page != Page::Chat {
            self.rail_slot = shown.iter().position(|p| *p == self.page).unwrap_or(self.rail_slot.min(shown.len() - 1));
        }
        let slot = self.rail_slot;
        for page in shown {
            let active = page == self.page;
            let item = self.menu_item(page.id(), page.icon(), if active { t.title } else { t.nav_text }, page.name(), wide, compact, width);
            let item = if active {
                // the icon of the open page carries the mark color
                let icon = div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .pl(px(if wide { 12.0 } else { 13.0 }))
                    .child(svg().path(page.icon()).size(px(18.0)).text_color(t.nav_icon));
                item.bg(t.selected).border_color(t.nav_mark).child(icon)
            } else {
                item.hover(move |s| s.bg(t.hover).text_color(t.title))
            };
            nav = nav.child(item.on_click(cx.listener(move |s, _, _, cx| s.open(page, cx))));
        }
        let white: Rgba = gpui::white().into();
        let out = self
            .menu_item("exit", "exit.svg", white, "Çıkış Yap", wide, compact, width)
            .bg(t.danger)
            .border_color(t.danger)
            .hover(move |s| s.bg(t.danger_hover).border_color(t.danger_hover))
            .on_click(cx.listener(|s, _, _, cx| s.ask_sign_out(cx)));
        nav = nav.child(div().h(gpui::px(1.0)).mx(px(2.0)).my(px(8.0)).bg(t.line)).child(out);

        // The toggle sits next to the open page; Settings has the place after the last one
        let toggle = div()
            .id("rail")
            .absolute()
            .right(px(-19.0))
            // in a low window it stays above the status line
            .top(px((if compact { 20.0 } else { 23.0 } + step * slot as f32).min(height - 180.0)))
            .w(px(19.0))
            .h(px(38.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .occlude()
            // the tab opens into the menu: no line between them
            .child(div().absolute().left(px(-1.0)).top(px(2.0)).bottom(px(2.0)).w(px(3.0)).bg(t.bar))
            .child(svg().path("rail.svg").absolute().inset_0().size_full().text_color(t.bar))
            .child(svg().path("rail-line.svg").absolute().inset_0().size_full().text_color(t.line))
            .child(
                svg().path(if collapsed { "right.svg" } else { "left.svg" }).absolute().left(px(-5.0)).size(px(20.0)).text_color(t.muted),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                s.collapsed = Some(!collapsed);
                cx.notify();
            }));
        let handle = self.selects.handle("menu");
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .when(collapsed, |d| d.w(px(70.0)))
            .px(px(12.0))
            .py(px(16.0))
            .bg(t.bar)
            .border_r_1()
            .border_color(t.line)
            // a low window scrolls the menu instead of pushing it out
            .child(div().id("menu").flex_1().min_h_0().overflow_y_scroll().track_scroll(&handle).child(nav))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(9.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(t.line)
                    .child(dot(7.0, status))
                    .when(wide, |d| {
                        d.child(
                            div()
                                .flex()
                                .gap(px(5.0))
                                .whitespace_nowrap()
                                .child(label(t, self.dictionary.t("Sistem:"), 0.14))
                                .child(label(t, self.dictionary.t(if running { "ÇALIŞIYOR" } else { "HAZIR" }), 0.14).text_color(status)),
                        )
                    }),
            )
            .child(toggle)
    }

    /// The time of day in the form the language writes it.
    pub fn local_time(&self, ms: u64) -> String {
        use chrono::{Local, TimeZone, Timelike};
        let Some(at) = Local.timestamp_millis_opt(ms as i64).single() else { return String::new() };
        let twelve = (at.hour() + 11) % 12 + 1;
        let rest = at.format("%M:%S");
        match self.language.as_str() {
            "en" => format!("{twelve}:{rest} {}", if at.hour() < 12 { "AM" } else { "PM" }),
            "zh" => format!("{}{twelve}:{rest}", if at.hour() < 12 { "上午" } else { "下午" }),
            _ => at.format("%H:%M:%S").to_string(),
        }
    }

    /// Signing out deletes nothing that is kept, and the question says so.
    /// Taking an account off the list deletes what the app keeps of it, so the question names it all.
    fn ask_forget(&mut self, id: String, cx: &mut Context<Self>) {
        let tr = |s: &str| self.dictionary.t(s);
        self.confirm = Some(Confirm {
            tag: "Hesabı Kaldır",
            danger: true,
            title: tr("Bu hesap listeden kaldırılacak"),
            body: format!(
                "{}\n  · {}\n  · {}\n  · {}\n\n{}\n\n{}",
                tr("Silinecekler:"),
                tr("Kayıtlı Steam oturumu (giriş anahtarı)"),
                tr("O hesaba ait saat yükseltici listesi, kuyruk sırası ve başarım geçmişi"),
                tr("O hesaba ait istatistikler"),
                tr("Arka planda çalışan kart toplama ve saat yükseltme işi durdurulur."),
                tr("Steam hesabına hiçbir şey olmaz; istersen tekrar giriş yapabilirsin."),
            ),
            ask: Some(Ask::Forget(id)),
        });
        cx.notify();
    }

    pub fn forget_account(&mut self, id: String, cx: &mut Context<Self>) {
        self.ask("accounts:remove", json!(id), cx, |shell, reply, cx| {
            if reply["ok"] != true {
                let title = shell.dictionary.t("Hesap kaldırılamadı.");
                let body = reply["error"].as_str().map_or_else(String::new, |why| shell.dictionary.t(why));
                shell.confirm = Some(Confirm { tag: "Hata", danger: true, title, body, ask: None });
            }
            shell.read_accounts(cx);
        });
    }

    pub fn ask_sign_out(&mut self, cx: &mut Context<Self>) {
        let tr = |s: &str| self.dictionary.t(s);
        self.confirm = Some(Confirm {
            tag: "Çıkış Yap",
            danger: true,
            title: tr("Bu hesaptan çıkış yapılacak"),
            body: format!(
                "{}\n\n{}",
                tr("Oturum kapatılır ve giriş ekranına dönersin."),
                tr(
                    "Ayarların, saat yükseltici listen, başarım geçmişin ve istatistiklerin SİLİNMEZ; tekrar giriş yaptığında yerinde olur."
                ),
            ),
            ask: Some(Ask::Do("Çıkış Yap", "Çalışan kart toplama ve saat yükseltme işi durur.", |s, cx| {
                s.tell("auth:logout", Value::Null, cx);
            })),
        });
        cx.notify();
    }
}
