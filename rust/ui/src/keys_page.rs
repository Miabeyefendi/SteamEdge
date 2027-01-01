//! The Keys page of src/main/pages/keys.html and js/keys.js. The queue itself runs in the engine.

use gpui::{Context, Div, Entity, Focusable, FontWeight, Window, div, prelude::*};
use gpui_component::input::TextareaState;
use serde_json::{Value, json};

use crate::confirm::{Ask, Confirm};
use crate::inventory_page::{number, text};
use crate::kit::{self, Room, px};
use crate::overview::fill;
use crate::shell::Shell;
use crate::{money, now_ms};

#[derive(Default)]
pub struct Keys {
    state: Value,
    asked: bool,
    note: String,
}

pub struct KeysInputs {
    text: Entity<TextareaState>,
}

impl KeysInputs {
    pub fn new(window: &mut Window, cx: &mut Context<Shell>) -> Self {
        Self { text: cx.new(|cx| TextareaState::new(window, cx).rows(6)) }
    }
}

fn label(status: &str) -> &'static str {
    match status {
        "used" => "Etkinleştirildi",
        "claimed" => "Hesaba eklendi",
        "notGranted" => "Lisans verilmedi",
        "owned" => "Zaten sahipsin",
        "region" => "Bölge kilitli",
        "invalid" => "Geçersiz anahtar",
        "duplicate" => "Daha önce kullanılmış",
        "needsBase" => "Ana oyun gerekli",
        _ => "Reddedildi",
    }
}

impl Shell {
    pub fn load_keys(&mut self, cx: &mut Context<Self>) {
        self.keys.asked = true;
        self.ask("keys:state", Value::Null, cx, |shell, reply, _| shell.keys.state = reply);
    }

    pub fn keys_changed(&mut self, data: &Value) {
        self.keys.state = data.clone();
    }

    fn keys_send(&mut self, channel: &'static str, arg: Value, cx: &mut Context<Self>) {
        self.ask(channel, arg, cx, |shell, _, cx| shell.load_keys(cx));
    }

