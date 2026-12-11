//! Realistic Mode planning: which achievements a run unlocks, when each comes and how long the whole run lasts.
//! Pure functions, the same numbers as the Electron version's src/core/realisticPlan.js.

use crate::achievements::Shown;
use serde_json::Value;
use std::collections::HashMap;

pub const HOUR: f64 = 3_600_000.0;
pub const MIN_SPAN_MS: f64 = 15.0 * 60_000.0;
/// the most the duration field can hold
pub const MAX_SPAN_MS: f64 = 999.0 * HOUR;
/// games open at the same time: more of them sent so many unlocks to Steam at once
pub const TOGETHER_MAX: usize = 5;
/// the pace of the overdue achievements: one a second (measured: 200 writes down to 0.3 s apart, none refused)
pub const FAST_GAP_MS: u64 = 1000;
/// at most this part of the queue counts as backlog
pub const DELAY_UPPER_LIMIT: f64 = 0.6;
/// from this place in a game's list (0 the most common, 1 the rarest): ultra rare, the grind of a completionist
pub const ULTRA_POS: f64 = 0.9;
/// up to this place the story of a game is typically over; the backlog squeeze never reaches past it
pub const STORY_POS: f64 = 0.35;

/// JavaScript's Math.round: halves go up, also below zero.
fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

// `x || 1` of a sum
fn or_one(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

fn rounded_pct(x: f64) -> f64 {
    round(x * 10.0) / 10.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Linear,
    /// frequent at first, then sparse: a real player gets more achievements in the first hours
    Exp,
    /// 80% of the achievements in 20% of the time
    Pareto,
}

impl Model {
    pub fn name(self) -> &'static str {
        match self {
            Model::Linear => "linear",
            Model::Exp => "exp",
            Model::Pareto => "pareto",
        }
    }
}

/// The proportional time (0..1) of the unlock at `p` (0..1) of the run.
pub fn model_ratio(p: f64, model: Model) -> f64 {
    let q = p.clamp(0.0, 1.0);
    match model {
        Model::Exp => {
            let k = 2.5f64;
            (1.0 - (-k * q).exp()) / (1.0 - (-k).exp())
        }
        Model::Pareto => q.powf(0.2f64.ln() / 0.8f64.ln()),
        Model::Linear => q,
    }
}

pub fn is_ultra_rare(pos: Option<f64>) -> bool {
    pos.is_some_and(|p| p.is_finite() && p >= ULTRA_POS)
}

/// The place of every achievement of a game, from its percentage. Steam gives one decimal, so many achievements can read the same: a band is never cut through
/// such a group, all of them take the place of the middle of the group. Unknown percentages get no place.
pub fn rarity_positions(list: &[(&str, Option<f64>)]) -> HashMap<String, f64> {
    let mut known: Vec<(usize, &str, f64)> =
        list.iter().filter_map(|(n, r)| r.filter(|x| x.is_finite()).map(|x| (*n, x))).enumerate().map(|(i, (n, x))| (i, n, x)).collect();
    known.sort_by(|p, q| rounded_pct(q.2).total_cmp(&rounded_pct(p.2)).then(p.0.cmp(&q.0)));
    let mut out = HashMap::new();
    let mut i = 0;
    while i < known.len() {
        let mut j = i;
        while j + 1 < known.len() && rounded_pct(known[j + 1].2) == rounded_pct(known[i].2) {
            j += 1;
        }
        let pos = ((i + j) as f64 / 2.0) / known.len() as f64;
        for k in &known[i..=j] {
            out.insert(k.1.to_owned(), pos);
        }
        i = j + 1;
    }
    out
}

/// One achievement of a run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub api_name: String,
    pub name: String,
    pub rarity: Option<f64>,
    pub pos: Option<f64>,
    pub ultra: bool,
    /// ms from the start of the run (of the game's part when it runs alone)
    pub time: u64,
    /// one of the squeezed backlog
    pub fast: bool,
    /// with the games at the same time every item carries its own game
    pub app_id: u32,
    pub game_title: String,
    pub order: usize,
    pub retries: u32,
}

