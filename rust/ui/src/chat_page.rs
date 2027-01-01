//! The Chat page of src/main/pages/chat.html and js/chat.js: one-to-one friend messages.

use std::collections::HashMap;

use chrono::{Local, TimeZone};
use gpui::{Context, Div, Entity, Focusable, FontWeight, ScrollHandle, Subscription, Window, div, prelude::*};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use serde_json::{Value, json};

use crate::inventory_page::{number, text};
use crate::kit::{self, Room, px};
use crate::overview::fill;
use crate::shell::Shell;
use crate::{images, now_ms};

#[derive(Default)]
pub struct Chat {
    friends: Vec<Value>,
    asked: bool,
    failed: Option<String>,
    loading: bool,
    selected: Option<String>,
    /// Per friend, oldest first
    messages: HashMap<String, Vec<Value>>,
    unread: HashMap<String, u64>,
    /// The conversation on screen is being read, or why it could not be
    reading: bool,
    unreadable: Option<String>,
    typed: u64,
    scroll: ScrollHandle,
}

pub struct ChatInputs {
    search: Entity<InputState>,
    message: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
}

impl ChatInputs {
    pub fn new(search_hint: String, message_hint: String, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint));
        // Enter sends, Shift+Enter breaks the line
        let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5).submit_on_enter(true).placeholder(message_hint));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&message, window, |shell, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift: false, .. } => shell.chat_send(window, cx),
                InputEvent::Change => shell.chat_typing(cx),
                _ => {}
            }),
        ];
        Self { search, message, _subscriptions: subscriptions }
    }
}

fn when(ts: u64) -> String {
    let Some(at) = Local.timestamp_millis_opt(ts as i64).single() else { return String::new() };
    let today = at.date_naive() == Local::now().date_naive();
    at.format(if today { "%H:%M" } else { "%d.%m %H:%M" }).to_string()
}

impl Shell {
    pub fn unread_messages(&self) -> u64 {
        self.chat.unread.values().sum()
    }

    pub fn load_chat(&mut self, cx: &mut Context<Self>) {
        self.chat.asked = true;
        self.chat.loading = true;
        self.chat.failed = None;
        self.ask("engine:connect", Value::Null, cx, |shell, reply, cx| {
            if reply["ok"] != true {
                shell.chat.loading = false;
                shell.chat.failed = Some(reply["error"].as_str().unwrap_or("Bağlı değil.").to_owned());
                return;
            }
            shell.ask("chat:friends", Value::Null, cx, |shell, reply, cx| {
                shell.chat.loading = false;
                if reply["ok"] != true {
                    shell.chat.failed = Some(reply["error"].as_str().unwrap_or("Arkadaş listesi alınamadı.").to_owned());
                    return;
                }
                shell.chat.friends = reply["friends"].as_array().cloned().unwrap_or_default();
                // the friend list does not carry the unread counts
                shell.ask("chat:conversations", Value::Null, cx, |shell, reply, _| {
                    for c in reply["conversationList"].as_array().into_iter().flatten() {
                        shell.chat.unread.insert(text(&c["steamid"]).to_owned(), number(&c["unreadCount"]));
                    }
                });
            });
        });
    }

    fn chat_select(&mut self, id: String, cx: &mut Context<Self>) {
        self.chat.selected = Some(id.clone());
        self.chat.unread.remove(&id);
        self.chat.reading = true;
        self.chat.unreadable = None;
        self.ask("chat:history", json!({ "steamid": id, "itemCount": 50 }), cx, move |shell, reply, cx| {
            // the user may have moved to another person
            if shell.chat.selected.as_deref() != Some(id.as_str()) {
                return;
            }
            shell.chat.reading = false;
            if reply["ok"] != true {
                shell.chat.unreadable = Some(reply["error"].as_str().unwrap_or("Yazışma alınamadı.").to_owned());
                return;
            }
            shell.chat.messages.insert(id.clone(), reply["messageList"].as_array().cloned().unwrap_or_default());
            shell.chat.scroll.scroll_to_bottom();
            shell.ask("chat:read", json!(id), cx, |_, _, _| {});
        });
        cx.notify();
    }

