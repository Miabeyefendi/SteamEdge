//! Desktop notifications with the switches of the settings and the quiet hours (src/main/js/notify.js).

use chrono::{Local, Timelike};
use gpui::Context;
use serde_json::{Value, json};

use crate::shell::Shell;

fn minutes(text: &Value, fallback: &str) -> u32 {
    let (h, m) = text.as_str().unwrap_or(fallback).split_once(':').unwrap_or(("0", "0"));
    h.parse::<u32>().unwrap_or(0) * 60 + m.parse::<u32>().unwrap_or(0)
}

/// A range may wrap around midnight, "23:00" to "08:00".
fn quiet(settings: &Value, now: u32) -> bool {
    if settings["quietHoursEnabled"] != true {
        return false;
    }
    let (from, to) = (minutes(&settings["quietFrom"], "23:00"), minutes(&settings["quietTo"], "08:00"));
    if from <= to { now >= from && now < to } else { now >= from || now < to }
}

impl Shell {
    /// `kind` is the switch of this sort of news; the texts are already translated.
    pub fn notify(&mut self, kind: &str, title: String, body: String, cx: &mut Context<Self>) {
        let settings = &self.cards.settings;
        let now = Local::now();
        if settings["notifications"] == false || settings[kind] == false || quiet(settings, now.hour() * 60 + now.minute()) {
            return;
        }
        crate::sounds::play(settings["notifSound"].as_str().unwrap_or("knock"));
        self.tell("notify:show", json!({ "title": title, "body": body }), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_wrap_around_midnight() {
        let night = json!({ "quietHoursEnabled": true, "quietFrom": "23:00", "quietTo": "08:00" });
        assert!(quiet(&night, 23 * 60 + 30) && quiet(&night, 60));
        assert!(!quiet(&night, 12 * 60));
        assert!(!quiet(&json!({}), 60));
    }
}
