//! The Realistic Mode page of src/main/pages/realistic.html, js/realistic.js and js/realistic-options.js.

use gpui::{Context, Div, Entity, FontWeight, Subscription, TextAlign, Window, div, prelude::*};
use gpui_component::input::{Input, InputEvent, InputState};
use serde_json::{Value, json};

use crate::card::Duration;
use crate::confirm::{Ask, Confirm};
use crate::kit::{self, Look, MONO, Room, px};
use crate::overview::fill;
use crate::shell::Shell;
use crate::{backend, now_ms};

const LIST_MAX: usize = 150;
const PRESET_LIMIT: usize = 5;
const TITLE: &str = "Gerçekçi Mod";
/// Key, value until set, lowest, highest
const PACE: [(&str, f64, f64, f64); 4] = [
    ("grSpeed", 1.0, 0.1, 4.0),
    ("grUltraMultiplier", 3.0, 1.0, 10.0),
    ("grCatchUpShare", 20.0, 2.0, 90.0),
    ("grFinishedRatio", 50.0, 5.0, 100.0),
];

#[derive(Default)]
pub struct Realistic {
    queue: Vec<u64>,
    /// The game on screen; the first of the queue when nothing was clicked
    selected: Option<u64>,
    plan: Option<Value>,
    /// Why there is no plan
    failed: Option<String>,
    request: u64,
    /// Unlocked in this session: game and achievement name
    opened: Vec<(u64, String)>,
    /// Games without achievements, and games with nothing left to unlock
    no_achievements: Vec<u64>,
    completed: Vec<u64>,
    /// Shown in the search and read once
    checked: Vec<u64>,
    checking: bool,
    /// A duration typed by hand is not overwritten by the automatic one
    duration_touched: bool,
    restored: bool,
    searching: bool,
    stop_asked: bool,
    starting: bool,
    /// What was last written into the target, completion time and pace boxes
    written: [Option<String>; 6],
    /// The completion time shown in its empty box
    assumed: String,
}

pub struct RealisticInputs {
    search: Entity<InputState>,
    duration: Duration,
    target: Entity<InputState>,
    completion: Entity<InputState>,
    pace: [Entity<InputState>; 4],
    _subscriptions: Vec<Subscription>,
}

impl RealisticInputs {
    pub fn new(search_hint: String, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_hint));
        let mut number = || cx.new(|cx| InputState::new(window, cx));
        let (target, completion) = (number(), number());
        let pace = [number(), number(), number(), number()];
        let duration = Duration::new(window, cx);
        let mut subscriptions = vec![
            cx.subscribe_in(&search, window, |shell, _, event: &InputEvent, _, cx| {
                match event {
                    InputEvent::Change | InputEvent::Focus => shell.realistic.searching = true,
                    InputEvent::PressEnter { .. } => {
                        if let Some(first) = shell.found(cx).first() {
                            let id = number_of(&first["appid"]);
                            shell.queue_toggle(id, cx);
                        }
                    }
                    InputEvent::Blur => return,
                }
                shell.check_shown(cx);
                cx.notify();
            }),
            cx.subscribe_in(&target, window, |shell, _, event: &InputEvent, _, cx| {
                if committed(event) {
                    shell.commit_goal(cx);
                }
            }),
            cx.subscribe_in(&completion, window, |shell, _, event: &InputEvent, _, cx| {
                if committed(event) {
                    shell.commit_completion(cx);
                }
            }),
        ];
        for (at, input) in pace.iter().enumerate() {
            subscriptions.push(cx.subscribe_in(input, window, move |shell, _, event: &InputEvent, _, cx| {
                if committed(event) {
                    shell.commit_pace(at, cx);
                }
            }));
        }
        for input in duration.inputs() {
            subscriptions.push(cx.subscribe_in(&input, window, |shell, _, event: &InputEvent, _, cx| {
                if committed(event) {
                    shell.commit_span(cx);
                }
            }));
        }
        Self { search, duration, target, completion, pace, _subscriptions: subscriptions }
    }
}

fn committed(event: &InputEvent) -> bool {
    matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. })
}

fn number_of(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

/// A setting the page may have written as text or as a number.
fn float(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn ids(v: &Value) -> Vec<u64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_u64).collect()
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// The switches that are on until they are turned off.
fn default_on(key: &str) -> bool {
    key != "grSkipUltraRare"
}

/// Completion time in hours and the difficulty factor of one game. Normal difficulty is the time as entered; easy and very hard
/// follow curves fitted to HowLongToBeat data (see grTcAndDifficulty in js/realistic.js).
fn completion_and_difficulty(settings: &Value, id: u64, played_hours: f64) -> (f64, f64, bool) {
    let kind = settings["grCR"].as_str().unwrap_or("2.0");
    let ratio = if kind == "auto" { 2.0 } else { kind.parse().ok().filter(|v| *v != 0.0).unwrap_or(2.0) };
    let manual = Some(float(&settings["grTcGame"][id.to_string()]).unwrap_or(0.0).max(0.0))
        .filter(|v| *v > 0.0)
        .or_else(|| float(&settings["grTc"]))
        .unwrap_or(0.0);
    let estimate = (played_hours * ratio).max(if played_hours > 0.0 { 2.0 } else { ratio * 5.0 }).max(2.0);
    let hours = if manual > 0.0 { manual } else { estimate };
    let easy = (0.762 - 0.0191 * hours.max(1.0).ln()).clamp(0.6, 0.75);
    let very_hard = (1.9 - 0.3 * (hours.max(1.0) / 12.0).ln() / (800.0_f64 / 12.0).ln()).clamp(1.6, 1.9);
    let factor = match settings["grDiff"].as_str().unwrap_or("1.2") {
        "0.8" => easy,
        "2.0" => very_hard.sqrt(),
        "3.5" => very_hard,
        _ => 1.0,
    };
    (hours, (factor * 1000.0).round() / 1000.0, manual > 0.0)
}

/// Rarity band 0..4 by the position among the game's own achievements, or by the percentage of an older answer.
fn band(rarity: Option<f64>, pos: Option<f64>) -> Option<usize> {
    if let Some(pos) = pos {
        return Some([0.2, 0.5, 0.7, 0.9].iter().filter(|limit| pos >= **limit).count());
    }
    rarity.map(|pct| [50.0, 25.0, 10.0, 5.0].iter().filter(|limit| pct < **limit).count())
}

fn band_name(band: Option<usize>) -> &'static str {
    band.map_or("Bilinmiyor", |b| ["Çok yaygın", "Yaygın", "Az bulunur", "Nadir", "Ultra nadir"][b])
}

impl Shell {
    pub fn decimal(&self, value: f64) -> String {
        let mut text = format!("{value:.1}");
        if let Some(short) = text.strip_suffix(".0") {
            text = short.to_owned();
        }
        if !matches!(self.language.as_str(), "en" | "zh") {
            text = text.replace('.', ",");
        }
        text
    }

    /// "47%", in Turkish "%47".
    pub fn percent(&self, text: String) -> String {
        if self.language.as_str() == "tr" { format!("%{text}") } else { format!("{text}%") }
    }

    fn unit(&self, value: impl ToString, unit: &str) -> String {
        fill(self.dictionary.t(&format!("# {unit}")), &[value.to_string()])
    }

    fn duration_label(&self, ms: u64) -> String {
        let seconds = (ms + 500) / 1000;
        if seconds < 60 {
            return self.unit(seconds, "sn");
        }
        let minutes = (seconds + 30) / 60;
        match (minutes / 60, minutes % 60) {
            (0, m) => self.unit(m, "dk"),
            (h, 0) => self.unit(h, "sa"),
            (h, m) => format!("{} {}", self.unit(h, "sa"), self.unit(m, "dk")),
        }
    }

    fn interval_label(&self, ms: u64) -> String {
        let seconds = (ms + 500) / 1000;
        if ms == 0 {
            "-".into()
        } else if seconds < 90 {
            self.unit(seconds, "sn")
        } else if seconds < 90 * 60 {
            self.unit((seconds + 30) / 60, "dk")
        } else {
            self.unit(self.decimal((seconds + 30) as f64 / 3600.0), "sa")
        }
    }

    fn time_label(&self, ms: u64) -> String {
        let seconds = (ms + 500) / 1000;
        let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
        if hours > 0 {
            format!("+{} {}", self.unit(hours, "sa"), self.unit(format!("{minutes:02}"), "dk"))
        } else {
            format!("+{} {}", self.unit(minutes, "dk"), self.unit(format!("{:02}", seconds % 60), "sn"))
        }
    }

    fn setting_on(&self, key: &str) -> bool {
        self.cards.settings[key].as_bool().unwrap_or(default_on(key))
    }

    fn auto_target(&self) -> bool {
        self.cards.settings["grTargetAuto"].as_bool().unwrap_or(true)
    }

    fn owned(&self) -> &[Value] {
        self.overview.owned.as_deref().unwrap_or_default()
    }

    fn owned_game(&self, id: u64) -> Option<&Value> {
        self.owned().iter().find(|g| g["appid"] == id)
    }

    fn game_title(&self, id: u64) -> String {
        self.owned_game(id).and_then(|g| g["name"].as_str()).unwrap_or_default().to_owned()
    }

    fn played_hours(&self, id: u64) -> f64 {
        self.owned_game(id).map_or(0.0, |g| number_of(&g["playtimeForever"]) as f64 / 60.0)
    }

    fn chosen_game(&self) -> Option<u64> {
        let r = &self.realistic;
        r.selected.filter(|id| r.queue.contains(id)).or_else(|| r.queue.first().copied())
    }