/// A game read for a run: its unlockable achievements from the most common to the rarest.
#[derive(Debug, Clone, Default)]
pub struct Prepared {
    pub game_title: String,
    pub queue: Vec<Item>,
    pub rarity_missing: bool,
    pub suitable_total: usize,
    pub protected: usize,
    pub ultra_skipped: usize,
    pub total: usize,
    pub unlocked: usize,
}

/// Orders the locked, writable achievements of a game for a run. `goal` trims from the most common; 0 keeps all.
pub fn prepare(list: &[Shown], rarity_ok: bool, title: String, ultra_skip: bool, goal: usize) -> Prepared {
    let named: Vec<(&str, Option<f64>)> = list.iter().map(|a| (a.api_name.as_str(), a.rarity)).collect();
    let places = rarity_positions(&named);
    let pos_of = |a: &Shown| places.get(&a.api_name).copied();
    let mut suitable: Vec<&Shown> = list.iter().filter(|a| !a.achieved && !a.protected).collect();
    let protected = list.iter().filter(|a| !a.achieved && a.protected).count();
    let before = suitable.len();
    if ultra_skip {
        suitable.retain(|a| !is_ultra_rare(pos_of(a)));
    }
    let ultra_skipped = before - suitable.len();
    // known percentages from the highest down (on one decimal, as shown, so a group that reads the same keeps the schema order), unknown ones after them, the hidden
    // ones last of all; the sort is stable
    let weight = |a: &Shown| match a.rarity.filter(|r| r.is_finite()) {
        Some(r) => rounded_pct(r),
        None if a.hidden => -2.0,
        None => -1.0,
    };
    suitable.sort_by(|x, y| weight(y).total_cmp(&weight(x)));
    let kept = if goal > 0 && goal < suitable.len() { &suitable[..goal] } else { &suitable[..] };
    Prepared {
        game_title: title,
        queue: kept
            .iter()
            .map(|a| {
                let pos = pos_of(a);
                Item {
                    api_name: a.api_name.clone(),
                    name: a.name.clone(),
                    rarity: a.rarity,
                    pos,
                    ultra: is_ultra_rare(pos),
                    ..Default::default()
                }
            })
            .collect(),
        rarity_missing: !rarity_ok,
        suitable_total: suitable.len(),
        protected,
        ultra_skipped,
        total: list.len(),
        unlocked: list.iter().filter(|a| a.achieved).count(),
    }
}

// ---- the options of a run ----

/// JavaScript's unary plus: NaN where it gives NaN.
fn num(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) if s.trim().is_empty() => 0.0,
        Some(Value::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    }
}

/// `+v || fallback`
fn num_or(v: Option<&Value>, fallback: f64) -> f64 {
    let n = num(v);
    if n.is_nan() || n == 0.0 { fallback } else { n }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn id_map(v: Option<&Value>) -> impl Iterator<Item = (u32, &Value)> {
    v.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, _)| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|(k, v)| Some((k.parse().ok()?, v)))
}

/// The options of a run, completed and kept in range whatever the page sends.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// 0 = all
    pub goal_value: f64,
    pub goal_auto: bool,
    pub auto_span: bool,
    /// what is left of each game's target when a run is resumed; wins over the others
    pub goal_by_game: HashMap<u32, f64>,
    pub tc_by_game: HashMap<u32, f64>,
    pub model: Model,
    pub random_interval: bool,
    pub ultra_rare_skip: bool,
    pub auto_order: bool,
    pub parallel: bool,
    pub continue_hours: bool,
    pub accelerate_delayed: bool,
    pub speed_multiplier: f64,
    pub ultra_multiplier: f64,
    pub compensation_share: f64,
    pub finished_ratio: f64,
    pub tc_hours: f64,
    pub difficulty_value: f64,
    /// a resumed run that already got the automatic duration: the "finished game" compression is not laid on it twice
    pub auto_span_applied: bool,
    /// minutes played, by game
    pub playtime: HashMap<u32, f64>,
}

