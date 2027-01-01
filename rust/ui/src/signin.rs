//! The sign-in screen of src/login/login.html, a box for each account: QR code, or name and password with a Steam Guard code.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use gpui::{
    Animation, AnimationExt as _, BoxShadow, Context, Div, Entity, Focusable, FontWeight, Image, ImageFormat, Subscription, Transformation,
    Window, div, img, percentage, prelude::*, rgb, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use serde_json::{Value, json};

use crate::kit::{self, MONO, px};
use crate::shell::Shell;
use crate::theme::Theme;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Qr,
    Password,
}

/// The box of the account that opens when it signs in.
const MAIN: &str = "0";
/// The box in which a saved account signs in again (engine/login.rs).
const AGAIN: &str = "relogin";

pub struct SignIn {
    boxes: Vec<SignBox>,
    /// Slot numbers are not used twice
    next: usize,
    /// The name of the account that signs in again
    again: Option<String>,
}

struct SignBox {
    slot: String,
    /// The name of the account that signed in and when; an added box stays with its success
    done: Option<(String, Instant)>,
    way: Way,
    name: Entity<InputState>,
    password: Entity<InputState>,
    code: Entity<InputState>,
    qr: Option<Arc<Image>>,
    needs_code: bool,
    /// The code comes by e-mail, not from the phone
    by_mail: bool,
    status: String,
    failed: bool,
    _enter: [Subscription; 3],
}

impl SignBox {
    fn new(slot: &str, hints: [String; 2], window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let [hint, code_hint] = hints;
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let password = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("••••••••••"));
        let code = cx.new(|cx| InputState::new(window, cx).placeholder(code_hint.to_uppercase()));
        // Enter goes on: from the name to the password, from there to Steam
        let next = password.clone();
        let (by_password, by_code) = (slot.to_owned(), slot.to_owned());
        let entered = |event: &InputEvent| matches!(event, InputEvent::PressEnter { .. });
        let enter = [
            cx.subscribe_in(&name, window, move |_, _, event: &InputEvent, window, cx| {
                if entered(event) {
                    next.update(cx, |input, cx| input.focus(window, cx));
                }
            }),
            cx.subscribe_in(&password, window, move |shell: &mut Shell, _, event: &InputEvent, _, cx| {
                if entered(event) {
                    shell.submit_sign_in(by_password.clone(), cx);
                }
            }),
            cx.subscribe_in(&code, window, move |shell: &mut Shell, _, event: &InputEvent, _, cx| {
                if entered(event) {
                    shell.submit_sign_in(by_code.clone(), cx);
                }
            }),
        ];
        Self {
            slot: slot.to_owned(),
            done: None,
            way: Way::Qr,
            name,
            password,
            code,
            qr: None,
            needs_code: false,
            by_mail: false,
            status: String::new(),
            failed: false,
            _enter: enter,
        }
    }
}

impl SignIn {
    pub fn new(hints: [String; 2], window: &mut Window, cx: &mut Context<Shell>) -> Self {
        Self { boxes: vec![SignBox::new(MAIN, hints, window, cx)], next: 1, again: None }
    }

    /// The screen of one saved account: its name is known, only the password is typed.
    pub fn again(name: &str, hints: [String; 2], window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let only = SignBox::new(AGAIN, hints, window, cx);
        only.name.update(cx, |input, cx| input.set_value(name.to_owned(), window, cx));
        Self { boxes: vec![only], next: 1, again: Some(name.to_owned()) }
    }

    pub fn is_again(&self) -> bool {
        self.again.is_some()
    }

    pub fn first_slot(&self) -> String {
        self.boxes[0].slot.clone()
    }

    fn find(&mut self, slot: &str) -> Option<&mut SignBox> {
        self.boxes.iter_mut().find(|b| b.slot == slot)
    }