    fn run(&self) -> Option<&Value> {
        self.overview.ticks.get("realistic:tick").filter(|t| t["runningFlag"] == true)
    }

    fn span_ms(&self, cx: &Context<Self>) -> u64 {
        let inputs = &self.realistic_inputs.duration;
        inputs.pending.unwrap_or_else(|| inputs.typed(cx)).max(60) * 1000
    }

    fn goal_typed(&self, cx: &Context<Self>) -> u64 {
        self.realistic_inputs.target.read(cx).value().trim().parse().unwrap_or(0)
    }

    fn model(&self) -> &str {
        self.cards.settings["grModel"].as_str().unwrap_or("linear")
    }

    /// What the engine plans with; the target and the duration are worked out there from these.
    fn options(&self, cx: &Context<Self>) -> Value {
        let s = &self.cards.settings;
        let mut playtime = serde_json::Map::new();
        let mut times = serde_json::Map::new();
        for id in &self.realistic.queue {
            let hours = self.played_hours(*id);
            playtime.insert(id.to_string(), json!((hours * 60.0).round()));
            times.insert(id.to_string(), json!(completion_and_difficulty(s, *id, hours).0));
        }
        let id = self.chosen_game().unwrap_or(0);
        let (completion, difficulty, _) = completion_and_difficulty(s, id, self.played_hours(id));
        let pace = |at: usize| float(&s[PACE[at].0]).filter(|v| *v != 0.0).unwrap_or(PACE[at].1);
        let auto = self.auto_target();
        json!({
            "goalAuto": auto,
            "goalValue": if auto { 0 } else { self.goal_typed(cx) },
            "autoSpan": self.setting_on("grAutoDuration") && !self.realistic.duration_touched,
            "model": self.model(),
            "randomInterval": self.setting_on("grRandomGap"),
            "ultraRareSkip": self.setting_on("grSkipUltraRare"),
            "autoOrder": self.setting_on("grAuto"),
            "parallel": self.setting_on("grParallel"),
            "continueHours": self.setting_on("grKeepHours"),
            "accelerateDelayed": self.setting_on("grCatchUp"),
            "speedMultiplier": pace(0),
            "ultraMultiplier": pace(1),
            "compensationShare": pace(2) / 100.0,
            "finishedRatio": pace(3) / 100.0,
            "tcHours": completion,
            "tcByGame": times,
            "difficultyValue": difficulty,
            "playtime": playtime,
        })
    }