impl Options {
    pub fn from_json(g: &Value) -> Options {
        let at = |k: &str| g.get(k);
        let not_false = |k: &str| at(k) != Some(&Value::Bool(false));
        Options {
            goal_value: num_or(at("goalValue"), 0.0).max(0.0),
            goal_auto: truthy(at("goalAuto")),
            auto_span: truthy(at("autoSpan")),
            goal_by_game: id_map(at("goalByGame")).map(|(k, v)| (k, num_or(Some(v), 0.0).floor().clamp(0.0, 100_000.0))).collect(),
            tc_by_game: id_map(at("tcByGame"))
                .map(|(k, v)| (k, num_or(Some(v), 0.0).clamp(0.0, 20_000.0)))
                .filter(|(_, v)| *v > 0.0)
                .collect(),
            model: match at("model").and_then(Value::as_str) {
                Some("exp") => Model::Exp,
                Some("pareto") => Model::Pareto,
                _ => Model::Linear,
            },
            random_interval: not_false("randomInterval"),
            ultra_rare_skip: truthy(at("ultraRareSkip")),
            auto_order: not_false("autoOrder"),
            // on unless switched off, so a run saved by an older version is read the way the page now starts one
            parallel: not_false("parallel"),
            continue_hours: not_false("continueHours"),
            accelerate_delayed: truthy(at("accelerateDelayed")),
            speed_multiplier: num_or(at("speedMultiplier"), 1.0).clamp(0.1, 4.0),
            ultra_multiplier: num_or(at("ultraMultiplier"), 3.0).clamp(1.0, 10.0),
            compensation_share: num_or(at("compensationShare"), 0.2).clamp(0.02, 0.9),
            finished_ratio: num_or(at("finishedRatio"), 0.5).clamp(0.05, 1.0),
            // the Electron version reads `Math.max(1, +x || 0) || 20`, which is never 20
            tc_hours: num_or(at("tcHours"), 0.0).max(1.0),
            difficulty_value: num_or(at("difficultyValue"), 0.0).max(0.1),
            auto_span_applied: truthy(at("autoSpanApplied")),
            playtime: id_map(at("playtime")).map(|(k, v)| (k, num_or(Some(v), 0.0))).collect(),
        }
    }

    /// Minutes played.
    pub fn played(&self, app_id: u32) -> f64 {
        self.playtime.get(&app_id).copied().unwrap_or(0.0)
    }