    fn chat_typing(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.chat.selected.clone() else { return };
        if now_ms().saturating_sub(self.chat.typed) > 4000 && !self.chat_inputs.message.read(cx).value().is_empty() {
            self.chat.typed = now_ms();
            self.ask("chat:typing", json!(id), cx, |_, _, _| {});
        }
    }

    fn chat_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.chat_inputs.message.read(cx).value().trim().to_owned();
        let Some(id) = self.chat.selected.clone().filter(|_| !typed.is_empty()) else { return };
        self.chat_inputs.message.update(cx, |input, cx| input.set_value("", window, cx));
        // shown at once; taken back if Steam refuses it
        let sent_at = now_ms();
        self.chat.messages.entry(id.clone()).or_default().push(json!({ "me": true, "textValue": typed, "ts": sent_at }));
        self.chat.scroll.scroll_to_bottom();
        self.ask("chat:send", json!({ "steamid": id, "textValue": typed }), cx, move |shell, reply, cx| {
            if reply["ok"] != true {
                if let Some(list) = shell.chat.messages.get_mut(&id) {
                    list.retain(|m| !(m["me"] == true && m["ts"] == sent_at));
                }
                let why = shell.dictionary.t(reply["error"].as_str().unwrap_or("Mesaj gönderilemedi."));
                shell.toast(&why, false, cx);
            }
        });
        cx.notify();
    }

    /// A friend wrote to the account on screen.
    pub fn chat_heard(&mut self, data: &Value, cx: &mut Context<Self>) {
        let who = data["persona"].as_str().unwrap_or_else(|| text(&data["from"])).to_owned();
        let short = |n: usize| text(&data["message"]).chars().take(n).collect::<String>();
        let replied = if data["replied"] == true { format!("  ·  {}", self.dictionary.t("otomatik yanıtlandı")) } else { String::new() };
        let title = format!("{} · {who}", self.dictionary.t("Steam mesajı"));
        self.push_feed(&title, &format!("{}{replied}", short(140)), "Mesaj", cx);
        self.toast(&short(120), true, cx);
        if text(&data["steamID"]) != self.account_id() {
            return;
        }
        let from = text(&data["from"]).to_owned();
        let open = self.chat.selected.as_deref() == Some(from.as_str());
        if open || self.chat.messages.contains_key(&from) {
            self.chat
                .messages
                .entry(from.clone())
                .or_default()
                .push(json!({ "me": false, "textValue": data["message"], "ts": data["ts"] }));
        }
        if open {
            self.chat.scroll.scroll_to_bottom();
            self.ask("chat:read", json!(from), cx, |_, _, _| {});
        } else {
            *self.chat.unread.entry(from).or_default() += 1;
        }
    }

    pub fn chat_page(&mut self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        if !self.chat.asked {
            self.load_chat(cx);
        }
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let online = self.chat.friends.iter().filter(|f| number(&f["condition"]) > 0).count();
        let head = kit::page_bar(t, room, &tr("Arkadaş Mesajları"), tr("Sohbet")).child(
            div()
                .flex()
                .items_center()
                .gap(px(18.0))
                .child(
                    div().flex().flex_col().items_end().gap(px(4.0)).child(kit::label(t, tr("Çevrimiçi"), 0.14)).child(
                        div()
                            .font_family(kit::MONO)
                            .text_size(px(18.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.ok)
                            .child(online.to_string()),
                    ),
                )
                .child(kit::upright(t, 34.0))
                .child(
                    kit::plain(t, "chat-refresh", "")
                        .gap(px(0.0))
                        .px(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .child(kit::caps(tr("Yenile"), 0.14))
                        .on_click(cx.listener(|s, _, _, cx| s.load_chat(cx))),
                ),
        );
        let friends = self.chat_friends(window, cx).flex_shrink_0().bg(t.bar).border_color(t.line);
        let talk = self.chat_talk(window, cx).flex_1().min_w_0().min_h_0();
        let body = div().flex_1().min_h_0().flex();
        div().flex().flex_col().child(head).child(if room.stacked() {
            // the friends keep a height of their own over the conversation
            body.flex_col().child(friends.w_full().h(px(320.0_f32.min(room.h * 0.4))).border_b_1()).child(talk)
        } else {
            body.child(friends.w(px(room.column(320.0))).h_full().border_r_1()).child(talk)
        })
    }

    fn about_friend(&self, f: &Value) -> String {
        match f["gameEntry"].as_str() {
            Some(game) => game.to_owned(),
            None => self.dictionary.t(if number(&f["condition"]) > 0 { "Çevrimiçi" } else { "Çevrimdışı" }),
        }
    }

    fn face(&self, size: f32, url: &str) -> Div {
        kit::striped(self.theme, 12.0)
            .size(px(size))
            .flex_shrink_0()
            .when(!url.is_empty(), |d| d.child(images::picture(vec![url.to_owned()]).size_full().rounded(px(11.0))))
    }

    fn chat_friends(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let chat = &self.chat;
        let query = self.chat_inputs.search.read(cx).value().trim().to_lowercase();
        let shown: Vec<&Value> =
            chat.friends.iter().filter(|f| query.is_empty() || text(&f["persona"]).to_lowercase().contains(&query)).collect();
        let mut people = div().flex().flex_col().p(px(8.0));
        let note = |said: String, color| div().p(px(14.0)).text_size(px(12.0)).text_color(color).child(said);
        if let Some(why) = &chat.failed {
            people = people.child(note(tr(why), t.bad));
        } else if chat.loading {
            people = people.child(note(tr("Arkadaş listesi alınıyor..."), t.muted));
        } else if shown.is_empty() {
            people = people.child(note(tr(if chat.friends.is_empty() { "Arkadaş bulunamadı." } else { "Sonuç yok." }), t.off));
        }
        for (n, f) in shown.iter().enumerate() {
            let id = text(&f["steamid"]).to_owned();
            let on = chat.selected.as_deref() == Some(id.as_str());
            let unread = chat.unread.get(&id).copied().unwrap_or(0);
            let active = number(&f["condition"]) > 0;
            people = people.child(
                div()
                    .id(("friend", n))
                    .mb(px(3.0))
                    .p(px(8.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(if on { t.accent } else { gpui::transparent_black().into() })
                    .when(on, |d| d.bg(t.selected))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.selected))
                    .text_size(px(12.0))
                    .child(
                        div().relative().size(px(32.0)).flex_shrink_0().child(self.face(32.0, text(&f["avatar"]))).child(
                            div()
                                .absolute()
                                .right(px(-1.0))
                                .bottom(px(-1.0))
                                .size(px(9.0))
                                .rounded_full()
                                .border_2()
                                .border_color(t.bar)
                                .bg(if active { t.ok } else { t.off }),
                        ),
                    )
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
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if active { t.title } else { t.muted })
                                    .child(text(&f["persona"]).to_owned()),
                            )
                            .child(div().truncate().text_color(t.muted).child(self.about_friend(f))),
                    )
                    .when(unread > 0, |d| {
                        d.child(
                            div()
                                .h(px(18.0))
                                .min_w(px(18.0))
                                .px(px(5.0))
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(t.button)
                                .font_family(kit::MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.button_text)
                                .child(unread.to_string()),
                        )
                    })
                    .on_click(cx.listener(move |s, _, _, cx| s.chat_select(id.clone(), cx))),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(10.0))
                    .border_b_1()
                    .border_color(t.line)
                    .child(
                        div().flex().items_center().justify_between().child(kit::label(t, tr("Arkadaşlar"), 0.16)).child(
                            div()
                                .font_family(kit::MONO)
                                .text_size(px(12.0))
                                .text_color(t.off)
                                .child(fill(tr("# kişi"), &[shown.len().to_string()])),
                        ),
                    )
                    .child(kit::search_field(t, &self.chat_inputs.search, window, cx)),
            )
            .child(kit::scroll("friends", &self.selects.handle("friends"), people).flex_1())
    }

    fn chat_talk(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let chat = &self.chat;
        let person = chat.selected.as_deref().and_then(|id| chat.friends.iter().find(|f| f["steamid"] == id));
        let mut talk = div().px(px(22.0)).py(px(18.0)).flex().flex_col().gap(px(10.0));
        let note = |said: String, color| div().text_size(px(12.0)).text_color(color).child(said);
        if let Some(id) = &chat.selected {
            let list = chat.messages.get(id).map(Vec::as_slice).unwrap_or_default();
            if let Some(why) = &chat.unreadable {
                talk = talk.child(note(tr(why), t.bad));
            } else if chat.reading {
                talk = talk.child(note(tr("Yazışma yükleniyor..."), t.muted));
            } else if list.is_empty() {
                talk = talk.child(note(tr("Henüz mesaj yok. İlk mesajı sen yaz."), t.off));
            }
            for m in list {
                let mine = m["me"] == true;
                talk = talk.child(
                    div().w_full().flex().flex_shrink_0().when(mine, |d| d.justify_end()).child(
                        div()
                            .max_w(gpui::relative(0.7))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .map(|d| if mine { d.items_end() } else { d.items_start() })
                            .child(
                                div()
                                    .max_w_full()
                                    .px(px(13.0))
                                    .py(px(9.0))
                                    .rounded(px(12.0))
                                    .border_1()
                                    .text_size(px(13.0))
                                    .line_height(gpui::relative(1.45))
                                    .map(|d| {
                                        if mine {
                                            d.bg(t.own_bubble).border_color(t.brand_line).text_color(t.title)
                                        } else {
                                            d.bg(t.boxed).border_color(t.line_strong).text_color(t.text)
                                        }
                                    })
                                    .child(text(&m["textValue"]).to_owned()),
                            )
                            .child(div().font_family(kit::MONO).text_size(px(12.0)).text_color(t.off).child(when(number(&m["ts"])))),
                    ),
                );
            }
        }
        let profile = chat.selected.clone();
        let (open, focused) = (chat.selected.is_some(), self.chat_inputs.message.focus_handle(cx).is_focused(window));
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(64.0))
                    .px(px(22.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(12.0))
                    .bg(t.bar)
                    .border_b_1()
                    .border_color(t.line)
                    .child(self.face(36.0, person.map_or("", |f| text(&f["avatar"]))))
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
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.title)
                                    .child(person.map_or_else(|| tr("Kişi seçilmedi"), |f| text(&f["persona"]).to_owned())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(t.muted)
                                    .child(person.map_or_else(|| tr("Soldan bir arkadaş seç"), |f| self.about_friend(f))),
                            ),
                    )
                    .when_some(profile, |d, id| {
                        d.child(
                            kit::plain(t, "chat-profile", tr("Profili Aç"))
                                .px(px(14.0))
                                .on_click(move |_, _, cx| cx.open_url(&format!("https://steamcommunity.com/profiles/{id}"))),
                        )
                    }),
            )
            .child(kit::scroll("messages", &chat.scroll, talk).flex_1())
            .child(
                div()
                    .px(px(22.0))
                    .py(px(14.0))
                    .flex()
                    .flex_shrink_0()
                    .items_end()
                    .gap(px(10.0))
                    .bg(t.bar)
                    .border_t_1()
                    .border_color(t.line)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .rounded(px(12.0))
                            .bg(t.boxed)
                            .border_1()
                            .border_color(if focused { t.focus } else { t.field })
                            .text_color(t.title)
                            .child(kit::textarea(&self.chat_inputs.message, 13.0).disabled(!open)),
                    )
                    .child(
                        kit::primary(t, "chat-send", tr("Gönder"), open)
                            .px(px(22.0))
                            .when(open, |d| d.on_click(cx.listener(|s, _, window, cx| s.chat_send(window, cx)))),
                    ),
            )
    }
}