    /// A message of the engine about one of the boxes. True: the main account is in.
    pub fn heard(&mut self, channel: &str, data: &Value) -> bool {
        let slot = data["slotId"].as_str().unwrap_or(MAIN).to_owned();
        let Some(one) = self.find(&slot) else { return false };
        let text = data["message"].as_str().unwrap_or_default().to_owned();
        match channel {
            "auth:qr" => {
                one.qr = data["image"]
                    .as_str()
                    .and_then(|url| url.split_once(','))
                    .and_then(|(_, body)| BASE64_STANDARD.decode(body).ok())
                    .map(|svg| Arc::new(Image::from_bytes(ImageFormat::Svg, svg)));
                (one.status, one.failed) = ("Kodu Steam uygulamasıyla okut.".into(), false);
            }
            "auth:status" => (one.status, one.failed) = (text, false),
            "auth:error" => (one.status, one.failed) = (text, true),
            "auth:guard" => {
                (one.needs_code, one.by_mail) = (true, data["email"] == true);
                (one.status, one.failed) = ("Doğrulama kodu gerekli.".into(), false);
            }
            "auth:authenticated" => {
                one.done = Some((data["accountName"].as_str().unwrap_or_default().to_owned(), Instant::now()));
                return slot == MAIN;
            }
            _ => {}
        }
        false
    }
}

impl Shell {
    pub fn show_qr(&mut self, slot: String, cx: &mut Context<Self>) {
        if let Some(one) = self.sign_in.as_mut().and_then(|s| s.find(&slot)) {
            (one.way, one.qr, one.needs_code, one.failed) = (Way::Qr, None, false, false);
            one.status = "QR kodu alınıyor...".into();
        }
        self.tell("auth:startQR", json!({ "slotId": slot }), cx);
    }

    fn show_password(&mut self, slot: String, cx: &mut Context<Self>) {
        if let Some(one) = self.sign_in.as_mut().and_then(|s| s.find(&slot)) {
            (one.way, one.failed) = (Way::Password, false);
            one.status.clear();
        }
        self.tell("auth:cancel", json!({ "slotId": slot }), cx);
    }

    fn submit_sign_in(&mut self, slot: String, cx: &mut Context<Self>) {
        let Some(one) = self.sign_in.as_mut().and_then(|s| s.find(&slot)) else { return };
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let (name, password, code, needs_code) = (value(&one.name), value(&one.password), value(&one.code), one.needs_code);
        let (said, failed) = match needs_code {
            true if code.trim().is_empty() => ("Kodu gir.", true),
            true => ("Kod gönderiliyor...", false),
            false if name.trim().is_empty() || password.is_empty() => ("Kullanıcı adı ve parola gerekli.", true),
            false => ("Bağlanılıyor...", false),
        };
        (one.status, one.failed) = (said.into(), failed);
        cx.notify();
        if failed {
            return;
        }
        if needs_code {
            self.tell("auth:submitGuard", json!({ "slotId": slot, "code": code.trim() }), cx);
        } else {
            self.tell("auth:startCredentials", json!({ "slotId": slot, "accountName": name.trim(), "password": password }), cx);
        }
    }

    /// What stands in the empty boxes of the name and the code.
    pub fn sign_in_hints(&self) -> [String; 2] {
        ["steam kullanıcı adı", "kod"].map(|text| self.dictionary.t(text))
    }

