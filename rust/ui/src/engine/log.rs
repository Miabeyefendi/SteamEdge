//! The log files in logs/, with the names, lines and sizes of src/core/logger.js.

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MB: u64 = 1024 * 1024;
const HISTORY_MS: i64 = 7 * 24 * 3600 * 1000;
const HISTORY_MAX: usize = 5000;
/// Of the connection history in the settings.
pub const SUMMARY_MS: i64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

// What the connection history needs of a line
#[derive(Debug, Clone, PartialEq)]
struct Line {
    at: i64,
    account: String,
    event: String,
    cause: Option<String>,
}

pub struct Log {
    dir: PathBuf,
    // None: the log is off
    level: Mutex<Option<Level>>,
    history: Mutex<VecDeque<Line>>,
}

fn now() -> DateTime<Utc> {
    Utc::now()
}

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn one_line(text: &str) -> String {
    text.split(['\r', '\n', '\t']).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

fn parse(line: &str) -> Option<Line> {
    let mut parts = line.split('\t');
    let at = DateTime::parse_from_rfc3339(parts.next()?).ok()?.timestamp_millis();
    let (account, event) = (parts.next()?.to_owned(), parts.next()?.to_owned());
    let cause = parts.next().and_then(|rest| rest.split_once("cause=")).map(|(_, cause)| cause.to_owned());
    Some(Line { at, account, event, cause })
}

impl Log {
    pub fn open(dir: PathBuf, level: &str) -> Self {
        let mut history = VecDeque::new();
        for name in ["connection.log.1", "connection.log"] {
            let text = fs::read_to_string(dir.join(name)).unwrap_or_default();
            history.extend(text.lines().filter_map(parse));
        }
        let log = Log { dir, level: Mutex::default(), history: Mutex::new(history) };
        log.set_level(level);
        log
    }

    pub fn set_level(&self, name: &str) {
        *self.level.lock().unwrap() = match name {
            "off" => None,
            "warn" => Some(Level::Warn),
            "info" => Some(Level::Info),
            "debug" => Some(Level::Debug),
            _ => Some(Level::Error),
        };
    }

    /// The danger zone: the log files and the connection history go.
    pub fn clear(&self) {
        for name in ["steamedge.log", "connection.log", "crash.log", "events.log"] {
            let _ = fs::remove_file(self.dir.join(name));
            let _ = fs::remove_file(self.dir.join(format!("{name}.1")));
        }
        self.history.lock().unwrap().clear();
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn connection_file(&self) -> PathBuf {
        self.dir.join("connection.log")
    }

    fn on(&self) -> bool {
        self.level.lock().unwrap().is_some()
    }

    // Past its size a file becomes <name>.1, so the disk does not fill up
    fn append(&self, name: &str, limit: u64, line: &str) {
        let file = self.dir.join(name);
        let _ = fs::create_dir_all(&self.dir);
        if fs::metadata(&file).is_ok_and(|m| m.len() > limit) {
            let _ = fs::rename(&file, self.dir.join(format!("{name}.1")));
        }
        if let Ok(mut out) = fs::OpenOptions::new().create(true).append(true).open(file) {
            let _ = out.write_all(format!("{line}\n").as_bytes());
        }
    }

    pub fn write(&self, level: Level, text: &str) {
        if self.level.lock().unwrap().is_some_and(|most| level <= most) {
            let name = format!("{level:?}").to_uppercase();
            self.append("steamedge.log", 2 * MB, &format!("[{}] {name} {text}", stamp(now())));
        }
    }

    /// An error nothing else caught. Written whatever the level is.
    pub fn crash(&self, text: &str) {
        self.append("crash.log", MB, &format!("[{}] CRASH {text}", stamp(now())));
    }

    /// Something changed. Only names, numbers and states: never a token, a password or the address of a proxy.
    pub fn event(&self, account: &str, name: &str, detail: &str) {
        if self.on() {
            let detail: String = one_line(detail).chars().take(400).collect();
            self.append("events.log", 2 * MB, &format!("{}\t{account}\t{name}\t{detail}", stamp(now())));
        }
    }

    /// One step of a connection; `-` is the app itself. The history on screen is kept even with the log off.
    pub fn connection(&self, account: &str, event: &str, fields: &[(&str, String)], cause: Option<&str>) {
        let at = now();
        let cause = cause.filter(|c| !c.is_empty()).map(one_line);
        {
            let mut history = self.history.lock().unwrap();
            let line = Line { at: at.timestamp_millis(), account: account.into(), event: event.into(), cause: cause.clone() };
            let oldest = line.at - HISTORY_MS;
            history.push_back(line);
            while history.len() > HISTORY_MAX || history.front().is_some_and(|l| l.at < oldest) {
                history.pop_front();
            }
        }
        // the cause goes last: it may hold spaces
        let mut parts: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
        parts.extend(cause.map(|c| format!("cause={c}")));
        let detail = parts.join(" ");
        if self.on() {
            self.append("connection.log", MB, &format!("{}\t{account}\t{event}\t{detail}", stamp(at)));
        }
        self.event(account, &format!("conn.{event}"), &detail);
    }

    /// The last day of one account: drops, the time it was down, the longest drop, the last cause.
    pub fn summary(&self, account: &str) -> Value {
        summary(self.history.lock().unwrap().iter(), account, now().timestamp_millis())
    }
}

// A drop the app was closed in ends at the last line before the next start: what happened while it was closed is not known, and counting it would show
// a night with the computer off as a night without Steam.
fn summary<'a>(history: impl Iterator<Item = &'a Line>, account: &str, now: i64) -> Value {
    let from = now - SUMMARY_MS;
    let (mut drops, mut abandoned, mut attempts, mut down, mut longest) = (0, 0, 0, 0, 0);
    let (mut last_drop, mut last_cause) = (None, None);
    let mut open: Option<i64> = None;
    let mut seen = None;
    let mut close = |open: &mut Option<i64>, end: i64| {
        if let Some(start) = open.take() {
            down += (end - start.max(from)).max(0);
            if end > from {
                longest = longest.max(end - start);
            }
        }
    };
    for line in history {
        let before = seen.replace(line.at);
        match line.event.as_str() {
            "started" => close(&mut open, before.unwrap_or(line.at)),
            "stopped" => close(&mut open, line.at),
            _ if line.account != account => {}
            "dropped" => {
                close(&mut open, line.at);
                open = Some(line.at);
                if line.at >= from {
                    drops += 1;
                    (last_drop, last_cause) = (Some(line.at), line.cause.clone());
                }
            }
            "reconnected" | "connected" => close(&mut open, line.at),
            "abandoned" => abandoned += i32::from(line.at >= from),
            "attempt" => attempts += i32::from(line.at >= from),
            _ => {}
        }
    }
    let down_since = open;
    close(&mut open, now);
    json!({
        "ok": true, "spanMs": SUMMARY_MS, "drops": drops, "downMs": down, "longestMs": longest, "lastDropAt": last_drop, "lastCause": last_cause,
        "abandoned": abandoned, "attempts": attempts, "downSince": down_since,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600 * 1000;

    fn line(hour: i64, account: &str, event: &str) -> Line {
        Line { at: hour * HOUR, account: account.into(), event: event.into(), cause: (event == "dropped").then(|| "why not".into()) }
    }

    #[test]
    fn the_last_day_of_an_account() {
        let history = [
            line(60, "a", "dropped"), // before the day, over before it
            line(61, "a", "reconnected"),
            line(80, "a", "dropped"),
            line(81, "b", "dropped"), // another account
            line(82, "a", "attempt"),
            line(82, "a", "reconnected"),
            line(90, "a", "dropped"), // the app is closed in this one...
            line(91, "a", "attempt"),
            line(97, "-", "started"), // ...and nobody knows about these hours
            line(98, "a", "connected"),
            line(99, "a", "dropped"),
        ];
        let s = summary(history.iter(), "a", 100 * HOUR);
        assert_eq!((s["drops"].as_i64(), s["attempts"].as_i64()), (Some(3), Some(2)));
        assert_eq!(s["downMs"], (2 + 1 + 1) * HOUR);
        assert_eq!(s["longestMs"], 2 * HOUR);
        assert_eq!((s["downSince"].as_i64(), s["lastCause"].as_str()), (Some(99 * HOUR), Some("why not")));
    }

    #[test]
    fn written_lines_are_read_again() {
        let dir = std::env::temp_dir().join(format!("steamedge-rust-{}-log", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log = Log::open(dir.clone(), "warn");
        log.connection("7", "dropped", &[("attempt", "2".into())], Some("a\tb\nc"));
        log.write(Level::Info, "not at this level");
        log.write(Level::Warn, "written");
        log.set_level("off");
        log.connection("7", "reconnected", &[], None);
        let text = fs::read_to_string(log.connection_file()).unwrap();
        assert!(text.ends_with("\t7\tdropped\tattempt=2 cause=a b c\n"), "{text}");
        let app = fs::read_to_string(dir.join("steamedge.log")).unwrap();
        assert!(app.lines().count() == 1 && app.contains("WARN written"));
        assert_eq!(log.summary("7")["downSince"], Value::Null);
        let again = Log::open(dir.clone(), "off");
        assert_eq!(again.summary("7")["lastCause"], "a b c");
        let _ = fs::remove_dir_all(dir);
    }
}
