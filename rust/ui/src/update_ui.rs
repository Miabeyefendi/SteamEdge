//! The update button, the window about a new version and the download that follows (src/main/js/update.js).

use chrono::{Local, TimeZone};
use gpui::Context;
use serde_json::Value;

use crate::confirm::{Ask, Confirm};
use crate::overview::fill;
use crate::shell::Shell;

impl Shell {
    pub fn check_update(&mut self, cx: &mut Context<Self>) {
        // the answer also arrives as "update:status", which shows the window
        self.ask("update:check", Value::Null, cx, |_, _, _| {});
    }

    /// The check at the start speaks only of a new version; one asked for by hand is always answered.
    pub fn update_heard(&mut self, status: &Value, cx: &mut Context<Self>) {
        let tr = |s: &str| self.dictionary.t(s);
        let version = |key: &str| status[key].as_str().unwrap_or_default().to_owned();
        self.update = status.clone();
        if status["ok"] == true && status["isUpToDate"] == false {
            let mut body = format!("{} v{}", tr("Kurulu sürüm"), version("installed"));
            if let Some(date) = status["releaseTs"].as_i64().and_then(|ts| Local.timestamp_millis_opt(ts).single()) {
                body = format!("{body}  ·  {} {}", tr("yayımlanma tarihi"), date.format("%d.%m.%Y"));
            }
            self.confirm = Some(Confirm {
                tag: "Güncelleme",
                danger: false,
                title: format!("{} v{}", tr("Yeni sürüm yayımlandı:"), version("lastOne")),
                body: format!("{body}\n{}", tr("Değişiklikleri yayın sayfasında okuyabilirsin.")),
                ask: Some(Ask::Do(
                    "Şimdi Güncelle",
                    "Güncelle düğmesi yeni sürümü GitHub'dan indirir, doğrular ve kurar. Ayarların ve hesapların korunur; uygulama kısa süre kapanıp yeniden açılır.",
                    |s, cx| s.install_update(cx),
                )),
            });
        } else if status["byHand"] == true {
            let ok = status["ok"] == true;
            let said = if ok {
                fill(tr("En güncel sürümü kullanıyorsun (v#)."), &[version("installed")])
            } else {
                let why = status["failure"].as_str().unwrap_or("Sürüm bilgisi alınamadı.");
                format!("{} {}", tr(why), tr("Kurulu sürümün çalışmaya devam eder."))
            };
            self.toast(&said, ok, cx);
        }
        cx.notify();
    }

    pub fn update_progress(&mut self, data: &Value, cx: &mut Context<Self>) {
        let said = if data["phase"] == "install" {
            self.dictionary.t("Kuruluyor...")
        } else {
            let (done, total) = (data["done"].as_f64().unwrap_or(0.0), data["total"].as_f64().unwrap_or(0.0));
            let percent = if total > 0.0 { format!(" {:.0}%", done / total * 100.0) } else { String::new() };
            format!("{}{percent}", self.dictionary.t("İndiriliyor..."))
        };
        self.confirm = Some(Confirm { tag: "Güncelleme", danger: false, title: self.dictionary.t("Güncelleme"), body: said, ask: None });
        cx.notify();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        self.update_progress(&Value::Null, cx);
        self.ask("update:install", Value::Null, cx, |shell, reply, cx| {
            let tr = |s: &str| shell.dictionary.t(s);
            let (title, body) = if reply["ok"] == true {
                let said = if reply["installed"] == true {
                    "SteamEdge kapanıyor, Setup açılacak."
                } else {
                    "Uygulama yeniden başlatılıyor."
                };
                (tr("Güncelleme"), tr(said))
            } else {
                let why = reply["error"].as_str().unwrap_or("Güncelleme başarısız.");
                (tr("Güncelleme tamamlanamadı"), format!("{}\n{}", tr(why), tr("Kurulu sürümün çalışmaya devam eder.")))
            };
            shell.confirm = Some(Confirm { tag: "Güncelleme", danger: true, title, body, ask: None });
            cx.notify();
        });
    }
}