    fn add_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hints = self.sign_in_hints();
        let Some(sign_in) = &mut self.sign_in else { return };
        let slot = sign_in.next.to_string();
        sign_in.next += 1;
        sign_in.boxes.push(SignBox::new(&slot, hints, window, cx));
        // up to three boxes stand side by side, the others are scrolled to
        let wanted = px(360.0 + sign_in.boxes.len().min(3) as f32 * 352.0 + 96.0 + 64.0);
        let now = window.viewport_size();
        if now.width < wanted && !window.is_maximized() && !window.is_fullscreen() {
            window.resize(gpui::size(wanted, now.height));
        }
        self.show_qr(slot, cx);
    }

    fn remove_box(&mut self, slot: String, cx: &mut Context<Self>) {
        if let Some(sign_in) = &mut self.sign_in {
            sign_in.boxes.retain(|b| b.slot != slot);
        }
        self.tell("auth:cancel", json!({ "slotId": slot }), cx);
        cx.notify();
    }

    pub fn sign_in_screen(&self, width: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let t: Theme = self.theme;
        let Some(sign_in) = &self.sign_in else { return div() };
        let tr = |text: &str| self.dictionary.t(text);
        let bold = |size: f32| div().text_size(px(size)).font_weight(FontWeight::BOLD);
        let many = sign_in.next > 1;
        let mut row = div().flex();
        for (at, one) in sign_in.boxes.iter().enumerate() {
            row = row.child(self.sign_in_box(at, one, sign_in.again.as_deref(), window, cx));
        }
        if many {
            row = row.child(
                div()
                    .id("add-box")
                    .w(px(96.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .border_l_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .text_color(t.off)
                    .hover(move |s| s.text_color(t.title))
                    .child(svg().path("plus.svg").size(px(20.0)).text_color(t.off))
                    .child(bold(11.0).child(kit::caps(tr("Ekle"), 0.08)))
                    .on_click(cx.listener(|s, _, window, cx| s.add_box(window, cx))),
            );
        }
        let fact = |name: &str, value: String, color| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(kit::label(t, tr(name), 0.14).text_color(t.off))
                .child(bold(13.0).font_family(MONO).text_color(color).child(value))
        };
        let brand = div()
            .w(px(360.0))
            .flex_shrink_0()
            .px(px(36.0))
            .py(px(40.0))
            .flex()
            .flex_col()
            .justify_between()
            .rounded_l(px(11.0))
            .bg(t.bar)
            .child(
                div().flex().items_center().gap(px(12.0)).child(img(t.logo).h(px(48.0)).w(px(99.0))).child(
                    bold(17.0)
                        .flex()
                        .child(div().text_color(t.title).child(kit::spaced("Steam", -0.01)))
                        .child(div().text_color(t.accent).child(kit::spaced("Edge", -0.01))),
                ),
            )
            .child(
                div()
                    .my(px(40.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(kit::label(t, tr("Steam Masaüstü Konsolu"), 0.18))
                    .child(
                        bold(28.0)
                            .line_height(gpui::relative(1.1))
                            .text_color(t.title)
                            .child(kit::spaced(tr("Kart, saat, başarım ve pazar - hepsi tek konsolda."), -0.02)),
                    )
                    .child(
                        div()
                            .max_w(px(270.0))
                            .text_size(px(13.0))
                            .line_height(gpui::relative(1.6))
                            .text_color(t.muted)
                            .child(tr("Oturumunu aç, işini kur ve arka planda çalıştır. Steam istemcisi gerekmez.")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(22.0))
                    .child(fact("Sürüm", format!("v{}", env!("CARGO_PKG_VERSION")), t.title))
                    .child(div().w(px(1.0)).bg(t.line))
                    .child(fact("Motor", "HEADLESS".into(), t.ok)),
            );
        let again = sign_in.again.is_some();
        let card = div()
            .flex()
            .max_w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(t.line_strong)
            .bg(t.boxed)
            .shadow(vec![BoxShadow {
                color: gpui::rgba(0x5624B32E).into(),
                offset: gpui::point(gpui::px(0.0), gpui::px(0.0)),
                blur_radius: px(40.0),
                spread_radius: gpui::px(0.0),
                inset: false,
            }])
            .when(!again, |d| d.child(brand))
            .child(row.id("sign-in-boxes").overflow_x_scroll().when(!again, |d| d.max_w(px(width - 460.0))));
        let below = div()
            .flex()
            .flex_shrink_0()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .pb(px(22.0))
            .when(!again && !many, |d| {
                d.child(div().text_size(px(12.0)).text_color(t.off).child(tr("Birden fazla hesabın mı var?"))).child(
                    bold(11.0)
                        .id("first-add")
                        .cursor_pointer()
                        .text_color(t.text)
                        .child(kit::caps(format!("+ {}", tr("Hesap Ekle")), 0.1))
                        .on_click(cx.listener(|s, _, window, cx| s.add_box(window, cx))),
                )
            })
            .when(self.can_leave_sign_in(), |d| {
                d.child(
                    div()
                        .id("back")
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(t.off)
                        .hover(move |s| s.text_color(t.text))
                        .child(tr("Vazgeç"))
                        .on_click(cx.listener(|s, _, _, cx| s.leave_sign_in(cx))),
                )
            });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("signin")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(div().min_h_full().p(px(32.0)).flex().items_center().justify_center().child(card)),
            )
            .child(below)
    }

    fn sign_in_box(&self, at: usize, one: &SignBox, again: Option<&str>, window: &Window, cx: &mut Context<Self>) -> Div {
        let t: Theme = self.theme;
        let tr = |text: &str| self.dictionary.t(text);
        // the main account has the color of the app, each added one its own
        let color = match (at, at.wrapping_sub(1) % 6) {
            (0, _) => t.accent,
            (_, 0) => t.info,
            (_, 1) => t.warn,
            (_, 2) => t.title,
            (_, 3) => t.danger,
            (_, 4) => rgb(0xEC4899),
            _ => rgb(0x22D3EE),
        };
        let tag = match (again, at) {
            (Some(name), _) => div().flex().child(kit::caps(tr("Yeniden giriş"), 0.18)).child(format!(" · {name}")),
            (None, 0) => div().child(kit::caps(tr("Ana Hesap"), 0.18)),
            (None, _) => div().child(kit::caps(tr("Ek Hesap #").replace('#', &(at + 1).to_string()), 0.18)),
        };
        let slot = one.slot.clone();
        let panel = div()
            .relative()
            .w(px(352.0))
            .flex_shrink_0()
            .px(px(36.0))
            .py(px(44.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .border_l_1()
            .border_color(t.line)
            .when(at > 0, |d| {
                d.child(
                    div().absolute().top(px(14.0)).right(px(14.0)).child(
                        kit::button(("remove", at), 26.0, 0.0)
                            .w(px(26.0))
                            .border_color(t.line_strong)
                            .hover(move |s| s.border_color(t.bad))
                            .child(svg().path("close.svg").size(px(11.0)).text_color(t.muted))
                            .on_click(cx.listener(move |s, _, _, cx| s.remove_box(slot.clone(), cx))),
                    ),
                )
            })
            .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(color).child(tag));
        if let Some((name, since)) = &one.done {
            let small = || div().text_size(px(12.0)).text_center();
            return panel.child(if since.elapsed().as_millis() < 800 {
                let said = format!("{name} - {}", tr("giriş başarılı, hazırlanıyor..."));
                div().flex().flex_col().items_center().gap(px(12.0)).child(turning(t, at)).child(small().text_color(t.muted).child(said))
            } else {
                let note = if again.is_some() { "Oturum yenilendi, hesap bağlanıyor." } else { "Bu hesap eklendi." };
                div()
                    .px(px(6.0))
                    .py(px(18.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(svg().path("done.svg").size(px(34.0)).text_color(t.ok))
                    .child(div().text_size(px(13.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(format!("✓ {name}")))
                    .child(small().text_color(t.off).child(tr(note)))
            });
        }
        let way = |id: &'static str, name: &str, on: bool| {
            kit::button((id, at), 28.0, 0.0)
                .flex_1()
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .border_color(gpui::transparent_black())
                .text_color(t.muted)
                .when(on, |d| d.bg(color).text_color(t.button_text))
                .child(kit::caps(tr(name), 0.08))
        };
        let (to_qr, to_password, refresh, submit) = (one.slot.clone(), one.slot.clone(), one.slot.clone(), one.slot.clone());
        let ways = div()
            .p(px(4.0))
            .flex()
            .gap(px(4.0))
            .rounded(px(12.0))
            .bg(t.bg)
            .border_1()
            .border_color(t.line_strong)
            .child(way("way-qr", "QR Kod", one.way == Way::Qr).on_click(cx.listener(move |s, _, _, cx| s.show_qr(to_qr.clone(), cx))))
            .child(
                way("way-password", "Parola", one.way == Way::Password)
                    .on_click(cx.listener(move |s, _, _, cx| s.show_password(to_password.clone(), cx))),
            );
        let field = |label: &str, icon: &'static str, input: &Entity<InputState>| {
            let focused = input.focus_handle(cx).is_focused(window);
            div().flex().flex_col().gap(px(7.0)).child(kit::label(t, tr(label), 0.14).ml(px(2.0))).child(
                kit::field(t, 42.0, focused)
                    .bg(t.bg)
                    .pl(px(13.0))
                    .child(svg().path(icon).size(px(14.0)).flex_shrink_0().text_color(t.muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(input).appearance(false).text_size(px(13.0)).h(px(40.0)).pl(px(11.0)).pr(px(14.0))),
                    ),
            )
        };
        let form = match one.way {
            Way::Qr => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(
                    // the code stays black on white in both themes, or a phone cannot read it
                    div()
                        .size(px(196.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(t.line_strong)
                        .bg(rgb(0xFFFFFF))
                        .child(match one.qr.clone() {
                            Some(image) => img(image).size(px(194.0)).rounded(px(11.0)).into_any_element(),
                            None => turning(t, at).into_any_element(),
                        }),
                )
                .child(
                    div()
                        .max_w(px(246.0))
                        .text_size(px(12.0))
                        .line_height(gpui::relative(1.6))
                        .text_center()
                        .text_color(t.muted)
                        .child(tr("Steam mobil uygulamasında Steam Guard sekmesini aç, tarama simgesine bas ve bu kodu okut.")),
                )
                .child(
                    div()
                        .id(("qr-again", at))
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.title)
                        .child(kit::caps(tr("Kodu Yenile"), 0.08))
                        .on_click(cx.listener(move |s, _, _, cx| s.show_qr(refresh.clone(), cx))),
                ),
            Way::Password => div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(field("Kullanıcı adı", "user.svg", &one.name))
                .child(field("Parola", "lock.svg", &one.password))
                .when(one.needs_code, |d| {
                    let name = if one.by_mail { "E-posta / Steam Guard kodu" } else { "Steam Guard kodu (SMS / uygulama)" };
                    d.child(field(name, "shield.svg", &one.code))
                })
                .child(
                    kit::button(("sign-in", at), 42.0, 20.0)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::BOLD)
                        .bg(color)
                        .border_color(color)
                        .text_color(t.button_text)
                        .hover(move |s| s.bg(t.focus).border_color(t.focus))
                        .child(kit::caps(tr(if one.needs_code { "Kodu Gönder" } else { "Giriş yap" }), 0.14))
                        .on_click(cx.listener(move |s, _, _, cx| s.submit_sign_in(submit.clone(), cx))),
                ),
        };
        let status = div()
            .min_h(px(18.0))
            .text_center()
            .text_size(px(12.0))
            .text_color(if one.failed { t.bad } else { t.off })
            .child(tr(&one.status));
        panel.child(div().flex().flex_col().gap(px(16.0)).child(ways).child(form).child(status))
    }
}

/// The ring that turns while Steam is asked.
fn turning(t: Theme, at: usize) -> impl IntoElement {
    svg().path("ring.svg").size(px(30.0)).text_color(t.accent).with_animation(
        ("turning", at),
        Animation::new(Duration::from_secs(1)).repeat(),
        |icon, part| icon.with_transformation(Transformation::rotate(percentage(part))),
    )
}
