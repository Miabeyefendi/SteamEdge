//! The question before something starts, over the whole window (edgeConfirm of js/common.js).

use gpui::{Context, Div, FontWeight, div, prelude::*};
use serde_json::{Value, json};

use crate::kit::{self, px};
use crate::shell::Shell;

pub struct Confirm {
    /// What the question is about, in the bar of the box
    pub tag: &'static str,
    /// Something is lost or went wrong: red instead of the usual color
    pub danger: bool,
    pub title: String,
    pub body: String,
    /// None: there is nothing to start, only something to say
    pub ask: Option<Ask>,
}

pub enum Ask {
    /// An hour sync: the games and their minutes
    Boost(Vec<Value>),
    /// A realistic run: the argument of "realistic:start"
    Realistic(Value),
    /// One achievement: its name and whether it is unlocked
    Toggle(String, bool),
    /// A bulk run over these
    Bulk(Vec<String>, bool),
    FetchPrices,
    /// The request and the name of the booster pack
    Unpack(Value, String),
    Sell(Vec<crate::sale::Line>),
    Unlist(Vec<Value>),
    /// An account of the list
    Forget(String),
    /// Any other question: the word on the button, the warning under the text and what "yes" does
    Do(&'static str, &'static str, fn(&mut Shell, &mut Context<Shell>)),
}

impl Shell {
    pub fn confirm_yes(&mut self, cx: &mut Context<Self>) {
        let silent = std::mem::take(&mut self.never_ask);
        match self.confirm.take().and_then(|c| c.ask) {
            Some(Ask::Boost(games)) => self.run_boost(games, cx),
            Some(Ask::Realistic(arg)) => self.run_realistic(arg, cx),
            Some(Ask::Toggle(api, unlock)) => {
                if silent {
                    self.change_setting("achConfirmSingle", json!(false), cx);
                }
                self.toggle_achievement(api, unlock, cx);
            }
            Some(Ask::Bulk(targets, unlock)) => self.run_bulk(targets, unlock, cx),
            Some(Ask::FetchPrices) => self.fetch_prices(cx),
            Some(Ask::Unpack(arg, name)) => self.unpack(arg, name, cx),
            Some(Ask::Sell(plan)) => self.run_sale(plan, cx),
            Some(Ask::Unlist(chosen)) => self.unlist(chosen, cx),
            Some(Ask::Forget(id)) => self.forget_account(id, cx),
            Some(Ask::Do(_, _, run)) => run(self, cx),
            None => {}
        }
        cx.notify();
    }

    pub fn confirm_no(&mut self, cx: &mut Context<Self>) {
        if matches!(self.confirm.take(), Some(Confirm { ask: Some(Ask::FetchPrices), .. })) {
            let said = self.dictionary.t("Filtreni kur, sonra alttaki \"Fiyatları Getir\" düğmesine bas.");
            self.toast(&said, true, cx);
        }
        self.never_ask = false;
        self.settings.leaving = None;
        cx.notify();
    }