    /// Takes the saved queue once the library is there; the engine is asked only after it is connected.
    pub fn restore_realistic(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.overview.owned.is_none() {
            return;
        }
        if !self.realistic.restored {
            self.realistic.restored = true;
            let s = &self.cards.settings;
            let saved = ids(&s["grQueue"]);
            let seconds = float(&s["grDurationSec"]).filter(|v| *v > 0.0).unwrap_or(7200.0) as u64;
            self.realistic.queue = saved.into_iter().filter(|id| self.owned_game(*id).is_some()).collect();
            self.realistic_inputs.duration.pending = Some(seconds.max(60));
        }
        if !connected {
            return;
        }
        let no_achievements = backend::call(&self.app, "realistic:noAchievementsList", Value::Null);
        let completed = backend::call(&self.app, "realistic:completedList", Value::Null);
        cx.spawn(async move |shell, cx| {
            let first = no_achievements.await.ok().and_then(Result::ok).unwrap_or_default();
            let second = completed.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| {
                shell.realistic.no_achievements = ids(&first["appids"]);
                shell.realistic.completed = ids(&second["appids"]);
                if !shell.realistic.queue.is_empty() {
                    shell.fetch_plan(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn fetch_plan(&mut self, cx: &mut Context<Self>) {
        self.realistic.request += 1;
        self.realistic.failed = None;
        let Some(id) = self.chosen_game() else {
            self.realistic.plan = None;
            cx.notify();
            return;
        };
        let request = self.realistic.request;
        self.realistic.plan = None;
        let arg = json!({ "appid": id, "spanMs": self.span_ms(cx), "optionList": self.options(cx), "queueIds": self.realistic.queue });
        let asked = backend::call(&self.app, "realistic:plan", arg);
        cx.spawn(async move |shell, cx| {
            let plan = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| shell.planned_realistic(request, id, plan, cx));
        })
        .detach();
        cx.notify();
    }

    fn planned_realistic(&mut self, request: u64, id: u64, plan: Value, cx: &mut Context<Self>) {
        // there is a newer request
        if request != self.realistic.request {
            return;
        }
        if plan["noAchievements"] == true {
            self.drop_without_achievements(id, cx);
            self.fetch_plan(cx);
            return;
        }
        if plan["ok"] == true {
            let span = number_of(&plan["spanMs"]);
            if plan["autoSpan"] == true && span.abs_diff(self.span_ms(cx)) > 1000 {
                self.realistic_inputs.duration.pending = Some(span / 1000);
                self.change_setting("grDurationSec", json!((span + 500) / 1000), cx);
            }
            self.realistic.plan = Some(plan);
        } else {
            self.realistic.failed = Some(plan["error"].as_str().unwrap_or("Plan alınamadı").to_owned());
        }
        cx.notify();
    }

    fn save_queue(&mut self, cx: &mut Context<Self>) {
        let queue = json!(self.realistic.queue);
        self.change_setting("grQueue", queue, cx);
    }

    fn drop_from_queue(&mut self, id: u64, text: &str, cx: &mut Context<Self>) {
        let said = fill(self.dictionary.t(text), &[self.game_title(id)]);
        self.realistic.queue.retain(|x| *x != id);
        self.save_queue(cx);
        self.toast(&said, false, cx);
    }

    fn drop_without_achievements(&mut self, id: u64, cx: &mut Context<Self>) {
        self.realistic.no_achievements.push(id);
        self.drop_from_queue(id, "#: başarımı yok, listeden çıkarıldı.", cx);
    }

    /// A game further back in the queue is read at once; otherwise a game without achievements is only noticed at its turn.
    fn validate(&mut self, id: u64, cx: &mut Context<Self>) {
        let arg = json!({ "appid": id, "spanMs": self.span_ms(cx), "optionList": self.options(cx) });
        let asked = backend::call(&self.app, "realistic:plan", arg);
        cx.spawn(async move |shell, cx| {
            let plan = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| {
                if plan["ok"] == true && number_of(&plan["suitableTotal"]) == 0 {
                    shell.realistic.completed.push(id);
                    shell.drop_from_queue(id, "#: açılacak başarımı kalmadı, sıradan çıkarıldı.", cx);
                } else if plan["noAchievements"] == true {
                    shell.drop_without_achievements(id, cx);
                }
                shell.fetch_plan(cx);
            });
        })
        .detach();
    }

    fn queue_toggle(&mut self, id: u64, cx: &mut Context<Self>) {
        let removed = self.realistic.queue.contains(&id);
        if removed {
            if self.run().is_some() {
                let why = self.dictionary.t("Çalışırken sıra değiştirilemez.");
                self.toast(&why, false, cx);
                return;
            }
            self.realistic.queue.retain(|x| *x != id);
        } else {
            self.realistic.queue.push(id);
        }
        self.save_queue(cx);
        if !removed && self.realistic.queue.first() != Some(&id) {
            self.validate(id, cx);
        } else {
            self.fetch_plan(cx);
        }
    }

    fn show_game(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.chosen_game() == Some(id) {
            return;
        }
        self.realistic.selected = Some(id);
        // with the games at the same time the plan is one for the whole queue and carries every game's figures
        let own = self.realistic.plan.as_ref().and_then(|p| p["perGame"][id.to_string()].as_object().cloned());
        match (own, self.realistic.plan.as_mut().and_then(Value::as_object_mut)) {
            (Some(own), Some(plan)) => {
                plan.extend(own);
                cx.notify();
            }
            _ => self.fetch_plan(cx),
        }
    }

    /// Only games Steam says have achievements and that still have something to unlock; favorites first.
    fn found(&self, cx: &Context<Self>) -> Vec<Value> {
        let query = self.realistic_inputs.search.read(cx).value().trim().to_lowercase();
        let favorites = self.favorites();
        let r = &self.realistic;
        let mut games: Vec<Value> = self
            .owned()
            .iter()
            .filter(|g| {
                let id = number_of(&g["appid"]);
                g["hasStats"] == true && !r.no_achievements.contains(&id) && !r.completed.contains(&id)
            })
            .filter(|g| {
                if query.is_empty() {
                    favorites.contains(&number_of(&g["appid"]))
                } else {
                    g["name"].as_str().is_some_and(|n| n.to_lowercase().contains(&query))
                }
            })
            .cloned()
            .collect();
        games.sort_by_key(|g| !favorites.contains(&number_of(&g["appid"])));
        games.truncate(40);
        games
    }

    /// The games the search shows that were never read: the finished ones leave the list.
    fn check_shown(&mut self, cx: &mut Context<Self>) {
        if self.realistic.checking {
            return;
        }
        let new: Vec<u64> =
            self.found(cx).iter().map(|g| number_of(&g["appid"])).filter(|id| !self.realistic.checked.contains(id)).collect();
        if new.is_empty() {
            return;
        }
        self.realistic.checking = true;
        self.realistic.checked.extend(&new);
        let asked = backend::call(&self.app, "realistic:checkCompleted", json!(new));
        cx.spawn(async move |shell, cx| {
            let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| {
                shell.realistic.checking = false;
                if reply["busy"] == true {
                    shell.realistic.checked.retain(|id| !new.contains(id));
                }
                shell.realistic.completed.extend(ids(&reply["completed"]));
                cx.notify();
            });
        })
        .detach();
    }

    fn commit_span(&mut self, cx: &mut Context<Self>) {
        if self.realistic_inputs.duration.pending.is_some() {
            return;
        }
        let seconds = self.realistic_inputs.duration.typed(cx).max(60);
        if self.cards.settings["grDurationSec"] == seconds {
            return;
        }
        // typed by hand: the automatic duration no longer overwrites it
        self.realistic.duration_touched = true;
        self.realistic_inputs.duration.pending = Some(seconds);
        self.change_setting("grDurationSec", json!(seconds), cx);
        self.fetch_plan(cx);
    }

    fn commit_goal(&mut self, cx: &mut Context<Self>) {
        if self.auto_target() {
            self.realistic.written[0] = None;
            return;
        }
        let goal = self.goal_typed(cx);
        if self.cards.settings["grTarget"] != goal {
            self.change_setting("grTarget", json!(goal), cx);
            self.fetch_plan(cx);
        }
    }

    /// The completion time is kept per game: one value did not fit a whole library.
    fn commit_completion(&mut self, cx: &mut Context<Self>) {
        let typed = self.realistic_inputs.completion.read(cx).value().trim().replace(',', ".");
        let hours = typed.parse::<f64>().unwrap_or(0.0).clamp(0.0, 20000.0);
        self.realistic.written[1] = None;
        match self.chosen_game() {
            Some(id) => {
                let mut map = self.cards.settings["grTcGame"].as_object().cloned().unwrap_or_default();
                let before = map.get(&id.to_string()).and_then(float).unwrap_or(0.0);
                if before == hours {
                    return;
                }
                if hours > 0.0 {
                    map.insert(id.to_string(), json!(hours));
                } else {
                    map.remove(&id.to_string());
                }
                self.change_setting("grTcGame", Value::Object(map), cx);
            }
            None => self.change_setting("grTc", json!(if hours > 0.0 { hours.to_string() } else { String::new() }), cx),
        }
        self.fetch_plan(cx);
    }

    fn commit_pace(&mut self, at: usize, cx: &mut Context<Self>) {
        let (key, usual, low, high) = PACE[at];
        let typed = self.realistic_inputs.pace[at].read(cx).value().trim().replace(',', ".");
        let value = typed.parse::<f64>().ok().filter(|v| *v != 0.0).unwrap_or(usual).clamp(low, high);
        self.realistic.written[2 + at] = None;
        if float(&self.cards.settings[key]).unwrap_or(usual) != value {
            self.change_setting(key, json!(value), cx);
            self.fetch_plan(cx);
        }
    }

    /// Writes the values into the boxes when they change, so that what is being typed stays.
    pub fn write_realistic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.realistic_inputs.duration.write_pending(window, cx);
        let s = &self.cards.settings;
        let goal = if self.auto_target() {
            self.realistic.plan.as_ref().map_or(0, |p| number_of(&p["totalSum"]))
        } else {
            float(&s["grTarget"]).unwrap_or(0.0) as u64
        };
        let completion = self
            .chosen_game()
            .and_then(|id| float(&s["grTcGame"][id.to_string()]))
            .filter(|v| *v > 0.0)
            .map_or(String::new(), |v| v.to_string());
        // what is assumed while nothing is typed
        let game = self.chosen_game();
        let (assumed, ..) = completion_and_difficulty(s, game.unwrap_or(0), game.map_or(0.0, |id| self.played_hours(id)));
        let assumed = format!("{assumed:.0}");
        if self.realistic.assumed != assumed {
            self.realistic.assumed = assumed.clone();
            self.realistic_inputs.completion.clone().update(cx, |input, cx| input.set_placeholder(assumed, window, cx));
        }
        let mut values = vec![goal.to_string(), completion];
        values.extend(PACE.iter().map(|(key, usual, ..)| float(&s[*key]).unwrap_or(*usual).to_string()));
        let [a, b, c, d] = self.realistic_inputs.pace.clone();
        let inputs = [self.realistic_inputs.target.clone(), self.realistic_inputs.completion.clone(), a, b, c, d];
        for (at, (input, value)) in inputs.into_iter().zip(values).enumerate() {
            if self.realistic.written[at].as_ref() != Some(&value) {
                self.realistic.written[at] = Some(value.clone());
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    fn choose(&mut self, key: &'static str, value: String, cx: &mut Context<Self>) {
        self.change_setting(key, json!(value), cx);
        self.fetch_plan(cx);
    }

    fn flip_realistic(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let on = !self.setting_on(key);
        self.change_setting(key, json!(on), cx);
        if key == "grAutoDuration" && on {
            self.realistic.duration_touched = false;
        }
        if matches!(key, "grSkipUltraRare" | "grAutoDuration" | "grCatchUp" | "grParallel") {
            self.fetch_plan(cx);
        }
    }

    fn save_preset(&mut self, cx: &mut Context<Self>) {
        let mut presets = items(&self.cards.settings["grPresets"]).to_vec();
        let refused = if self.realistic.queue.is_empty() {
            Some(self.dictionary.t("Önce sıraya oyun ekle."))
        } else if presets.len() >= PRESET_LIMIT {
            Some(fill(self.dictionary.t("En fazla # ön ayar tutulur. Önce birini sil."), &[PRESET_LIMIT.to_string()]))
        } else {
            None
        };
        if let Some(why) = refused {
            self.toast(&why, false, cx);
            return;
        }
        let names: Vec<String> = self.realistic.queue.iter().map(|id| self.game_title(*id)).collect();
        let s = &self.cards.settings;
        presets.insert(
            0,
            json!({
                "heading": names.join(", ").chars().take(60).collect::<String>(),
                "meta": "",
                "gameEntries": self.realistic.queue,
                "spanSec": self.span_ms(cx) / 1000,
                "model": self.model(),
                "cr": s["grCR"].as_str().unwrap_or("2.0"),
                "diff": s["grDiff"].as_str().unwrap_or("1.2"),
                "goalAuto": self.auto_target(),
                "goalValue": self.goal_typed(cx),
                "ts": now_ms(),
            }),
        );
        self.change_setting("grPresets", Value::Array(presets), cx);
        let said = self.dictionary.t("Kaydedildi.");
        self.toast(&said, true, cx);
    }

    fn load_preset(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.run().is_some() {
            let why = self.dictionary.t("Çalışırken ön ayar yüklenemez.");
            self.toast(&why, false, cx);
            return;
        }
        let Some(p) = items(&self.cards.settings["grPresets"]).get(at).cloned() else { return };
        self.realistic.queue = ids(&p["gameEntries"]).into_iter().filter(|id| self.owned_game(*id).is_some()).collect();
        let seconds = number_of(&p["spanSec"]);
        let seconds = if seconds == 0 { 7200 } else { seconds };
        self.realistic_inputs.duration.pending = Some(seconds);
        self.save_queue(cx);
        self.change_setting("grDurationSec", json!(seconds), cx);
        self.change_setting("grModel", json!(p["model"].as_str().unwrap_or("linear")), cx);
        self.change_setting("grCR", json!(p["cr"].as_str().unwrap_or("2.0")), cx);
        self.change_setting("grDiff", json!(p["diff"].as_str().unwrap_or("1.2")), cx);
        self.change_setting("grTargetAuto", json!(p["goalAuto"] != false), cx);
        self.change_setting("grTarget", json!(number_of(&p["goalValue"])), cx);
        self.fetch_plan(cx);
        let said = self.dictionary.t("Yüklendi.");
        self.toast(&said, true, cx);
    }

    /// The question before a run: it changes the account for good.
    fn ask_start(&mut self, cx: &mut Context<Self>) {
        if self.run().is_some() || self.realistic.starting {
            return;
        }
        if self.realistic.queue.is_empty() {
            let why = self.dictionary.t("Önce sıraya oyun ekle.");
            self.toast(&why, false, cx);
            return;
        }
        let tr = |s: &str| self.dictionary.t(s);
        let span = self.span_ms(cx);
        let options = self.options(cx);
        let plan = self.realistic.plan.clone().unwrap_or_default();
        // the run the engine plans: a slower pace makes it longer than the duration boxes
        let run = Some(number_of(&plan["spanMs"])).filter(|v| *v > 0).unwrap_or(span);
        let goal = number_of(&plan["totalSum"]);
        let title = if goal > 0 {
            fill(tr("# başarım # süreye yayılacak"), &[goal.to_string(), self.duration_label(run)])
        } else {
            fill(tr("Başarımlar # süreye yayılacak"), &[self.duration_label(run)])
        };
        let model = match self.model() {
            "exp" => "üstel (önden yüklemeli)",
            "pareto" => "Pareto (80/20)",
            _ => "doğrusal",
        };
        let names: Vec<String> = self.realistic.queue.iter().map(|id| self.game_title(*id)).collect();
        let mut lines = vec![
            names.join(", "),
            String::new(),
            format!("{} {}", tr("Oyun sayısı:"), self.realistic.queue.len()),
            format!("{} {}", tr("Dağıtım:"), tr(model)),
        ];
        if plan["ok"] == true {
            let how = tr(if self.setting_on("grRandomGap") { "(her seferinde rastgele sapmalı)" } else { "(sabit)" });
            lines.push(format!("{} {} {how}", tr("Ortalama aralık:"), self.interval_label(number_of(&plan["averageIntervalMs"]))));
        }
        let first = items(&plan["queueList"]);
        if !first.is_empty() {
            lines.push(String::new());
            lines.push(tr("İlk açılacaklar:"));
            for a in first.iter().take(5) {
                let rarity = a["rarityPct"].as_f64().map_or(String::new(), |p| format!(" ({})", self.percent(self.tenths(p))));
                lines.push(format!("  · {}{rarity}", a["name"].as_str().unwrap_or_default()));
            }
        }
        for (key, text) in [
            ("protectedFlag", "# başarım oyun tarafından korunduğu için atlanacak."),
            ("ultraSkipped", "# ultra nadir başarım ayara göre atlanacak."),
        ] {
            let skipped = number_of(&plan[key]);
            if skipped > 0 {
                lines.push(fill(tr(text), &[skipped.to_string()]));
            }
        }
        let arg = json!({ "gameEntries": self.realistic.queue, "spanMs": span, "optionList": options });
        self.confirm =
            Some(Confirm { tag: "Gerçekçi Mod", danger: false, title, body: lines.join("\n"), ask: Some(Ask::Realistic(arg)) });
        cx.notify();
    }

    pub fn run_realistic(&mut self, arg: Value, cx: &mut Context<Self>) {
        if self.run().is_some() || self.realistic.starting {
            return;
        }
        self.realistic.starting = true;
        let span = number_of(&arg["spanMs"]);
        let asked = backend::call(&self.app, "realistic:start", arg);
        cx.spawn(async move |shell, cx| {
            let reply = asked.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = shell.update(cx, |shell, cx| shell.started_realistic(&reply, span, cx));
        })
        .detach();
    }

    fn started_realistic(&mut self, reply: &Value, span: u64, cx: &mut Context<Self>) {
        self.realistic.starting = false;
        let tr = |s: &str| self.dictionary.t(s);
        if reply["ok"] != true {
            let why = tr(reply["error"].as_str().unwrap_or("Bilinmeyen hata."));
            self.confirm = Some(Confirm { tag: "Hata", danger: true, title: tr("Başlatılamadı"), body: why, ask: None });
            cx.notify();
            return;
        }
        self.realistic.opened.clear();
        let total = reply["totalSum"].to_string();
        let said = format!(
            "{} · {}",
            fill(tr("# oyun"), &[reply["gameCount"].to_string()]),
            fill(tr("# başarım # süreye yayıldı."), &[total.clone(), self.duration_label(span)])
        );
        let title = tr("Gerçekçi Mod Başladı");
        let body = format!("{} · {}", reply["gameTitle"].as_str().unwrap_or_default(), fill(tr("# başarım"), &[total]));
        let guess = (reply["rarityMissing"] == true).then(|| tr("Nadirlik oranları okunamadı; sıra tahmini, gizli başarımlar sonda."));
        self.notify("notifyBoost", title, body, cx);
        if let Some(guess) = guess {
            self.toast(&guess, false, cx);
        }
        self.push_feed(TITLE, &said, "Çalışıyor", cx);
    }

    fn stop_realistic(&mut self, cx: &mut Context<Self>) {
        if self.run().is_none() {
            return;
        }
        self.realistic.stop_asked = true;
        self.tell("realistic:stop", Value::Null, cx);
        let said = self.dictionary.t("Durduruldu.");
        self.push_feed(TITLE, &said, "Durdu", cx);
    }

    pub fn realistic_tick(&mut self, data: &Value, cx: &mut Context<Self>) {
        if data["runningFlag"] == true || data["isFinished"] != true {
            return;
        }
        // the stop of this page was already written down
        if !std::mem::take(&mut self.realistic.stop_asked) {
            let (opened, total) = (data["openedGames"].to_string(), data["totalSum"].to_string());
            let failed = data["failure"].as_u64().unwrap_or(0) > 0;
            let cause = self.dictionary.t(data["cause"].as_str().unwrap_or("Bitti"));
            let said = format!("{cause} · {}", fill(self.dictionary.t("# / # başarım"), &[opened.clone(), total.clone()]));
            let title = self.dictionary.t("Gerçekçi Mod Bitti");
            let body = fill(self.dictionary.t("# / # başarım açıldı"), &[opened, total]);
            self.notify("notifyBoost", title, body, cx);
            self.push_feed(TITLE, &said, if failed { "Hata" } else { "Başarılı" }, cx);
        }
        // Steam has the new state now, so the next run is shown as it will be
        if self.realistic.restored {
            self.fetch_plan(cx);
        }
    }

    pub fn realistic_opened(&mut self, data: &Value, cx: &mut Context<Self>) {
        let name = data["name"].as_str().unwrap_or_default().to_owned();
        let said = match data["gameTitle"].as_str() {
            Some(game) => format!("{name} · {game}"),
            None => name.clone(),
        };
        self.realistic.opened.push((number_of(&data["appid"]), name));
        self.push_feed("Başarım açıldı", &said, "Başarılı", cx);
    }

    /// The engine took a game with nothing left to unlock out of the saved queue.
    pub fn realistic_queue(&mut self, data: &Value, cx: &mut Context<Self>) {
        let Some(list) = data["grQueue"].as_array() else { return };
        let keep: Vec<u64> = list.iter().filter_map(Value::as_u64).collect();
        self.realistic.completed.extend(data["completed"].as_u64());
        self.cards.settings["grQueue"] = json!(keep);
        let gone: Vec<u64> = self.realistic.queue.iter().copied().filter(|id| !keep.contains(id)).collect();
        if gone.is_empty() {
            return;
        }
        self.realistic.queue.retain(|id| keep.contains(id));
        for id in gone {
            let said = fill(self.dictionary.t("#: açılacak başarımı kalmadı, sıradan çıkarıldı."), &[self.game_title(id)]);
            self.toast(&said, true, cx);
        }
        if self.run().is_none() {
            self.fetch_plan(cx);
        }
    }

    pub fn realistic_page(&self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let games = self.realistic_games(room, window, cx);
        let order = self.realistic_order(room);
        let side = self.realistic_side(cx);
        let column = room.column(320.0);
        let body = if room.stacked() {
            let handle = self.selects.handle("realistic");
            let inside = div()
                .flex()
                .flex_col()
                .child(games.h(px(320.0)).flex_shrink_0().border_b_1().border_color(t.line))
                .child(order.min_h(px((room.h * 0.6).min(420.0))).flex_shrink_0())
                .child(side.flex_shrink_0().bg(t.bar).border_t_1().border_color(t.line));
            kit::scroll("realistic", &handle, inside).flex_1()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(games.w(px(column)).min_h_0().flex_shrink_0().border_r_1().border_color(t.line))
                .child(kit::scroll("gr-order", &self.selects.handle("realistic"), order).flex_1().min_w_0())
                .child(kit::side_column(t, column).child(kit::scroll("gr-side", &self.selects.handle("gr-side"), side).flex_1()))
        };
        div().flex().flex_col().child(self.realistic_head(room, cx)).child(self.realistic_summary(room)).child(body)
    }

    fn realistic_head(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let running = self.run().is_some();
        let ready = !running && !self.realistic.queue.is_empty();
        let left = self.run().map_or(0, |r| number_of(&r["finishTime"]).saturating_sub(now_ms()) / 1000);
        kit::page_bar(t, room, &tr("Tek Oyun · Saat + Başarım"), tr(TITLE)).child(
            div()
                .flex()
                .items_center()
                .gap(px(room.gap(18.0)))
                .child(
                    div().flex().flex_col().items_end().gap(px(4.0)).child(kit::label(t, tr("Çalışmada kalan"), 0.14)).child(
                        div()
                            .font_family(MONO)
                            .text_size(px(18.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.title)
                            .child(format!("{:02}:{:02}:{:02}", left / 3600, left % 3600 / 60, left % 60)),
                    ),
                )
                .child(kit::upright(t, 34.0))
                .child(
                    kit::primary(t, "gr-start", tr("Başlat"), ready)
                        .when(ready, |d| d.on_click(cx.listener(|s, _, _, cx| s.ask_start(cx)))),
                )
                .child(
                    kit::danger(t, "gr-stop", tr("Durdur"), running)
                        .when(running, |d| d.on_click(cx.listener(|s, _, _, cx| s.stop_realistic(cx)))),
                ),
        )
    }

    fn realistic_summary(&self, room: Room) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let run = self.run();
        let plan = self.realistic.plan.as_ref();
        let (id, name) = match run {
            Some(r) => {
                let id = number_of(&r["appid"]);
                let name = Some(self.game_title(id))
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| r["gameTitle"].as_str().unwrap_or("-").to_owned());
                (Some(id), name)
            }
            None => (self.chosen_game(), self.chosen_game().map_or_else(|| "-".into(), |id| self.game_title(id))),
        };
        let opened = run.map_or(0, |r| number_of(&r["openedGames"]));
        let total = run.map_or_else(|| plan.map_or(0, |p| number_of(&p["totalSum"])), |r| number_of(&r["totalSum"]));
        let average =
            run.map(|r| number_of(&r["averageIntervalMs"])).or_else(|| plan.map(|p| number_of(&p["averageIntervalMs"]))).unwrap_or(0);
        let share = if total > 0 { opened as f32 / total as f32 } else { 0.0 };
        let figure = |label: String, value: String, color| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(kit::label(t, label, 0.14))
                .child(div().font_family(MONO).text_size(px(16.0)).font_weight(FontWeight::BOLD).text_color(color).child(value))
        };
        // a low window keeps the rows, not the strip
        let low = room.h <= 620.0;
        let art = match id {
            Some(id) => kit::cover(t, id, 48.0, 48.0, 12.0),
            None => kit::striped(t, 12.0).size(px(48.0)).flex_shrink_0(),
        };
        div()
            .flex_shrink_0()
            .pt(px(if low { 8.0 } else { 16.0 }))
            .pb(px(if low { 8.0 } else { 16.0 }))
            .pr(px(26.0))
            .pl(px(44.0))
            .bg(t.bar)
            .border_b_1()
            .border_color(t.line)
            .child(
                kit::panel(t)
                    .px(px(if low { 16.0 } else { 20.0 }))
                    .py(px(if low { 10.0 } else { 16.0 }))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(if low { 16.0 } else { 24.0 }))
                    .when(!low, |d| d.child(art))
                    .child(
                        div()
                            .min_w(px(170.0))
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(kit::label(t, tr("Oyun"), 0.14))
                            .child(div().text_size(px(15.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(name)),
                    )
                    .child(kit::upright(t, 36.0))
                    .child(figure(tr("Açılan"), format!("{opened} / {total}"), t.ok))
                    .child(figure(tr("Başarımlar arası süre"), self.interval_label(average), t.title))
                    .child(kit::upright(t, 36.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .font_family(MONO)
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .justify_between()
                                    .child(div().text_size(px(12.0)).text_color(t.muted).child(tr("Genel ilerleme")))
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.title)
                                            .child(self.percent(format!("{:.0}", share * 100.0))),
                                    ),
                            )
                            .child(kit::progress(t, 6.0, share.min(1.0), t.info)),
                    ),
            )
    }

    /// What the search finds, under it.
    fn realistic_results(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let r = &self.realistic;
        let found = if r.searching { self.found(cx) } else { return None };
        if found.is_empty() && self.realistic_inputs.search.read(cx).value().trim().is_empty() {
            return None;
        }
        let favorites = self.favorites();
        let stars = self.feature("featFavorites");
        let mut list = div().p(px(6.0)).flex().flex_col().gap(px(2.0)).text_size(px(12.0));
        if found.is_empty() {
            list = list.child(div().px(px(8.0)).py(px(6.0)).text_color(t.off).child(self.dictionary.t("Sonuç yok")));
        }
        for game in &found {
            let id = number_of(&game["appid"]);
            let inside = r.queue.contains(&id);
            let favorite = favorites.contains(&id);
            list = list.child(
                div()
                    .id(("gr-add", id as usize))
                    .px(px(8.0))
                    .py(px(6.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.selected))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.title)
                                    .child(game["name"].as_str().unwrap_or_default().to_owned()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(MONO)
                                    .text_color(t.muted)
                                    .child(self.unit(self.decimal(number_of(&game["playtimeForever"]) as f64 / 60.0), "sa")),
                            ),
                    )
                    .when(stars, |d| {
                        d.child(kit::star(t, ("gr-star", id as usize), favorite).on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.toggle_favorite(id, cx);
                        })))
                    })
                    .child(
                        div()
                            .w(px(24.0))
                            .h(px(28.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(if inside { t.accent } else { t.line_strong })
                            .bg(if inside { t.selected } else { t.bar })
                            .font_family(MONO)
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if inside { t.title } else { t.muted })
                            .child(if inside { "✓" } else { "+" }),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.queue_toggle(id, cx))),
            );
        }
        Some(kit::panel(t).flex().flex_col().child(kit::scroll("gr-results", &self.selects.handle("gr-results"), list).max_h(px(300.0))))
    }

    /// The search, the queue, the duration and the target.
    fn realistic_games(&self, room: Room, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let r = &self.realistic;
        let head = div()
            .id("gr-search")
            .flex_shrink_0()
            .py(px(14.0))
            .pr(px(14.0))
            .pl(px(32.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .border_b_1()
            .border_color(t.line)
            .child(div().flex().items_center().justify_between().child(kit::label(t, tr("Oyun"), 0.16)).child(
                div().font_family(MONO).text_size(px(12.0)).text_color(t.off).child(fill(tr("# oyun"), &[r.queue.len().to_string()])),
            ))
            .child(kit::search_field(t, &self.realistic_inputs.search, window, cx))
            .children(self.realistic_results(cx))
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.realistic.searching = false;
                cx.notify();
            }));

        let run = self.run();
        let mut list = div().p(px(10.0)).flex().flex_col().gap(px(5.0)).text_size(px(12.0));
        if r.queue.is_empty() {
            let hint = if self.overview.owned.is_none() {
                tr("Kütüphane yükleniyor…")
            } else {
                format!("{} + {}", tr("Yukarıdan oyun ara ve"), tr("ile sıraya ekle."))
            };
            list = list.child(div().px(px(10.0)).py(px(30.0)).text_center().line_height(gpui::relative(1.6)).text_color(t.off).child(hint));
        }
        let chosen = self.chosen_game();
        for id in r.queue.iter().copied() {
            let on = chosen == Some(id);
            let playing = run.is_some_and(|run| {
                if run["parallel"] == true {
                    run["playingIds"].as_array().is_none_or(|l| l.iter().any(|x| x.as_u64() == Some(id)))
                } else {
                    run["appid"] == id
                }
            });
            let unlocks = self.owned_game(id).is_none_or(|g| g["hasStats"] != false);
            let kind = if unlocks { t.title } else { t.warn };
            list = list.child(
                div()
                    .id(("gr-row", id as usize))
                    .p(px(8.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(if on { t.accent } else { t.line })
                    .bg(if on { t.hover } else { t.boxed })
                    .cursor_pointer()
                    .child(kit::cover(t, id, 30.0, 30.0, 12.0))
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
                                    .text_color(if on { t.title } else { t.text })
                                    .child(self.game_title(id)),
                            )
                            .child(
                                // breaks between the number and its unit, not inside the number
                                div().flex().flex_wrap().gap_x(px(7.0)).font_family(MONO).text_color(t.muted).children(
                                    self.unit(self.decimal(self.played_hours(id)), "sa")
                                        .split(' ')
                                        .map(str::to_owned)
                                        .map(|w| div().child(w)),
                                ),
                            ),
                    )
                    .when(playing, |d| {
                        d.child(
                            div()
                                .size(px(14.0))
                                .mx(px(-3.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(gpui::Rgba { a: 0.18, ..t.ok })
                                .child(kit::dot(8.0, t.ok)),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(kind)
                            .font_family(MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_color(kind)
                            .child(tr(if unlocks { "BAŞARIM" } else { "SAAT" })),
                    )
                    .child(kit::minus(t, ("gr-drop", id as usize), t.boxed).on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.queue_toggle(id, cx);
                    })))
                    .on_click(cx.listener(move |s, _, _, cx| s.show_game(id, cx))),
            );
        }

        let [h, m, s] = self.realistic_inputs.duration.inputs();
        let auto = self.auto_target();
        let plan = r.plan.as_ref();
        let suitable = plan.map_or(0, |p| {
            let own = number_of(&p["suitableTotal"]);
            let all = if p["parallel"] == true { number_of(&p["suitableQueue"]) } else { 0 };
            if all > 0 { all } else { own }
        });
        let run_ms = plan.map(|p| number_of(&p["spanMs"])).filter(|v| *v > 0).unwrap_or_else(|| self.span_ms(cx));
        let ratio = plan.and_then(|p| p["unlockRatio"].as_f64()).unwrap_or(0.0);
        let span = if ratio > 0.0 && ratio < 0.995 { ((run_ms as f64 * ratio) as u64).max(60_000) } else { run_ms };
        let goal = plan.map_or(0, |p| {
            let queue = number_of(&p["queueTotal"]);
            if queue > 0 { queue } else { number_of(&p["totalSum"]) }
        });
        let target = div()
            .min_w(px(86.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(
                div().flex().items_center().justify_between().gap(px(4.0)).child(kit::label(t, tr("Hedef"), 0.1)).child(
                    div()
                        .id("gr-auto")
                        .h(px(16.0))
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .border_1()
                        .border_color(if auto { t.brand_line } else { t.line_strong })
                        .bg(if auto { t.selected } else { t.boxed })
                        .font_family(MONO)
                        .text_size(px(12.0))
                        .line_height(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if auto { t.title } else { t.muted })
                        .cursor_pointer()
                        .child(kit::spaced(tr("OTO"), 0.08))
                        .on_click(cx.listener(|s, _, _, cx| {
                            let next = !s.auto_target();
                            s.change_setting("grTargetAuto", json!(next), cx);
                            s.realistic.written[0] = None;
                            s.fetch_plan(cx);
                        })),
                ),
            )
            .child(
                kit::panel(t)
                    .h(px(48.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(3.0))
                    .border_color(if auto { t.brand_line } else { t.line_strong })
                    .font_family(MONO)
                    .text_size(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.title)
                    .child(div().w(px(32.0)).text_right().map(|d| {
                        if auto {
                            return d.child(self.realistic_inputs.target.read(cx).value());
                        }
                        d.child(
                            Input::new(&self.realistic_inputs.target)
                                .appearance(false)
                                .h(px(22.0))
                                .px(px(0.0))
                                .text_align(TextAlign::Right)
                                .font_family(MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(14.0)),
                        )
                    }))
                    .child("/")
                    .child(suitable.to_string()),
            );
        let form = div()
            .flex_shrink_0()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(if room.compact { 8.0 } else { 20.0 }))
            .border_t_1()
            .border_color(t.line)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(170.0))
                            .flex()
                            .flex_col()
                            .gap(px(9.0))
                            .child(kit::label(t, tr("Çalışma süresi"), 0.16))
                            .child(kit::clock_field(t, [&h, &m, &s], [tr("SA"), tr("DK"), tr("SN")], false)),
                    )
                    .child(target),
            )
            .child(div().text_size(px(12.0)).line_height(gpui::relative(1.6)).text_center().text_color(t.muted).child(kit::marked(
                &fill(
                    tr("# içinde # başarım açılacak"),
                    &[kit::mark(t.title, false, &self.duration_label(span)), kit::mark(t.title, true, &goal.to_string())],
                ),
                t.muted,
            )));
        div()
            .flex()
            .flex_col()
            .bg(t.bar)
            .child(head)
            .child(kit::scroll("gr-queue", &self.selects.handle("gr-queue"), list).flex_1())
            .child(form)
    }

    /// The next achievement and the order of the selected game.
    fn realistic_order(&self, room: Room) -> Div {
        const ROW: f32 = 52.0;
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let r = &self.realistic;
        let game = self.chosen_game();
        let run = self.run();
        let plan = r.plan.as_ref();
        let all = plan.map_or(&[][..], |p| items(&p["queueList"]));
        let parallel = plan.is_some_and(|p| p["parallel"] == true);
        let own: Vec<&Value> = all.iter().filter(|a| !parallel || a["appid"].as_u64().is_none_or(|id| Some(id) == game)).collect();
        let out = div().pt(px(20.0)).pr(px(26.0)).pb(px(26.0)).pl(px(44.0)).flex().flex_col().gap(px(18.0));

        if let (Some(_), Some(plan), true, None) = (game, plan, own.is_empty(), run) {
            let every_open = number_of(&plan["suitableTotal"]) == 0 && number_of(&plan["totalAchievements"]) > 0;
            let (title, note) = if every_open {
                (
                    tr("Açılacak başarım kalmadı"),
                    fill(
                        tr(
                            "Bu oyunun # başarımının hepsi açık ya da oyun sunucusu tarafından korunuyor. Açılacak bir şey kalmadığı için sıradan çıkarıldı.",
                        ),
                        &[plan["totalAchievements"].to_string()],
                    ),
                )
            } else {
                (tr("Bu oyunda başarım yok"), tr("Steam bu oyun için başarım şeması vermiyor. Sıraya alınmaz."))
            };
            let figure = |name: &str, value: String, color| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(kit::label(t, tr(name), 0.14))
                    .child(div().font_family(MONO).text_size(px(16.0)).font_weight(FontWeight::BOLD).text_color(color).child(value))
            };
            let span = number_of(&plan["spanMs"]);
            return out
                .child(
                    kit::panel(t)
                        .border_color(t.warn)
                        .px(px(18.0))
                        .py(px(16.0))
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .child(kit::dot(7.0, t.warn))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(div().text_size(px(13.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(title))
                                .child(div().text_size(px(12.0)).text_color(t.muted).child(note)),
                        ),
                )
                .child(
                    kit::panel(t)
                        .px(px(20.0))
                        .py(px(16.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(24.0))
                        .child(figure("Sadece Saat", self.duration_label(span), t.title))
                        .child(kit::upright(t, 34.0))
                        .child(figure("Başarım", tr("Yok"), t.warn))
                        .child(kit::upright(t, 34.0))
                        .child(figure("Davranış", tr("Sıradan çıkarıldı"), t.title)),
                );
        }

        let band_color = |band: Option<usize>| band.map_or(t.off, |b| [t.muted, t.muted, t.info, t.title, t.danger][b]);
        let rarity_text = |pct: Option<f64>| pct.map_or_else(|| "-".to_owned(), |p| self.percent(self.tenths(p)));
        // the next one
        let (next, about, rarity, position) = match run {
            Some(run) => {
                let mut name = run["upNext"].as_str().unwrap_or("-").to_owned();
                if run["parallel"] == true
                    && let Some(title) = run["gameTitle"].as_str()
                {
                    name = format!("{name} · {title}");
                }
                let every = self.interval_label(number_of(&run["averageIntervalMs"]));
                let rank = (number_of(&run["openedGames"]) + 1).to_string();
                let (name, about) = if run["achievementsDone"] == true {
                    (tr("Başarımlar bitti"), tr("Süre sonuna kadar saat toplanıyor"))
                } else {
                    (name, fill(tr("yaklaşık # içinde açılacak · sıra: #"), &[every, rank]))
                };
                (name, about, run["upNextPct"].as_f64(), run["upNextPos"].as_f64())
            }
            None => match own.first() {
                Some(first) => {
                    let mut at = number_of(&first["timeValue"]);
                    if at == 0 {
                        at = plan.map_or(0, |p| number_of(&p["averageIntervalMs"]));
                    }
                    (
                        first["name"].as_str().unwrap_or("-").to_owned(),
                        fill(tr("yaklaşık # içinde açılacak · sıra: #"), &[self.interval_label(at), "1".into()]),
                        first["rarityPct"].as_f64(),
                        first["pos"].as_f64(),
                    )
                }
                None => {
                    let about = match (&r.failed, game) {
                        (Some(why), _) => tr(why),
                        (None, Some(id)) => format!("{} {}", tr("Başarım şeması okunuyor…"), self.game_title(id)),
                        (None, None) => tr("Önce soldan bir oyun ekle."),
                    };
                    ("-".into(), about, None, None)
                }
            },
        };
        let upcoming = kit::panel(t)
            .border_color(t.brand_line)
            .p(px(16.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .size(px(60.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(t.brand_line)
                    .bg(t.hover)
                    .child(kit::gem(25.5, t.title)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().text_size(px(15.0)).font_weight(FontWeight::BOLD).text_color(t.title).child(next))
                    .child(div().text_size(px(12.0)).text_color(t.muted).child(about)),
            )
            .child(kit::badge(rarity_text(rarity), band_color(band(rarity, position))));

        // the order
        let opened: Vec<&str> = r.opened.iter().filter(|(id, _)| !parallel || Some(*id) == game).map(|(_, n)| n.as_str()).collect();
        let total =
            if parallel { (own.len() + opened.len()) as u64 } else { run.map_or_else(|| own.len() as u64, |x| number_of(&x["totalSum"])) };
        let mut list = div().flex().flex_col();
        if own.is_empty() {
            let hint =
                if r.queue.is_empty() { "Soldan oyun ekle, açılma sırası burada görünecek." } else { "Açılacak başarım yok." };
            list = list.child(div().py(px(36.0)).text_center().text_size(px(12.0)).text_color(t.off).child(tr(hint)));
        }
        // rows far from what is on screen only keep their room
        let gone = f32::from(-self.selects.handle("realistic").offset().y) / kit::zoom();
        let mut at = if room.stacked() { 510.0 } else { 190.0 };
        let mut last = "";
        for (i, a) in own.iter().take(LIST_MAX).enumerate() {
            let pct = a["rarityPct"].as_f64();
            let level = band(pct, a["pos"].as_f64());
            let kind = band_name(level);
            if kind != last {
                last = kind;
                at += 30.0;
                let line = || div().flex_1().h(gpui::px(1.0)).bg(t.line);
                list = list.child(
                    div()
                        .h(px(30.0))
                        .flex_shrink_0()
                        .pt(px(4.0))
                        .px(px(2.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.off)
                        .child(line())
                        .child(kit::caps(tr(kind), 0.14))
                        .child(line()),
                );
            }
            at += ROW;
            let row = div().h(px(ROW)).flex_shrink_0();
            if at < gone - 300.0 || at > gone + room.h + 300.0 {
                list = list.child(row);
                continue;
            }
            let name = a["name"].as_str().unwrap_or_default();
            let done = opened.contains(&name);
            let color = band_color(level);
            let state = if done { t.ok } else { color };
            list = list.child(
                row.px(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .border_b_1()
                    .border_color(t.hover)
                    .child(
                        div()
                            .w(px(26.0))
                            .flex_shrink_0()
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .text_color(t.off)
                            .child(format!("#{}", i + 1)),
                    )
                    .child(
                        div()
                            .size(px(33.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(11.0))
                            .border_1()
                            .border_color(if done { t.ok } else { t.line_strong })
                            .bg(t.hover)
                            .child(kit::gem(14.0, state)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if done { t.ok } else { t.title })
                            .child(name.to_owned()),
                    )
                    .child(kit::badge(tr(kind), color))
                    .child(
                        div()
                            .w(px(52.0))
                            .flex_shrink_0()
                            .text_right()
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(color)
                            .child(rarity_text(pct)),
                    )
                    .child(
                        div()
                            .w(px(92.0))
                            .flex_shrink_0()
                            .text_right()
                            .whitespace_nowrap()
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .text_color(t.muted)
                            .child(if done { tr("AÇILDI") } else { self.time_label(number_of(&a["timeValue"])) }),
                    ),
            );
        }
        if own.len() > LIST_MAX {
            let more = fill(tr("… ve # başarım daha"), &[(own.len() - LIST_MAX).to_string()]);
            list = list.child(div().py(px(12.0)).text_center().text_size(px(12.0)).text_color(t.off).child(more));
        }
        out.child(div().flex().flex_col().flex_shrink_0().gap(px(10.0)).child(kit::label(t, tr("Sırada"), 0.16)).child(upcoming)).child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .pb(px(10.0))
                        .mb(px(6.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(t.line)
                        .child(kit::label(t, tr("Açılma Sırası"), 0.16))
                        .child(div().font_family(MONO).text_size(px(12.0)).text_color(t.off).child(format!("{} / {total}", opened.len()))),
                )
                .child(list),
        )
    }

    /// Always with one digit after the point.
    pub fn tenths(&self, value: f64) -> String {
        let text = format!("{value:.1}");
        if matches!(self.language.as_str(), "en" | "zh") { text } else { text.replace('.', ",") }
    }

    /// The question mark with an explanation under the pointer.
    fn hint(&self, id: &'static str, text: &str) -> impl IntoElement {
        let t = self.theme;
        div()
            .id(id)
            .w(px(14.0))
            .flex_shrink_0()
            .text_center()
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .text_color(t.muted)
            .hover(move |s| s.text_color(t.title))
            .child("?")
            .tooltip(self.tip(text))
    }

    /// Simple and advanced settings.
    fn realistic_side(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tr = |s: &str| self.dictionary.t(s);
        let s = &self.cards.settings;
        let advanced = s["grLevel"] == "advanced";
        let game = self.chosen_game();
        let played = game.map_or(0.0, |id| self.played_hours(id));
        let (completion, difficulty, entered) = completion_and_difficulty(s, game.unwrap_or(0), played);
        let plan = self.realistic.plan.as_ref();
        let section = |title: &str| div().flex().flex_col().flex_shrink_0().gap(px(10.0)).child(kit::label(t, tr(title), 0.16));
        let note = |text: String, size: f32| div().text_size(px(size)).line_height(gpui::relative(1.6)).text_color(t.muted).child(text);
        let choices = |name: &'static str, key: &'static str, usual: &str, look: Look, list: &[(&str, &str)], cx: &mut Context<Self>| {
            let now = s[key].as_str().unwrap_or(usual).to_owned();
            let list = list.iter().map(|(value, text)| (value.to_string(), tr(text))).collect();
            self.select(name, look, &now, list, cx, move |s, value, _, cx| s.choose(key, value, cx))
        };
        let open = Look::open(t);

        let mut levels =
            div().p(px(3.0)).flex().flex_shrink_0().gap(px(4.0)).rounded_full().bg(t.boxed).border_1().border_color(t.line_strong);
        for (id, text, on) in [("simple", "Basit", !advanced), ("advanced", "Gelişmiş", advanced)] {
            levels = levels.child(
                div()
                    .id(id)
                    .flex_1()
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(if on { t.brand_line } else { gpui::rgba(0) })
                    .when(on, |d| d.bg(t.selected))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if on { t.title } else { t.muted })
                    .cursor_pointer()
                    .child(kit::caps(tr(text), 0.12))
                    .on_click(cx.listener(move |s, _, _, cx| s.change_setting("grLevel", json!(id), cx))),
            );
        }

        // the completion time of the selected game, in both views
        let completion_box = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(kit::label(t, tr("Oyunun %100 süresi"), 0.16).flex_shrink_0())
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(t.title)
                            .child(game.map_or_else(String::new, |id| self.game_title(id))),
                    )
                    .child(self.hint("gr-tc-hint", "Oyunu başarımlarının tamamıyla bitirmek kaç saat sürer. Ana hikayenin değil, hepsini toplamanın süresi. Boş bırakırsan oyun türünden tahmin edilir; bu tahmin oynadığın süreye dayandığından çok oynadığın oyunlarda şişer. Değer oyun başına hatırlanır.")),
            )
            .child(
                div()
                    .relative()
                    .child(kit::number_field(t, &self.realistic_inputs.completion, Look { side: 44.0, ..open }, 13.0))
                    .child(
                        div()
                            .absolute()
                            .right(px(12.0))
                            .top_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(t.off)
                            .child(tr("saat")),
                    ),
            );

        let run_ms = plan.map(|p| number_of(&p["spanMs"])).filter(|v| *v > 0).unwrap_or_else(|| self.span_ms(cx));
        let total = plan.map_or(0, |p| number_of(&p["totalAchievements"]));
        let unlocked = plan.map_or(0, |p| number_of(&p["unlockedState"]));
        let suitable = plan.map_or(0, |p| number_of(&p["suitableTotal"]));
        let scale = if total > 0 { total } else { suitable } as f64;
        let expected = (scale * (played / (completion * difficulty).max(0.1))).min(scale);

        let mut behaviour = kit::rows(t);
        for (key, label) in
            [("grAuto", "Sırayı otomatik başlat"), ("grRandomGap", "Rastgele aralık"), ("grSkipUltraRare", "Ultra Nadir Başarımları Atla")]
        {
            behaviour = behaviour.child(
                kit::row(t, 12.0, key == "grSkipUltraRare")
                    .gap(px(12.0))
                    .child(div().flex_1().min_w_0().child(tr(label)))
                    .child(kit::switch(t, key, self.setting_on(key)).on_click(cx.listener(move |s, _, _, cx| s.flip_realistic(key, cx)))),
            );
        }
        let behaviour = section("Davranış").child(behaviour);

        let mut out = div().p(px(18.0)).flex().flex_col().gap(px(18.0)).child(levels);
        if advanced {
            out = out.child(behaviour).child(completion_box);

            let mut speed = kit::rows(t);
            for (at, label, about, mark) in [
                (0, "Hız çarpanı", "Tüm çizelgeyi sıkıştırır ya da gevşetir. 0,5 iki kat hızlıdır.", "×"),
                (1, "Ultra nadir bekleme", "Başarımların en nadir onda biri bu kadar kat daha uzun bekler ve hep sonda açılır.", "×"),
                (2, "Telafi payı", "Geride kalanlar sürenin ilk yüzde kaçında açılır.", "%"),
                (3, "Bitmiş oyunda sıkıştır", "Oynanan süre bitiş süresini geçtiyse çizelge bu orana iner.", "%"),
            ] {
                speed = speed.child(
                    kit::row(t, 11.0, at == 3)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(tr(label))
                                .child(div().line_height(gpui::relative(1.5)).text_color(t.off).child(tr(about))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(5.0))
                                .child(div().w(px(78.0)).child(kit::number_field(t, &self.realistic_inputs.pace[at], Look::inner(t), 13.0)))
                                .child(div().text_color(t.off).child(mark)),
                        ),
                );
            }
            let finished = played > 0.0 && played >= completion;
            let pace_note = match game {
                None => tr("Önce soldan bir oyun ekle."),
                Some(id) => {
                    let values = [self.game_title(id), format!("{played:.0}"), format!("{completion:.0}")];
                    if finished && self.setting_on("grAutoDuration") && !self.realistic.duration_touched {
                        fill(
                            tr(
                                "# zaten bitmiş sayılıyor (# saat oynanmış, bitiş # saat). Süre ayarlardan belirlendiği için sıkıştırma uygulanmaz.",
                            ),
                            &values,
                        )
                    } else if finished {
                        let mut values = values.to_vec();
                        values.push(float(&s["grFinishedRatio"]).unwrap_or(50.0).to_string());
                        fill(tr("# zaten bitmiş sayılıyor (# saat oynanmış, bitiş # saat). Çizelge %# oranına sıkıştırıldı."), &values)
                    } else {
                        let ultra = float(&s["grUltraMultiplier"]).unwrap_or(3.0).to_string();
                        fill(
                            tr("Oyun henüz bitmemiş (# / # saat), sıkıştırma uygulanmıyor. Ultra nadir başarımlar # kat daha uzun bekler."),
                            &[format!("{played:.0}"), format!("{completion:.0}"), ultra],
                        )
                    }
                }
            };
            out = out.child(section("Hız").child(speed).child(note(pace_note, 12.0)));

            let model = choices(
                "grModel",
                "grModel",
                "linear",
                open,
                &[("linear", "Doğrusal · eşit aralık"), ("exp", "Üstel · önden yüklemeli"), ("pareto", "Pareto · 80/20")],
                cx,
            );
            let about = match self.model() {
                "exp" => "Başta sık, sonra seyrek. Gerçek oyuncu da ilk saatlerde daha çok başarım alır.",
                "pareto" => "Başarımların büyük kısmı sürenin ilk beşte birinde açılır. En hızlı, en dikkat çekici.",
                _ => "Başarımlar süre boyunca eşit aralıklarla açılır. En sakin görünüm.",
            };
            out = out.child(section("Dağıtım Modeli").child(model).child(note(tr(about), 12.0)));

            let figure = |label: &str, value: String, color, last: bool| {
                kit::row(t, 10.0, last)
                    .child(div().min_w_0().child(tr(label)))
                    .child(div().flex_shrink_0().font_family(MONO).font_weight(FontWeight::BOLD).text_color(color).child(value))
            };
            let kinds = choices(
                "grCR2",
                "grCR",
                "2.0",
                Look { height: 26.0, side: 8.0, ..Look::inner(t) },
                &[
                    ("auto", "Elle girilen Tc"),
                    ("1.5", "Hikaye · 1.5×"),
                    ("2.0", "Orta · 2.0×"),
                    ("2.5", "Açık dünya · 2.5×"),
                    ("4.0", "Sandbox · 4.0×"),
                ],
                cx,
            );
            let pace = if played > 0.0 && expected.round() > 0.0 { self.decimal(expected.round() / played) } else { "-".into() };
            let hours = game.map_or_else(|| "-".into(), |_| self.unit(self.decimal(played), "sa"));
            let open_by_now = if total > 0 { format!("{:.0} / {total}", expected.round()) } else { "-".into() };
            out = out.child(
                section("Oyun Verisi · HLTB").child(
                    kit::rows(t)
                        .child(
                            kit::row(t, 10.0, false)
                                .child(div().min_w_0().child(tr("Oyun türü · CR")))
                                .child(kinds.w(px(126.0)).flex_shrink_0()),
                        )
                        .child(figure("Oynadığın süre · t", hours, t.title, false))
                        .child(figure("Beklenen açılmış · A(t)", open_by_now, t.ok, false))
                        .child(figure("Başarım hızı", format!("{pace} / {}", tr("sa")), t.title, true)),
                ),
            );

            let hard = choices(
                "grDiff2",
                "grDiff",
                "1.2",
                open,
                &[
                    ("0.8", "Kolay · hızlı oyuncu"),
                    ("1.2", "Normal · ortalama oyuncu"),
                    ("2.0", "Zor · vakit harcayan"),
                    ("3.5", "Ekstrem · her şeyi toplayan"),
                ],
                cx,
            );
            let hours = if suitable > 0 && total > 0 { suitable as f64 / total as f64 * completion * difficulty } else { 0.0 };
            let remaining = if hours == 0.0 {
                "-".into()
            } else if hours < 1.0 {
                self.unit(format!("{:.0}", hours * 60.0), "dk")
            } else {
                self.unit(format!("{hours:.0}"), "sa")
            };
            let left = plan.map_or_else(|| "-".into(), |_| suitable.to_string());
            out = out.child(section("Kalan Başarım Zorluğu").child(hard).child(
                kit::rows(t).child(figure("Kalan başarım", left, t.warn, false)).child(figure(
                    "Kalanlar için tahmini süre",
                    remaining,
                    t.title,
                    true,
                )),
            ));
        } else {
            let kind = choices(
                "grCR",
                "grCR",
                "2.0",
                open,
                &[
                    ("1.5", "Kısa hikaye oyunu"),
                    ("2.0", "Orta uzunlukta"),
                    ("2.5", "Uzun · açık dünya"),
                    ("4.0", "Bitmeyen · sandbox"),
                    ("auto", "Kendim saat gireceğim"),
                ],
                cx,
            );
            let hard = choices(
                "grDiff",
                "grDiff",
                "1.2",
                open,
                &[
                    ("0.8", "Kolay - hikayeyle gelir"),
                    ("1.2", "Normal - biraz uğraşır"),
                    ("2.0", "Zor - çok uğraştırır"),
                    ("3.5", "Çok zor - ustalık ister"),
                ],
                cx,
            );
            let explain = match game {
                Some(id) => {
                    let source = if entered {
                        tr("girdiğin değer")
                    } else {
                        let kind = match s["grCR"].as_str().unwrap_or("2.0") {
                            "1.5" => "kısa hikâye oyunu",
                            "2.0" => "orta uzunlukta oyun",
                            "2.5" => "uzun açık dünya oyunu",
                            "4.0" => "bitmeyen sandbox oyunu",
                            "auto" => "elle girilen süre",
                            _ => "tür tahmini",
                        };
                        fill(tr("# varsayımı"), &[tr(kind)])
                    };
                    let level = tr(match s["grDiff"].as_str().unwrap_or("1.2") {
                        "0.8" => "kolay",
                        "2.0" => "zor",
                        "3.5" => "çok zor",
                        _ => "normal",
                    });
                    let first = fill(
                        tr("#: # saat oynanmış. Bitiş süresi # saat kabul edildi (#), zorluk: #."),
                        &[self.game_title(id), format!("{played:.0}"), format!("{completion:.0}"), source, level],
                    );
                    let behind = (expected - unlocked as f64).round().max(0.0);
                    let second = fill(
                        tr("Bu kadar oynanmışken # başarım açılmış olmalıydı; açılan #, geride kalan #."),
                        &[format!("{:.0}", expected.round()), unlocked.to_string(), format!("{behind:.0}")],
                    );
                    let goal = plan.map_or(0, |p| number_of(&p["totalSum"]));
                    let third = fill(tr("# içinde # başarım açılır."), &[self.duration_label(run_ms), goal.to_string()]);
                    format!("{first} {second} {third}")
                }
                None => tr("Önce soldan bir oyun ekle."),
            };
            out = out
                .child(completion_box)
                .child(section("Oyun Ne Kadar Sürüyor").child(kind))
                .child(section("Başarımlar Ne Kadar Zor").child(hard).child(note(explain, 11.0)))
                .child(behaviour);
        }

        let mut library = kit::rows(t);
        for (key, label, explain) in [
            (
                "grParallel",
                "Oyunları aynı anda oynat",
                Some(
                    "Açıkken sıradaki oyunlar beşer beşer birlikte açık kalır, saat yükselticideki gibi: bir gruptaki oyunların başarımları kendi planına göre aynı süre içinde açılır, grubun süresi en uzun oyununki kadardır, sonra sıradaki beş oyun gelir. Kapalıyken oyunlar tek tek sırayla oynatılır ve süreleri toplanır.",
                ),
            ),
            ("grKeepHours", "Başarımlar bitince saati sürdür", None),
            (
                "grAutoDuration",
                "Süreyi ayarlara göre belirle",
                Some(
                    "Açıkken oturum süresi ayarlardan hesaplanır: bu başarımları gerçek bir oyuncunun kazanması ne kadar sürerdi (bitiş süresi × açılacak başarımların oranı × zorluk). Bitiş süresi 60 saatse hepsinin açılması da 60 saati bulur. Süre 15 dakika ile 999 saat arasında tutulur. Süre alanına elle değer yazarsan otomatik hesap o oturumda devreye girmez.",
                ),
            ),
            (
                "grCatchUp",
                "Gecikmiş başarımları hızlandır",
                Some(
                    "Oyun saatlerce oynanmış ama başarımları açılmamışsa geride kalan başarımlar birikir. Açıkken bunlar oturumun ilk beşte birinde hızla açılır, sonra ritim normale döner. Birikim oynanma süresine bağlıdır: bir saatlik oyunda birkaç başarım, yüz saatlik oyunda çok daha fazlası.",
                ),
            ),
        ] {
            library = library.child(
                kit::row(t, 12.0, key == "grCatchUp")
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(div().min_w_0().child(tr(label)))
                            .when_some(explain, |d, text| d.child(self.hint(label, text))),
                    )
                    .child(kit::switch(t, key, self.setting_on(key)).on_click(cx.listener(move |s, _, _, cx| s.flip_realistic(key, cx)))),
            );
        }
        let backlog = plan.and_then(|p| p["accumulation"].as_f64()).unwrap_or(0.0);
        if backlog > 0.0 && self.setting_on("grCatchUp") {
            let backlog = format!("{backlog:.0}");
            let text = match game {
                Some(id) if plan.is_some_and(|p| p["finishedFlag"] == true) => fill(
                    tr("#: # saat oynanmış, bitiş süresini geçmiş. Kalan # başarımın hepsi geride kalmış sayılır ve saniyede bir açılır."),
                    &[self.game_title(id), format!("{played:.0}"), suitable.to_string()],
                ),
                Some(id) => fill(
                    tr(
                        "#: # saat oynanmış, # başarım geride kalmış. Geride kalanlar oturumun ilk beşte birinde açılır, sonrası normal ritimde sürer.",
                    ),
                    &[self.game_title(id), format!("{played:.0}"), backlog],
                ),
                None => fill(tr("# başarım geride kalmış; oturumun ilk beşte birinde açılır."), &[backlog]),
            };
            library = library.child(div().pb(px(12.0)).line_height(gpui::relative(1.5)).text_color(t.muted).child(text));
        }
        out = out.child(section("Kütüphane").child(library));

        let mut saved = div().flex().flex_col().flex_shrink_0().gap(px(10.0)).child(
            kit::plain(t, "gr-save", tr("Ön ayar olarak kaydet"))
                .font_weight(FontWeight::BOLD)
                .on_click(cx.listener(|s, _, _, cx| s.save_preset(cx))),
        );
        let presets = items(&s["grPresets"]);
        if !presets.is_empty() {
            let mut rows = kit::rows(t).px(px(12.0));
            for (at, p) in presets.iter().enumerate() {
                let seconds = number_of(&p["spanSec"]);
                let meta = match p["gameEntries"].as_array() {
                    Some(games) if seconds > 0 => format!(
                        "{} · {} · {}",
                        self.duration_label(seconds * 1000),
                        fill(tr("# oyun"), &[games.len().to_string()]),
                        tr(match p["model"].as_str() {
                            Some("exp") => "üstel (önden yüklemeli)",
                            Some("pareto") => "Pareto (80/20)",
                            _ => "doğrusal",
                        })
                    ),
                    _ => p["meta"].as_str().unwrap_or_default().to_owned(),
                };
                rows = rows.child(
                    kit::row(t, 9.0, at + 1 == presets.len())
                        .id(("gr-preset", at))
                        .cursor_pointer()
                        .child(
                            div()
                                .size(px(20.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(t.line_strong)
                                .bg(t.bar)
                                .font_family(MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.title)
                                .child((at + 1).to_string()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(div().truncate().child(p["heading"].as_str().unwrap_or("-").to_owned()))
                                .child(div().font_family(MONO).text_color(t.muted).child(meta)),
                        )
                        .child(kit::minus(t, ("gr-preset-drop", at), t.bar).on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            let mut list = items(&s.cards.settings["grPresets"]).to_vec();
                            if at < list.len() {
                                list.remove(at);
                            }
                            s.change_setting("grPresets", Value::Array(list), cx);
                        })))
                        .on_click(cx.listener(move |s, _, _, cx| s.load_preset(at, cx))),
                );
            }
            saved = saved.child(rows);
        }
        out.child(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_time_as_the_page_computes_it() {
        // nothing entered: played hours times the kind of game, five times the ratio for a game never played
        assert_eq!(completion_and_difficulty(&json!({}), 1, 10.0), (20.0, 1.0, false));
        assert_eq!(completion_and_difficulty(&json!({}), 1, 0.0).0, 10.0);
        let entered = json!({ "grTcGame": { "1": 12 }, "grDiff": "3.5" });
        assert_eq!(completion_and_difficulty(&entered, 1, 100.0), (12.0, 1.9, true));
    }

    #[test]
    fn rarity_bands() {
        assert_eq!(
            (band(None, Some(0.0)), band(None, Some(0.9)), band(Some(30.0), None), band(None, None)),
            (Some(0), Some(4), Some(1), None)
        );
    }
}