    /// The completion time of one game: its own value, or the one given for the queue.
    pub fn tc_for(&self, app_id: u32) -> f64 {
        self.tc_by_game.get(&app_id).copied().filter(|v| *v > 0.0).unwrap_or(self.tc_hours.max(1.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub speed_multiplier: f64,
    pub ultra_multiplier: f64,
    pub compensation_share: f64,
    /// the playtime has already passed the completion time
    pub finished: bool,
    pub finished_ratio: f64,
}

pub fn timing(app_id: u32, pick: &Options) -> Timing {
    let played_hours = pick.played(app_id) / 60.0;
    Timing {
        speed_multiplier: pick.speed_multiplier,
        ultra_multiplier: pick.ultra_multiplier,
        compensation_share: pick.compensation_share,
        finished: played_hours > 0.0 && played_hours >= pick.tc_for(app_id),
        finished_ratio: if pick.auto_span_applied { 1.0 } else { pick.finished_ratio },
    }
}

/// The backlog: what a real player would have unlocked by this playtime, minus what is unlocked.
pub fn backlog(total: usize, unlocked: usize, playtime_min: f64, tc_hours: f64, difficulty: f64) -> f64 {
    let total = total as f64;
    let played_hours = (playtime_min / 60.0).max(0.0);
    let tc = tc_hours.max(1.0);
    let difficulty = if difficulty.is_nan() || difficulty == 0.0 { 1.2 } else { difficulty }.max(0.1);
    if total == 0.0 || played_hours == 0.0 {
        return 0.0;
    }
    let expected = total.min(total * (played_hours / (tc * difficulty)));
    round(expected - unlocked as f64).max(0.0)
}

/// A game's backlog for a run: 0 when the option is off.
pub fn accumulation(app_id: u32, h: &Prepared, pick: &Options) -> f64 {
    if !pick.accelerate_delayed {
        return 0.0;
    }
    backlog(h.total, h.unlocked, pick.played(app_id), pick.tc_for(app_id), pick.difficulty_value)
}

/// Writes the unlock times into the queue (ms from the start). The backlog goes first and fast, but only common ones before the end of a story; the ultra rare ones
/// always come after all the others.
pub fn place_times(queue: &mut [Item], duration_ms: f64, model: Model, accumulation: f64, a: &Timing) {
    let n = queue.len();
    if n == 0 {
        return;
    }
    // faster than 1 squeezes the unlocks into the start; slower stretches the run itself (plan_games), not the times
    let speed = (if a.speed_multiplier.is_nan() || a.speed_multiplier == 0.0 { 1.0 } else { a.speed_multiplier }).clamp(0.1, 1.0);
    let ultra = (if a.ultra_multiplier.is_nan() || a.ultra_multiplier == 0.0 { 3.0 } else { a.ultra_multiplier }).clamp(1.0, 10.0);
    let share = (if a.compensation_share.is_nan() || a.compensation_share == 0.0 { 0.2 } else { a.compensation_share }).clamp(0.02, 0.9);
    let finished_ratio = if a.finished {
        (if a.finished_ratio.is_nan() || a.finished_ratio == 0.0 { 0.5 } else { a.finished_ratio }).clamp(0.05, 1.0)
    } else {
        1.0
    };
    let active = round(duration_ms * speed * finished_ratio).max(60_000.0);

    let kinds: Vec<(Option<f64>, bool)> = queue
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let pos = x.pos.filter(|p| p.is_finite()).or_else(|| x.rarity.filter(|r| r.is_finite()).map(|_| i as f64 / n as f64));
            (pos, x.ultra)
        })
        .collect();
    let mut eligible = 0;
    while eligible < n && !kinds[eligible].1 && kinds[eligible].0.is_some_and(|p| p < STORY_POS) {
        eligible += 1;
    }
    let fast = ((n as f64 * DELAY_UPPER_LIMIT).floor()).min(accumulation.max(0.0)).min(eligible as f64).max(0.0) as usize;
    let fast_duration = if fast > 0 { round(active * share) } else { 0.0 };
    let rest = active - fast_duration;
    let weights: Vec<f64> = kinds[fast..].iter().map(|(_, u)| if *u { ultra.max(1.0) } else { 1.0 }).collect();
    let total_weight = or_one(weights.iter().sum::<f64>());
    let mut cumulative = 0.0;
    for (i, x) in queue.iter_mut().enumerate() {
        if i < fast {
            x.time = round(fast_duration * ((i + 1) as f64 / fast as f64)) as u64;
            x.fast = true;
        } else {
            cumulative += weights[i - fast];
            x.time = (fast_duration + round(rest * model_ratio(cumulative / total_weight, model))) as u64;
            x.fast = false;
        }
    }
    // a model that bends the curve must not bring an ultra rare one in front of the others
    let last_ordinary = queue.iter().zip(&kinds).filter(|(_, k)| !k.1).map(|(x, _)| x.time).max().unwrap_or(0);
    for (x, k) in queue.iter_mut().zip(&kinds) {
        if k.1 && x.time < last_ordinary {
            x.time = last_ordinary;
        }
    }
}

/// How long a real player needs to earn `count` of a game's `total` achievements.
pub fn hours_for_count(count: f64, total: f64, tc_hours: f64, difficulty: f64) -> f64 {
    if total.is_nan() || count.is_nan() || total <= 0.0 || count <= 0.0 {
        return 0.0;
    }
    (count / total) * tc_hours * difficulty
}

/// A game in the plan.
#[derive(Debug, Clone)]
pub struct Planned {
    pub app_id: u32,
    /// index into the entries given to `plan_games`
    pub entry: usize,
    pub goal: usize,
    pub queue: Vec<Item>,
    pub slot_start: u64,
    pub slot_ms: u64,
    /// a finished game of an automatic run: its unlocks take turns with the others of its group at Steam's pace
    pub paced: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub app_ids: Vec<u32>,
    pub start_ms: u64,
    pub span_ms: u64,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub span_ms: u64,
    pub auto: bool,
    pub parallel: bool,
    pub games: Vec<Planned>,
    pub groups: Vec<Group>,
}

struct Figures {
    total: f64,
    left: f64,
    tc: f64,
    difficulty: f64,
    denominator: f64,
    played_hours: f64,
    behind: f64,
}

fn paced_game(g: &Figures, catch_up: bool) -> bool {
    catch_up && g.played_hours > 0.0 && g.played_hours >= g.tc
}

// What the playtime already pays for goes at Steam's pace; only the rest takes the time of the completion time.
fn auto_hours(g: &Figures, count: f64, catch_up: bool) -> f64 {
    let backlog = if catch_up { count.min(g.behind) } else { 0.0 };
    (backlog * FAST_GAP_MS as f64) / HOUR + hours_for_count(count - backlog, g.total, g.tc, g.difficulty)
}

/// Decides for the whole queue at once how many achievements each game unlocks and how long the run lasts.
/// `auto_span_allowed` is false for a run that has to fit a given time (the schedule's range).
pub fn plan_games(entries: &[(u32, &Prepared)], pick: &Options, given_span_ms: f64, auto_span_allowed: bool) -> Plan {
    let figures: Vec<Figures> = entries
        .iter()
        .map(|(app_id, h)| {
            let total = h.total as f64;
            let tc = pick.tc_for(*app_id);
            let difficulty =
                (if pick.difficulty_value.is_nan() || pick.difficulty_value == 0.0 { 1.0 } else { pick.difficulty_value }).max(0.1);
            let denominator = (tc * difficulty).max(0.1);
            let played_hours = pick.played(*app_id) / 60.0;
            let expected = if total > 0.0 { total.min(total * (played_hours / denominator)) } else { 0.0 };
            let behind = round(expected - h.unlocked as f64).max(0.0);
            Figures { total, left: h.suitable_total as f64, tc, difficulty, denominator, played_hours, behind }
        })
        .collect();
    let auto = pick.auto_span && auto_span_allowed;
    let parallel = pick.parallel && entries.len() > 1;
    let fixed = |i: usize| pick.goal_by_game.get(&entries[i].0).copied();
    let runs = |i: usize| match fixed(i) {
        Some(f) => f.floor() > 0.0,
        None => figures[i].left > 0.0,
    };
    let playing: Vec<usize> = (0..entries.len()).filter(|i| runs(*i)).collect();
    let groups: Vec<Vec<usize>> = if parallel { playing.chunks(TOGETHER_MAX).map(<[usize]>::to_vec).collect() } else { Vec::new() };
    let catch_up = pick.accelerate_delayed;
    let hours_of = |i: usize| {
        let g = &figures[i];
        let count = if pick.goal_auto { g.left } else { g.left.min(if pick.goal_value > 0.0 { pick.goal_value } else { g.left }) };
        auto_hours(g, count, catch_up)
    };
    let weight_of = |i: usize| if auto { hours_of(i) } else { figures[i].left };
    let weights: Vec<f64> = groups
        .iter()
        .map(|grp| {
            let sum: f64 = grp.iter().filter(|i| paced_game(&figures[**i], catch_up)).map(|i| weight_of(*i)).sum();
            grp.iter().filter(|i| !paced_game(&figures[**i], catch_up)).map(|i| weight_of(*i)).fold(sum.max(0.0), f64::max)
        })
        .collect();
    let mut span = if given_span_ms.is_nan() || given_span_ms == 0.0 { HOUR } else { given_span_ms }.max(60_000.0);
    if auto {
        let hours: f64 = if parallel { weights.iter().sum() } else { (0..entries.len()).map(hours_of).sum() };
        span = round((hours * HOUR).clamp(MIN_SPAN_MS, MAX_SPAN_MS));
    }
    let weight_sum = or_one(weights.iter().sum::<f64>());
    let mut slot_from = vec![0.0; entries.len()];
    let mut slot_part = vec![0.0; entries.len()];
    let mut from = 0.0;
    for (gi, grp) in groups.iter().enumerate() {
        let part = if groups.len() > 1 { weights[gi] / weight_sum } else { 1.0 };
        for i in grp {
            (slot_from[*i], slot_part[*i]) = (from, part);
        }
        from += part;
    }
    let total_left = or_one(figures.iter().map(|g| g.left).sum::<f64>());
    let mut games: Vec<Planned> = (0..entries.len())
        .map(|i| {
            let g = &figures[i];
            let share = if parallel { span * slot_part[i] } else { span * (g.left / total_left) };
            let goal = if let Some(f) = fixed(i) {
                g.left.min(f.floor().max(0.0))
            } else if pick.goal_auto {
                if auto {
                    g.left
                } else {
                    let by_time = round(g.behind + g.total * (share / HOUR) / g.denominator);
                    g.left.min(by_time).max(if g.left > 0.0 { 1.0 } else { 0.0 })
                }
            } else if pick.goal_value > 0.0 {
                g.left.min(pick.goal_value)
            } else {
                g.left
            };
            let goal = goal.max(0.0) as usize;
            let queue = entries[i].1.queue.iter().take(goal).cloned().collect();
            Planned { app_id: entries[i].0, entry: i, goal, queue, slot_start: 0, slot_ms: 0, paced: false }
        })
        .collect();
    // a slower pace stretches the whole run; the targets above are worked out on the time before it
    let stretch =
        (if pick.speed_multiplier.is_nan() || pick.speed_multiplier == 0.0 { 1.0 } else { pick.speed_multiplier }).clamp(1.0, 4.0);
    if stretch > 1.0 && auto_span_allowed {
        span = round((span * stretch).min(MAX_SPAN_MS));
    }
    for (i, g) in games.iter_mut().enumerate() {
        g.slot_start = round(span * slot_from[i]) as u64;
        g.slot_ms = round(span * slot_part[i]) as u64;
    }
    if auto {
        for i in groups.iter().flatten() {
            games[*i].paced = paced_game(&figures[*i], catch_up);
        }
    }
    let groups = groups
        .iter()
        .map(|grp| Group {
            app_ids: grp.iter().map(|i| entries[*i].0).collect(),
            start_ms: games[grp[0]].slot_start,
            span_ms: games[grp[0]].slot_ms,
        })
        .collect();
    Plan { span_ms: span as u64, auto, parallel, games, groups }
}

/// A game of a run at the same time, for `merge_parallel`.
pub struct Together {
    pub app_id: u32,
    pub game_title: String,
    pub queue: Vec<Item>,
    pub slot_start: u64,
    pub slot_ms: u64,
    pub paced: bool,
    pub accumulation: f64,
    pub timing: Timing,
}

/// The games at the same time as ONE timeline, by time; a game keeps its own order. The finished games of a group take turns at Steam's pace.
pub fn merge_parallel(mut games: Vec<Together>, span_ms: u64, model: Model) -> Vec<Item> {
    let mut starts: Vec<u64> = Vec::new();
    for g in games.iter().filter(|g| g.paced) {
        if !starts.contains(&g.slot_start) {
            starts.push(g.slot_start);
        }
    }
    for start in starts {
        let members: Vec<usize> = (0..games.len()).filter(|i| games[*i].paced && games[*i].slot_start == start).collect();
        let longest = members.iter().map(|i| games[*i].queue.len()).max().unwrap_or(0);
        let mut n = 0u64;
        for round in 0..longest {
            for i in &members {
                if let Some(x) = games[*i].queue.get_mut(round) {
                    n += 1;
                    x.time = n * FAST_GAP_MS;
                }
            }
        }
    }
    let mut all = Vec::new();
    for g in &mut games {
        let start = if g.slot_ms > 0 { g.slot_start } else { 0 };
        if !g.paced {
            let span = if g.slot_ms > 0 { g.slot_ms } else { span_ms };
            place_times(&mut g.queue, span as f64, model, g.accumulation, &g.timing);
        }
        for (i, mut x) in g.queue.drain(..).enumerate() {
            x.app_id = g.app_id;
            x.game_title.clone_from(&g.game_title);
            x.order = i;
            x.time += start;
            all.push(x);
        }
    }
    all.sort_by(|a, b| a.time.cmp(&b.time).then(if a.app_id == b.app_id { a.order.cmp(&b.order) } else { std::cmp::Ordering::Equal }));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(name: &str, rarity: Option<f64>, achieved: bool, hidden: bool) -> Shown {
        Shown {
            api_name: name.into(),
            name: name.into(),
            description: String::new(),
            achieved,
            icon: None,
            unlock_time: None,
            rarity,
            protected: false,
            hidden,
        }
    }

    #[test]
    fn ratios() {
        assert_eq!(model_ratio(0.5, Model::Linear), 0.5);
        assert!((model_ratio(0.5, Model::Exp) - 0.777_299_861_174_691_2).abs() < 1e-12);
        assert!((model_ratio(0.3, Model::Pareto) - 0.000_169_317_476_537_156_08).abs() < 1e-15);
        assert!((model_ratio(0.8, Model::Pareto) - 0.2).abs() < 1e-9);
    }

    // The expected numbers below come from the Electron version's src/core/realisticPlan.js run on the same input.
    fn queue(n: usize) -> Vec<Item> {
        (0..n)
            .map(|i| {
                let pos = i as f64 / n as f64;
                Item {
                    api_name: format!("a{i}"),
                    rarity: Some(90.0 - i as f64 * (85.0 / n as f64)),
                    pos: Some(pos),
                    ultra: is_ultra_rare(Some(pos)),
                    ..Default::default()
                }
            })
            .collect()
    }

    fn times(q: &[Item]) -> Vec<u64> {
        q.iter().map(|x| x.time).collect()
    }

    #[test]
    fn places_like_the_electron_version() {
        let mut q = queue(10);
        let a = Timing { speed_multiplier: 1.0, ultra_multiplier: 3.0, compensation_share: 0.2, finished: false, finished_ratio: 0.5 };
        place_times(&mut q, 3_600_000.0, Model::Pareto, 3.0, &a);
        assert_eq!(times(&q), [240000, 480000, 720000, 720000, 720056, 721043, 728303, 761517, 874640, 3600000]);
        let mut q = queue(8);
        let a = Timing { speed_multiplier: 0.5, ultra_multiplier: 4.0, compensation_share: 0.3, finished: true, finished_ratio: 0.4 };
        place_times(&mut q, 7_200_000.0, Model::Exp, 0.0, &a);
        assert_eq!(times(&q), [421034, 729069, 954432, 1119312, 1239940, 1328194, 1392761, 1440000]);
        assert_eq!(backlog(40, 10, 600.0, 20.0, 1.2), 7.0);
    }

    fn prepared(total: usize, left: usize, unlocked: usize) -> Prepared {
        Prepared { queue: queue(left), suitable_total: left, total, unlocked, ..Default::default() }
    }

    fn sample() -> Vec<(u32, Prepared)> {
        [(10, (40, 30, 10)), (20, (12, 12, 0)), (30, (100, 80, 20)), (40, (5, 0, 5)), (50, (20, 20, 0)), (60, (30, 25, 5)), (70, (9, 9, 0))]
            .into_iter()
            .map(|(id, (t, l, u))| (id, prepared(t, l, u)))
            .collect()
    }

    fn pick(extra: serde_json::Value) -> Options {
        let mut base = serde_json::json!({ "goalAuto": true, "autoSpan": true, "parallel": true, "accelerateDelayed": true, "speedMultiplier": 1.5, "tcHours": 20,
            "tcByGame": { "20": 5 }, "difficultyValue": 1.2, "playtime": { "10": 600, "20": 400, "30": 60 }, "goalValue": 0, "goalByGame": {} });
        for (k, v) in extra.as_object().unwrap() {
            base[k] = v.clone();
        }
        Options::from_json(&base)
    }

    fn summary(p: &Plan) -> Vec<(u32, usize, u64, u64, bool)> {
        p.games.iter().map(|g| (g.app_id, g.goal, g.slot_start, g.slot_ms, g.paced)).collect()
    }

    #[test]
    fn plans_like_the_electron_version() {
        let all = sample();
        let entries: Vec<(u32, &Prepared)> = all.iter().map(|(id, h)| (*id, h)).collect();
        let o = pick(serde_json::json!({}));
        let p = plan_games(&entries, &o, 7_200_000.0, true);
        assert_eq!((p.span_ms, p.auto, p.parallel), (259_200_000, true, true));
        let half = 129_600_000;
        assert_eq!(
            summary(&p),
            [
                (10, 30, 0, half, false),
                (20, 12, 0, half, true),
                (30, 80, 0, half, false),
                (40, 0, 0, 0, false),
                (50, 20, 0, half, false),
                (60, 25, 0, half, false),
                (70, 9, half, half, false)
            ]
        );
        assert_eq!(
            p.groups,
            [
                Group { app_ids: vec![10, 20, 30, 50, 60], start_ms: 0, span_ms: half },
                Group { app_ids: vec![70], start_ms: half, span_ms: half }
            ]
        );

        let merged = merge_parallel(
            p.games
                .iter()
                .filter(|g| !g.queue.is_empty())
                .map(|g| Together {
                    app_id: g.app_id,
                    game_title: format!("G{}", g.app_id),
                    queue: g.queue.clone(),
                    slot_start: g.slot_start,
                    slot_ms: g.slot_ms,
                    paced: g.paced,
                    accumulation: accumulation(g.app_id, entries[g.entry].1, &o),
                    timing: timing(g.app_id, &o),
                })
                .collect(),
            p.span_ms,
            Model::Linear,
        );
        let at = |x: &Item| (x.app_id, x.api_name.clone(), x.time);
        assert_eq!(merged.len(), 176);
        assert_eq!(
            merged[..6].iter().map(at).collect::<Vec<_>>(),
            (0..6).map(|i| (20, format!("a{i}"), (i + 1) * 1000)).collect::<Vec<_>>()
        );
        let tail: Vec<_> = merged[173..].iter().map(at).collect();
        assert_eq!(tail, [(70, "a6".into(), 230_400_000), (70, "a7".into(), 244_800_000), (70, "a8".into(), 259_200_000)]);

        let o = pick(serde_json::json!({ "autoSpan": false, "parallel": false, "speedMultiplier": 1 }));
        let p = plan_games(&entries, &o, 7_200_000.0, true);
        assert_eq!((p.span_ms, p.auto, p.parallel, p.groups.len()), (7_200_000, false, false, 0));
        let goals: Vec<usize> = p.games.iter().map(|g| g.goal).collect();
        assert_eq!(goals, [8, 12, 4, 0, 1, 1, 1]);

        let o = pick(serde_json::json!({ "goalAuto": false, "goalValue": 7, "autoSpan": false, "goalByGame": { "30": 4 } }));
        let p = plan_games(&entries[..3], &o, 5_400_000.0, false);
        assert_eq!((p.span_ms, p.parallel), (5_400_000, true));
        assert_eq!(summary(&p), [(10, 7, 0, 5_400_000, false), (20, 7, 0, 5_400_000, false), (30, 4, 0, 5_400_000, false)]);
    }

    #[test]
    fn options_as_the_page_sends_them() {
        let o = Options::from_json(
            &serde_json::json!({ "model": "pareto", "randomInterval": false, "goalByGame": { "7": "3.9", "x": 2 }, "tcByGame": { "5": 0 } }),
        );
        assert_eq!((o.model, o.random_interval, o.parallel, o.continue_hours, o.auto_order), (Model::Pareto, false, true, true, true));
        assert_eq!((o.goal_by_game.get(&7), o.goal_by_game.len(), o.tc_by_game.len()), (Some(&3.0), 1, 0));
        assert_eq!((o.tc_hours, o.difficulty_value, o.speed_multiplier, o.ultra_multiplier), (1.0, 0.1, 1.0, 3.0));
    }

    #[test]
    fn equal_percentages_share_a_place() {
        let p = rarity_positions(&[("a", Some(50.0)), ("b", Some(10.04)), ("c", Some(10.0)), ("d", None), ("e", Some(1.0))]);
        assert_eq!((p["a"], p["b"], p["c"], p["e"], p.get("d")), (0.0, 0.375, 0.375, 0.75, None));
    }

    #[test]
    fn common_first_hidden_last() {
        let list = [
            shown("rare", Some(2.0), false, false),
            shown("hidden", None, false, true),
            shown("unknown", None, false, false),
            shown("common", Some(80.0), false, false),
            shown("done", Some(90.0), true, false),
        ];
        let h = prepare(&list, true, "G".into(), false, 0);
        let order: Vec<&str> = h.queue.iter().map(|x| x.api_name.as_str()).collect();
        assert_eq!(order, ["common", "rare", "unknown", "hidden"]);
        assert_eq!((h.suitable_total, h.total, h.unlocked), (4, 5, 1));
        assert_eq!(prepare(&list, true, "G".into(), false, 2).queue.len(), 2);
    }
}
