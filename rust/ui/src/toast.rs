//! The short messages at the foot of the window (toast() of src/main/js/notify.js).

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, Context, Div, Transformation, div, percentage, prelude::*, svg};

use crate::kit::{self, px};
use crate::shell::Shell;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Busy,
    Done,
    Failed,
}

#[derive(Default)]
pub struct Toasts {
    list: Vec<(u64, String, State)>,
    next: u64,
}

impl Shell {
    pub fn toast(&mut self, said: &str, ok: bool, cx: &mut Context<Self>) {
        let id = self.busy(said, cx);
        self.settled(id, said, ok, cx);
    }

    /// Turns until `settled` says how it ended.
    pub fn busy(&mut self, said: &str, cx: &mut Context<Self>) -> u64 {
        self.toasts.next += 1;
        self.toasts.list.push((self.toasts.next, said.to_owned(), State::Busy));
        cx.notify();
        self.toasts.next
    }

    pub fn settled(&mut self, id: u64, said: &str, ok: bool, cx: &mut Context<Self>) {
        let Some(one) = self.toasts.list.iter_mut().find(|o| o.0 == id) else { return };
        (one.1, one.2) = (said.to_owned(), if ok { State::Done } else { State::Failed });
        let stays = Duration::from_millis(if ok { 2400 } else { 3000 });
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(stays).await;
            let _ = shell.update(cx, |s, cx| {
                s.toasts.list.retain(|o| o.0 != id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn toasts_box(&self) -> Option<Div> {
        let t = self.theme;
        if self.toasts.list.is_empty() {
            return None;
        }
        let mut out = div().absolute().left_0().right_0().bottom(px(26.0)).flex().flex_col().items_center().gap(px(8.0));
        for (id, said, state) in &self.toasts.list {
            let (edge, mark) = match state {
                State::Busy => (
                    t.line_strong,
                    svg()
                        .path("busy.svg")
                        .size(px(15.0))
                        .flex_shrink_0()
                        .text_color(t.accent)
                        .with_animation(("busy", *id), Animation::new(Duration::from_millis(600)).repeat(), |icon, part| {
                            icon.with_transformation(Transformation::rotate(percentage(part)))
                        })
                        .into_any_element(),
                ),
                State::Done => (t.ok, div().text_color(t.ok).child("✓").into_any_element()),
                State::Failed => (t.bad, div().text_color(t.bad).child("✕").into_any_element()),
            };
            out = out.child(
                div()
                    .max_w(gpui::relative(0.9))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .rounded(px(10.0))
                    .bg(t.boxed)
                    .border_1()
                    .border_color(edge)
                    .shadow_lg()
                    .text_size(kit::px(12.0))
                    .text_color(t.text)
                    .child(mark)
                    .child(div().min_w_0().child(said.clone())),
            );
        }
        Some(out)
    }
}