    fn keys_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.keys_inputs.text.read(cx).value().to_string();
        if typed.trim().is_empty() {
            return;
        }
        self.keys_inputs.text.update(cx, |input, cx| input.set_value("", window, cx));
        self.ask("keys:add", json!(typed), cx, |shell, reply, cx| {
            if reply["ok"] != true {
                let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Anahtarlar eklenemedi."));
                shell.toast(&why, false, cx);
                return;
            }
            let bits: Vec<String> = [
                ("added", "# anahtar kuyruğa eklendi."),
                ("duplicates", "# tanesi zaten kayıtlıydı."),
                ("invalid", "# satırda anahtar bulunamadı."),
            ]
            .into_iter()
            .filter(|(key, _)| number(&reply[*key]) > 0)
            .map(|(key, said)| fill(shell.dictionary.t(said), &[number(&reply[key]).to_string()]))
            .collect();
            shell.keys.note = bits.join(" ");
            shell.load_keys(cx);
        });
    }

    pub fn clear_key_queue(&mut self, cx: &mut Context<Self>) {
        self.keys_send("keys:clear", json!("queue"), cx);
    }

    fn ask_clear_keys(&mut self, cx: &mut Context<Self>) {
        let tr = |s: &str| self.dictionary.t(s);
        self.confirm = Some(Confirm {
            tag: "Anahtarlar",
            danger: true,
            title: tr("Kuyruk temizlensin mi?"),
            body: tr("Henüz denenmemiş anahtarlar listeden kaldırılır."),
            ask: Some(Ask::Do("Temizle", "", |s, cx| s.clear_key_queue(cx))),
        });
        cx.notify();
    }

    pub fn keys_page(&mut self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        if !self.keys.asked {
            self.load_keys(cx);
        }
        let head = self.keys_head(room);
        let add = self.keys_add_box(window, cx);
        let (queue, results) = (self.keys_queue(cx), self.keys_results(cx));
        let t = self.theme;
        let column = |d: Div| {
            d.flex()
                .flex_col()
                .flex_shrink_0()
                .bg(t.bar)
                .map(|d| if room.narrow() { d.w_full() } else { d.w(px(430.0)).border_r_1().border_color(t.line) })
        };
        let (bar, list) = queue;
        let (results_bar, results) = results;
        if room.stacked() {
            let left = column(div()).child(add).child(bar).child(list);
            let inside = div().flex().flex_col().child(left).child(results_bar).child(results);
            return div().flex().flex_col().child(head).child(kit::scroll("keys", &self.selects.handle("keys"), inside).flex_1());
        }
        let left = column(div())
            .min_h_0()
            .child(add.flex_shrink_0())
            .child(bar)
            .child(kit::scroll("key-queue", &self.selects.handle("key-queue"), list).flex_1());
        let right = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(results_bar)
            .child(kit::scroll("key-results", &self.selects.handle("key-results"), results).flex_1());
        div().flex().flex_col().child(head).child(div().flex_1().min_h_0().flex().child(left).child(right))
    }

    fn key_list(&self, key: &str) -> &[Value] {
        self.keys.state[key].as_array().map(Vec::as_slice).unwrap_or_default()
    }

    /// How long the queue still waits for Steam.
    fn keys_waiting(&self) -> u64 {
        if self.keys.state["running"] == true { number(&self.keys.state["pausedUntil"]).saturating_sub(now_ms()) } else { 0 }
    }

    fn keys_head(&self, room: Room) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let used = number(&self.keys.state["usedCount"]);
        let refused = number(&self.keys.state["resultCount"]).saturating_sub(used);
        let (pill, color) = if self.keys_waiting() > 0 {
            ("Bekliyor", t.warn)
        } else if self.keys.state["running"] == true {
            ("Çalışıyor", t.ok)
        } else {
            ("Beklemede", t.muted)
        };
        let figure = |label: &str, value: String, color| {
            div().flex().flex_col().gap(px(4.0)).child(kit::label(t, tr(label), 0.14)).child(
                div()
                    .font_family(kit::MONO)
                    .text_size(px(16.0))
                    .line_height(px(21.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(value),
            )
        };
        kit::page_bar(t, room, &tr("Arka Planda Etkinleştirme"), tr("Anahtarlar")).child(
            div()
                .flex()
                .items_center()
                .gap(px(if room.narrow() { 16.0 } else { 26.0 }))
                .child(figure("Bekleyen", self.key_list("queue").len().to_string(), t.warn))
                .child(figure("Etkinleştirilen", used.to_string(), t.ok))
                .child(figure("Reddedilen", refused.to_string(), t.bad))
                .child(kit::upright(t, 34.0))
                .child(
                    div()
                        .h(px(26.0))
                        .px(px(12.0))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .rounded_full()
                        .border_1()
                        .border_color(color)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .whitespace_nowrap()
                        .child(kit::caps(tr(pill), 0.12)),
                ),
        )
    }

    fn keys_add_box(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let forward = self.cards.settings["keyForwardOwned"] == true;
        let focused = self.keys_inputs.text.focus_handle(cx).is_focused(window);
        let empty = self.keys_inputs.text.read(cx).value().is_empty();
        let small = |color, text: String| div().text_size(px(12.0)).line_height(gpui::relative(1.5)).text_color(color).child(text);
        div()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .border_b_1()
            .border_color(t.line)
            .child(kit::label(t, tr("Anahtar Ekle"), 0.16))
            .child(
                div()
                    .relative()
                    .h(px(150.0))
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .bg(t.boxed)
                    .border_1()
                    .border_color(if focused { t.focus } else { t.field })
                    .text_color(t.title)
                    // the hint of the input itself stays on one line
                    .when(empty, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .px(px(12.0))
                                .py(px(10.0))
                                .font_family(kit::MONO)
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(t.off)
                                .child(tr("Anahtarları buraya yapıştır. Her satırda bir anahtar, oyun adı ve anahtar ya da ücretsiz bir oyunun Steam mağaza bağlantısı.")),
                        )
                    })
                    .child(kit::textarea(&self.keys_inputs.text, 12.0).h(px(148.0)).font_family(kit::MONO)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(small(t.muted, self.keys.note.clone()).flex_1().min_w_0())
                    .child(
                        kit::primary(t, "key-add", "", true)
                            .gap(px(0.0))
                            .px(px(18.0))
                            .child(kit::caps(tr("Kuyruğa Ekle"), 0.12))
                            .on_click(cx.listener(|s, _, window, cx| s.keys_add(window, cx))),
                    ),
            )
            .child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.boxed)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.title)
                                    .child(tr("Zaten sahip olunan oyunun anahtarını ilet")),
                            )
                            .child(small(t.muted, tr("Hesapta oyun zaten varsa anahtar, bağlı sıradaki hesapta denenir"))),
                    )
                    .child(
                        kit::switch(t, "key-forward", forward)
                            .on_click(cx.listener(move |s, _, _, cx| s.change_setting("keyForwardOwned", json!(!forward), cx))),
                    ),
            )
            .child(small(
                t.off,
                tr("Steam saatte yaklaşık 50 anahtara izin verir. Sınıra gelince kuyruk bir saat bekler ve kendiliğinden sürer; uygulamayı açık bırakman yeter."),
            ))
    }

    /// The strip with the buttons, and the keys that wait.
    fn keys_queue(&self, cx: &mut Context<Self>) -> (Div, Div) {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let queue = self.key_list("queue");
        let (running, empty) = (self.keys.state["running"] == true, queue.is_empty());
        let buttons = div()
            .flex()
            .gap(px(8.0))
            .when(!running, |d| {
                d.child(
                    kit::outlined(t, "key-start", tr("Başlat"), t.info)
                        .when(empty, |d| d.opacity(0.4).cursor_default())
                        .when(!empty, |d| d.on_click(cx.listener(|s, _, _, cx| s.keys_send("keys:start", json!(false), cx)))),
                )
            })
            .when(running, |d| {
                d.child(
                    kit::small_danger(t, "key-stop", tr("Durdur"))
                        .font_weight(FontWeight::BOLD)
                        .on_click(cx.listener(|s, _, _, cx| s.keys_send("keys:stop", Value::Null, cx))),
                )
            })
            .child(kit::outlined(t, "key-clear", tr("Kuyruğu Temizle"), t.muted).border_color(t.line_strong).on_click(cx.listener(
                move |s, _, _, cx| {
                    if !empty {
                        s.ask_clear_keys(cx);
                    }
                },
            )));
        let waiting = self.keys_waiting();
        let banner = if waiting > 0 {
            let s = (waiting + 500) / 1000;
            let clock =
                if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
            Some((fill(tr("Steam hız sınırına takıldı; # sonra devam edilecek."), &[clock]), true))
        } else {
            self.keys.state["error"].as_str().map(|e| (tr(e), false))
        };
        let bar = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(
                div()
                    .px(px(14.0))
                    .py(px(12.0))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .border_b_1()
                    .border_color(t.line)
                    .child(kit::label(t, tr("Anahtar Kuyruğu"), 0.16))
                    .child(buttons),
            )
            .when_some(banner, |d, (said, retry)| {
                d.child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .border_b_1()
                        .border_color(t.line)
                        .bg(gpui::Rgba { a: 0.1, ..t.warn })
                        .text_size(px(12.0))
                        .line_height(gpui::relative(1.5))
                        .text_color(t.warn)
                        .child(div().flex_1().min_w_0().child(said))
                        .when(retry, |d| {
                            d.child(
                                kit::outlined(t, "key-now", tr("Şimdi Dene"), t.warn)
                                    .on_click(cx.listener(|s, _, _, cx| s.keys_send("keys:start", json!(true), cx))),
                            )
                        }),
                )
            });
        let mut list = div().flex().flex_col().px(px(14.0)).py(px(8.0)).text_size(px(12.0));
        if empty {
            list = list.child(div().py(px(28.0)).text_center().text_color(t.off).child(tr("Kuyruk boş.")));
        }
        for (n, q) in queue.iter().enumerate() {
            list = list.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .child(div().w(px(26.0)).flex_shrink_0().font_family(kit::MONO).text_color(t.off).child(format!("#{}", n + 1)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .truncate()
                                    .font_family(kit::MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.title)
                                    .child(text(&q["key"]).to_owned()),
                            )
                            .when(!text(&q["name"]).is_empty(), |d| {
                                d.child(div().truncate().text_color(t.muted).child(text(&q["name"]).to_owned()))
                            }),
                    ),
            );
        }
        (bar, list)
    }

    fn keys_results(&self, cx: &mut Context<Self>) -> (Div, Div) {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let results = self.key_list("results");
        let bar = div()
            .px(px(22.0))
            .py(px(12.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .border_b_1()
            .border_color(t.line)
            .child(kit::label(t, tr("Sonuçlar"), 0.16))
            .child(
                kit::outlined(t, "key-forget", tr("Sonuçları Temizle"), t.muted)
                    .border_color(t.line_strong)
                    .on_click(cx.listener(|s, _, _, cx| s.keys_send("keys:clear", json!("results"), cx))),
            );
        let mut done = div().flex().flex_col().px(px(22.0)).py(px(6.0)).text_size(px(12.0));
        if results.is_empty() {
            done = done.child(div().py(px(48.0)).text_center().text_color(t.off).child(tr("Henüz sonuç yok.")));
        }
        for r in results {
            let status = text(&r["status"]);
            let color = match status {
                "used" | "claimed" => t.ok,
                "notGranted" | "owned" | "duplicate" | "needsBase" => t.warn,
                _ => t.bad,
            };
            let said = if status == "other" { fill(tr("Reddedildi (kod #)"), &[r["detail"].to_string()]) } else { tr(label(status)) };
            let games: Vec<&str> = r["packages"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let games = if games.is_empty() { text(&r["name"]).to_owned() } else { games.join(", ") };
            let title = if games.is_empty() { text(&r["key"]).to_owned() } else { games };
            done = done.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(12.0))
                    .py(px(9.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .child(kit::dot(7.0, color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(title))
                            .child(div().truncate().font_family(kit::MONO).text_color(t.off).child(text(&r["key"]).to_owned()))
                            .when(!text(&r["forwardedTo"]).is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_color(t.info)
                                        .child(fill(tr("# hesabında denenecek."), &[text(&r["forwardedTo"]).to_owned()])),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(color)
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(color)
                            .whitespace_nowrap()
                            .child(kit::caps(said, 0.08)),
                    )
                    .child(
                        div()
                            .w(px(84.0))
                            .flex_shrink_0()
                            .text_right()
                            .whitespace_nowrap()
                            .font_family(kit::MONO)
                            .text_color(t.muted)
                            .child(money::clock(number(&r["ts"]), self.language == "en")),
                    ),
            );
        }
        (bar, done)
    }
}