    pub fn confirm_box(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let confirm = self.confirm.as_ref()?;
        let starts = confirm.ask.is_some();
        let (yes, warn) = match confirm.ask {
            Some(Ask::Realistic(_)) => (
                "Başlat",
                "Bu işlem Steam hesabını kalıcı olarak değiştirir. Süre boyunca uygulama açık kalmalı; istediğin an durdurabilirsin.",
            ),
            Some(Ask::Toggle(_, true)) => ("Aç", "Geri almak için başarımı yeniden kilitleyebilirsin."),
            Some(Ask::Toggle(_, false)) => ("Kilitle", ""),
            Some(Ask::Bulk(_, true)) => ("Hepsini Aç", ""),
            Some(Ask::Bulk(_, false)) => ("Hepsini Kilitle", ""),
            Some(Ask::FetchPrices) => (
                "Evet, Getir",
                "Steam pazar isteklerini sınırlıyor. Çok sayıda öğede bu işlem uzun sürer; önce filtre uygulayıp yalnızca ilgilendiğin öğeleri çekmek daha hızlıdır.",
            ),
            Some(Ask::Unpack(..)) => ("Aç", ""),
            Some(Ask::Sell(_)) => ("Satışa Sun", "Onaylamadan önce fiyatları kontrol edin."),
            Some(Ask::Unlist(_)) => ("İptal Et", ""),
            Some(Ask::Forget(_)) => ("Hesabı Kaldır", "Bu işlem geri alınamaz."),
            Some(Ask::Do(yes, warn, _)) => (yes, warn),
            Some(Ask::Boost(_)) => ("Eşitlemeyi Başlat", "Bu süre boyunca uygulama açık kalmalı. İstediğin an durdurabilirsin."),
            None => ("Tamam", ""),
        };
        let leaving = self.settings.leaving.is_some();
        let update = matches!(confirm.ask, Some(Ask::Do("Şimdi Güncelle", ..)));
        let no = match confirm.ask {
            Some(Ask::FetchPrices) => "Hayır, Sonra",
            _ if leaving => "Sayfada Kal",
            _ if update => "Şimdi Değil",
            _ => "Vazgeç",
        };
        let mut body = div().flex().flex_col().text_size(px(12.0)).line_height(gpui::relative(1.6)).text_color(t.text);
        for line in confirm.body.split('\n') {
            body = body.child(if line.is_empty() { div().h(px(19.0)) } else { div().child(line.to_owned()) });
        }
        let text = div()
            .id("confirm-body")
            .min_h_0()
            .overflow_y_scroll()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(div().flex_shrink_0().text_size(px(15.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(confirm.title.clone()))
            .when(!confirm.body.is_empty(), |d| d.child(body.flex_shrink_0()))
            .when(!warn.is_empty(), |d| {
                d.child(div().flex_shrink_0().text_size(px(12.0)).line_height(gpui::relative(1.55)).text_color(t.warn).child(tr(warn)))
            });
        let foot = kit::modal_foot(t)
            .when(starts, |d| d.child(kit::cancel(t, "confirm-no", tr(no)).on_click(cx.listener(|s, _, _, cx| s.confirm_no(cx)))))
            .when(update, |d| {
                let page = self.update["url"].as_str().unwrap_or_default().to_owned();
                d.child(kit::plain(t, "release-page", tr("Yayın Sayfasını Aç")).on_click(move |_, _, cx| cx.open_url(&page)))
            })
            .when(leaving, |d| {
                d.child(kit::plain(t, "leave", tr("Kaydetmeden Çık")).on_click(cx.listener(|s, _, _, cx| {
                    s.confirm = None;
                    s.leave_unsaved(cx);
                })))
            })
            .child(
                if confirm.danger { kit::danger(t, "confirm-yes", tr(yes), true) } else { kit::primary(t, "confirm-yes", tr(yes), true) }
                    .px(px(18.0))
                    .on_click(cx.listener(|s, _, _, cx| s.confirm_yes(cx))),
            );
        let silent = self.never_ask;
        let edge = if confirm.danger { t.danger } else { t.accent };
        let window = kit::modal(t, if leaving || update { 560.0 } else { 440.0 }, edge, tr(confirm.tag))
            .child(text)
            .when(matches!(confirm.ask, Some(Ask::Toggle(..))), |d| {
                d.child(
                    div()
                        .id("never-ask")
                        .px(px(18.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .border_t_1()
                        .border_color(t.hover)
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(t.muted)
                        .child(kit::tick(t, silent))
                        .child(tr("Bir daha sorma"))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.never_ask = !s.never_ask;
                            cx.notify();
                        })),
                )
            })
            .child(foot)
            .on_mouse_down_out(cx.listener(|s, _, _, cx| s.confirm_no(cx)));
        Some(kit::modal_back(window))
    }
}
