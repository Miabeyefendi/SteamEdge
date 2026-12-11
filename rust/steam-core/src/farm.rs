//! Card farming over time, with the rules of src/core/farmController.js: which games are open, when the next one comes, what fast mode does.
//!
//! There is no timer here. The app calls `step` about once a second with the time and opens what comes out; the tests give it any time they like.
//!
//! Fast mode: Steam drops cards for a game only after 2 hours of playtime. Games under that are first run together until they pass it (warm-up,
//! Steam counts every open game), then all of them stay open and the list is sent again every 10 to 15 seconds (rotation): a drop comes when it is.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use std::collections::{HashMap, HashSet};

/// One game left: it is opened once and stays open. A game whose session is restarted all the time does not drop its cards.
const SINGLE_GAME_TICK_MS: u64 = 80_000;
/// Complete badge reads in a row that must miss a queued game before it counts as finished.
pub const MISSING_READS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Sequential,
    Most,
    Least,
    Priority,
    Fast,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "sequential" => Mode::Sequential,
            "most" => Mode::Most,
            "least" => Mode::Least,
            "priority" => Mode::Priority,
            "fast" => Mode::Fast,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Sequential => "sequential",
            Mode::Most => "most",
            Mode::Least => "least",
            Mode::Priority => "priority",
            Mode::Fast => "fast",
        }
    }
}

/// Why a farm stopped; the page and the statistics read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    User,
    Finished,
    /// A game's time is up and moving on is off
    Duration,
    /// A game's cards are gone and moving on is off
    GameFinished,
    Boost,
    Setting,
    Schedule,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Cause::User => "user",
            Cause::Finished => "finished",
            Cause::Duration => "duration",
            Cause::GameFinished => "gameFinished",
            Cause::Boost => "boost",
            Cause::Setting => "setting",
            Cause::Schedule => "schedule",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub app_id: u32,
    pub name: String,
    pub remaining: u32,
    pub playtime_min: u32,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Starts the queue again at its end
    pub looping: bool,
    /// Moves on when a game's time is up or its cards are gone
    pub auto_next: bool,
    /// A new order every round (sequential idling)
    pub shuffle: bool,
    /// Games open at once in fast mode
    pub max_games: usize,
    pub min_playtime_min: u32,
    pub rotate_min_ms: u64,
    pub rotate_max_ms: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            looping: true,
            auto_next: true,
            shuffle: false,
            max_games: 32,
            min_playtime_min: 120,
            rotate_min_ms: 10_000,
            rotate_max_ms: 15_000,
        }
    }
}

/// Where a farm is, to go on from there after a pause.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Place {
    pub index: usize,
    pub passed_ms: u64,
    pub session_start: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// The games this farm wants open from now on
    Play(Vec<u32>),
    Stopped {
        cause: Cause,
        was_running: bool,
    },
    /// A line for events.log
    Note(&'static str, String),
}

/// What the page shows of a running farm.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub mode: Mode,
    /// Fast mode only: "warmup" or "rotate:<app id>"
    pub phase: Option<String>,
    /// Fast mode: every game it keeps open. The other modes take the open games from the engine.
    pub open: Option<Vec<u32>>,
    pub current: Option<u32>,
    pub elapsed_ms: u64,
    pub duration_ms: u64,
    pub held: bool,
    pub session_start: u64,
    pub game_count: usize,
}

#[derive(Debug, Clone)]
enum Phase {
    /// One game at a time, `duration_ms` each
    Round,
    Warmup {
        batch: Vec<u32>,
        hot: Vec<u32>,
        need_ms: u64,
        from: u64,
        next_refresh: u64,
    },
    Rotate {
        pool: Vec<u32>,
        wait_ms: u64,
    },
}

pub struct Farm {
    pub mode: Mode,
    pub games: Vec<Game>,
    pub options: Options,
    pub duration_ms: u64,
    pub index: usize,
    pub running: bool,
    pub session_start: u64,
    pub current: Option<u32>,
    phase: Phase,
    started_at: u64,
    deadline: u64,
    held_at: Option<u64>,
    // fast warm-up: the time held in this batch
    held_ms: u64,
    // the one game that is open and was already sent
    single_sent: Option<u32>,
    missing: HashMap<u32, u32>,
    hot_at: usize,
    random: StdRng,
    out: Vec<Out>,
}

impl Farm {
    pub fn start(mode: Mode, games: Vec<Game>, duration_ms: u64, mut options: Options, from: Option<Place>, now: u64) -> Self {
        Self::seeded(mode, games, duration_ms, &mut options, from, now, rand::rng().random())
    }

    fn seeded(mode: Mode, mut games: Vec<Game>, duration_ms: u64, options: &mut Options, from: Option<Place>, now: u64, seed: u64) -> Self {
        options.max_games = options.max_games.clamp(1, 32);
        options.rotate_max_ms = options.rotate_max_ms.max(options.rotate_min_ms);
        match mode {
            Mode::Most => games.sort_by_key(|g| std::cmp::Reverse(g.remaining)),
            Mode::Least => games.sort_by_key(|g| g.remaining),
            _ => {}
        }
        let mut farm = Farm {
            mode,
            games,
            options: options.clone(),
            duration_ms: if duration_ms > 0 { duration_ms } else { 30 * 60_000 },
            index: 0,
            running: true,
            session_start: from.map(|f| f.session_start).filter(|s| *s > 0).unwrap_or(now),
            current: None,
            phase: Phase::Round,
            started_at: now,
            deadline: 0,
            held_at: None,
            held_ms: 0,
            single_sent: None,
            missing: HashMap::new(),
            hot_at: 0,
            random: StdRng::seed_from_u64(seed),
            out: Vec::new(),
        };
        let detail = format!("mode={} games={}", mode.name(), farm.games.len());
        farm.note("farm.start", if duration_ms > 0 { format!("{detail} durationMs={duration_ms}") } else { detail });
        if farm.options.shuffle {
            farm.shuffle();
        }
        if let Some(from) = from {
            farm.index = from.index.min(farm.games.len().saturating_sub(1));
        }
        if farm.games.is_empty() {
            farm.stop(Cause::Finished);
        } else if mode == Mode::Fast {
            farm.next_batch(now);
        } else {
            farm.run_round(now, from.map_or(0, |f| f.passed_ms));
        }
        farm
    }

    /// What has to be done since the last call.
    pub fn take(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    /// Moves the farm to `now`.
    pub fn step(&mut self, now: u64) -> Vec<Out> {
        if self.running && self.held_at.is_none() {
            match &self.phase {
                Phase::Round if now >= self.deadline => self.round_time_up(now),
                Phase::Warmup { batch, hot, need_ms, from, next_refresh } => {
                    let spent = now.saturating_sub(*from);
                    if spent >= need_ms + self.held_ms {
                        let (batch, minimum) = (batch.clone(), self.options.min_playtime_min);
                        // this batch is past the threshold: it stays open in the rotation too
                        self.games.iter_mut().filter(|g| batch.contains(&g.app_id)).for_each(|g| g.playtime_min = minimum);
                        self.next_batch(now);
                    } else if !hot.is_empty() && now >= *next_refresh {
                        let left = need_ms + self.held_ms - spent;
                        self.refresh_warmup(now, left);
                    }
                }
                Phase::Rotate { .. } if now >= self.deadline => self.rotate(now),
                _ => {}
            }
        }
        self.take()
    }

    fn note(&mut self, name: &'static str, detail: String) {
        self.out.push(Out::Note(name, detail));
    }

    fn play(&mut self, ids: Vec<u32>) {
        self.out.push(Out::Play(ids));
    }

    fn shuffle(&mut self) {
        self.games.shuffle(&mut self.random);
    }

    fn rotate_ms(&mut self) -> u64 {
        let (low, high) = (self.options.rotate_min_ms, self.options.rotate_max_ms);
        self.random.random_range(low..=high)
    }

    pub fn stop(&mut self, cause: Cause) {
        let was_running = self.running;
        if was_running {
            self.note("farm.stop", format!("cause={}", cause.name()));
        }
        self.running = false;
        (self.current, self.single_sent, self.phase) = (None, None, Phase::Round);
        self.out.push(Out::Stopped { cause, was_running });
    }

    // ---- one game after the other ----

    fn run_round(&mut self, now: u64, passed_ms: u64) {
        if !self.running || self.games.is_empty() {
            return;
        }
        if self.index >= self.games.len() {
            if !self.options.looping {
                self.stop(Cause::Finished);
                return;
            }
            self.index = 0;
            if self.options.shuffle {
                self.shuffle();
            }
        }
        let id = self.games[self.index].app_id;
        self.current = Some(id);
        let single = self.games.len() == 1;
        if !(single && self.single_sent == Some(id)) {
            self.play(vec![id]);
        }
        self.single_sent = single.then_some(id);
        self.phase = Phase::Round;
        self.started_at = now.saturating_sub(passed_ms);
        self.deadline = now + self.duration_ms.saturating_sub(passed_ms).max(1000);
    }

    fn round_time_up(&mut self, now: u64) {
        if !self.options.auto_next {
            self.stop(Cause::Duration);
            return;
        }
        self.index += 1;
        self.run_round(now, 0);
    }

    // ---- fast mode ----

    // The list is read again before each batch: a game whose cards ran out meanwhile is not opened again
    fn next_batch(&mut self, now: u64) {
        let minimum = self.options.min_playtime_min;
        let cold: Vec<&Game> = self.games.iter().filter(|g| g.playtime_min < minimum).take(self.options.max_games).collect();
        if cold.is_empty() {
            self.index = 0;
            self.phase = Phase::Rotate { pool: Vec::new(), wait_ms: 0 };
            self.refresh_pool(now);
            return;
        }
        // The games already past the threshold do not wait for the warm-up: they are open from the first minute, in the room left
        let room = self.options.max_games - cold.len();
        let hot: Vec<u32> = self.games.iter().filter(|g| g.playtime_min >= minimum).take(room).map(|g| g.app_id).collect();
        let need_ms = cold.iter().map(|g| u64::from(minimum - g.playtime_min) * 60_000).max().unwrap_or(0);
        let batch: Vec<u32> = cold.iter().map(|g| g.app_id).collect();
        (self.started_at, self.held_ms, self.hot_at) = (now, 0, 0);
        self.phase = Phase::Warmup { batch, hot, need_ms, from: now, next_refresh: now };
        self.refresh_warmup(now, need_ms);
    }

    // Steam drops a card when the list of open games is refreshed: with hot games it is, one of them in front each time
    fn refresh_warmup(&mut self, now: u64, left_ms: u64) {
        let rotate = self.rotate_ms();
        let Phase::Warmup { batch, hot, next_refresh, .. } = &mut self.phase else { return };
        self.current = Some(if hot.is_empty() { batch[0] } else { hot[self.hot_at % hot.len()] });
        self.hot_at += 1;
        *next_refresh = now + if hot.is_empty() { left_ms } else { rotate.min(left_ms) };
        let open = batch.iter().chain(hot.iter()).copied().collect();
        self.play(open);
    }

    /// The games of the rotation: the first ones that still have cards. When one finishes the next one comes in.
    fn refresh_pool(&mut self, now: u64) {
        if !self.running || !matches!(self.phase, Phase::Rotate { .. }) {
            return;
        }
        let pool: Vec<u32> = self.games.iter().take(self.options.max_games).map(|g| g.app_id).collect();
        let ids: Vec<String> = pool.iter().take(12).map(u32::to_string).collect();
        self.note("farm.pool", format!("count={} ids={}", pool.len(), ids.join(",")));
        if pool.is_empty() {
            self.stop(Cause::Finished);
            return;
        }
        self.phase = Phase::Rotate { pool, wait_ms: 0 };
        self.single_sent = None;
        self.rotate(now);
    }

    fn rotate(&mut self, now: u64) {
        if !self.running || self.held_at.is_some() {
            return;
        }
        let wait = self.rotate_ms();
        let Phase::Rotate { pool, wait_ms } = &mut self.phase else { return };
        let id = pool[self.index % pool.len()];
        let single = pool.len() == 1;
        *wait_ms = if single { SINGLE_GAME_TICK_MS } else { wait };
        let (all, wait) = (pool.clone(), *wait_ms);
        self.index += 1;
        self.current = Some(id);
        if !single || self.single_sent != Some(id) {
            self.play(all);
            self.single_sent = single.then_some(id);
        }
        (self.started_at, self.deadline) = (now, now + wait);
    }

    // ---- another device plays ----

    /// Steam counts nothing while another device plays a game of the account: the clocks stand still.
    pub fn hold(&mut self, now: u64) {
        if self.running && self.held_at.is_none() {
            self.held_at = Some(now);
        }
    }

    pub fn release(&mut self, now: u64) -> Vec<Out> {
        if let Some(at) = self.held_at.take().filter(|_| self.running) {
            let held = now.saturating_sub(at);
            self.started_at += held;
            self.held_ms += held;
            match self.phase {
                Phase::Round => self.deadline += held,
                // the list is sent again once
                Phase::Rotate { .. } => {
                    self.single_sent = None;
                    self.rotate(now);
                }
                Phase::Warmup { .. } => {}
            }
        }
        self.take()
    }

    /// "Shuffle the game order" changed while it runs: the next round follows it.
    pub fn set_shuffle(&mut self, on: bool) {
        self.options.shuffle = on;
    }

    pub fn held(&self) -> bool {
        self.held_at.is_some()
    }

    // ---- where it is ----

    /// The warm-up time so far is credited to the games of the batch, or a rebuilt job would warm them up again from the start.
    pub fn place(&mut self, now: u64) -> Place {
        if let (true, Phase::Warmup { batch, .. }) = (self.running, &self.phase) {
            let minutes = now.saturating_sub(self.started_at) / 60_000;
            if minutes > 0 {
                let batch = batch.clone();
                let added = u32::try_from(minutes).unwrap_or(u32::MAX);
                self.games
                    .iter_mut()
                    .filter(|g| batch.contains(&g.app_id))
                    .for_each(|g| g.playtime_min = g.playtime_min.saturating_add(added));
                // so the same time is not credited twice
                self.started_at += minutes * 60_000;
            }
        }
        Place { index: self.index, passed_ms: now.saturating_sub(self.started_at), session_start: self.session_start }
    }

    pub fn tick(&self, now: u64) -> Option<Tick> {
        if !self.running {
            return None;
        }
        let (phase, open, duration_ms) = match &self.phase {
            Phase::Round => (None, None, self.duration_ms),
            Phase::Warmup { batch, hot, need_ms, .. } => {
                (Some("warmup".into()), Some(batch.iter().chain(hot).copied().collect()), *need_ms)
            }
            Phase::Rotate { pool, wait_ms } => (self.current.map(|c| format!("rotate:{c}")), Some(pool.clone()), *wait_ms),
        };
        Some(Tick {
            mode: self.mode,
            phase,
            open,
            current: self.current,
            elapsed_ms: self.held_at.unwrap_or(now).saturating_sub(self.started_at),
            duration_ms,
            held: self.held_at.is_some(),
            session_start: self.session_start,
            game_count: self.games.len(),
        })
    }

    /// The current list of the badge watcher. `finished`: Steam says no card is left. A game missing from the list goes only when `complete` reads
    /// (every page, as the owner sees it) missed it `MISSING_READS` times in a row: a page can come back short now and then.
    /// Returns the games that left.
    pub fn update_games(&mut self, current: &[Game], finished: &HashSet<u32>, complete: bool, now: u64) -> Vec<Game> {
        if !self.running {
            return Vec::new();
        }
        let by_id: HashMap<u32, &Game> = current.iter().map(|g| (g.app_id, g)).collect();
        let (old_current, old_index) = (self.current, self.index);
        let (mut kept, mut removed, mut before_index) = (Vec::new(), Vec::new(), 0);
        for (position, mut game) in std::mem::take(&mut self.games).into_iter().enumerate() {
            let fresh = by_id.get(&game.app_id);
            let mut gone = false;
            if fresh.is_some() || finished.contains(&game.app_id) {
                self.missing.remove(&game.app_id);
            } else if complete {
                let reads = self.missing.entry(game.app_id).or_default();
                *reads += 1;
                gone = *reads >= MISSING_READS;
                if gone {
                    let reads = *reads;
                    self.note("farm.gone", format!("app={} reads={reads}", game.app_id));
                }
            }
            if gone || finished.contains(&game.app_id) || fresh.is_some_and(|f| f.remaining == 0) {
                before_index += usize::from(position < old_index);
                removed.push(game);
                continue;
            }
            if let Some(f) = fresh {
                game.remaining = f.remaining;
                if !f.name.is_empty() {
                    game.name.clone_from(&f.name);
                }
            }
            kept.push(game);
        }
        self.games = kept;
        if removed.is_empty() {
            return removed;
        }
        if self.games.is_empty() {
            self.stop(Cause::Finished);
            return removed;
        }
        if self.mode == Mode::Fast {
            self.refresh_pool(now);
            return removed;
        }
        // the queue shifts back by the games that left before the one that plays, otherwise one would be skipped
        self.index = old_index - before_index;
        if old_current.is_some_and(|c| removed.iter().any(|g| g.app_id == c)) {
            if !self.options.auto_next {
                self.stop(Cause::GameFinished);
                return removed;
            }
            if self.index >= self.games.len() {
                self.index = if self.options.looping { 0 } else { self.games.len() };
            }
            self.run_round(now, 0);
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn game(app_id: u32, remaining: u32, playtime_min: u32) -> Game {
        Game { app_id, name: format!("game {app_id}"), remaining, playtime_min }
    }

    fn start(mode: Mode, games: Vec<Game>, duration_ms: u64, mut options: Options) -> Farm {
        Farm::seeded(mode, games, duration_ms, &mut options, None, 0, 7)
    }

    fn plays(out: &[Out]) -> Vec<Vec<u32>> {
        out.iter().filter_map(|o| if let Out::Play(p) = o { Some(p.clone()) } else { None }).collect()
    }

    fn stopped(out: &[Out]) -> Option<Cause> {
        out.iter().find_map(|o| if let Out::Stopped { cause, .. } = o { Some(*cause) } else { None })
    }

    #[test]
    fn one_after_the_other_and_round_again() {
        let mut f = start(Mode::Sequential, vec![game(1, 3, 0), game(2, 3, 0)], 10 * MIN, Options::default());
        assert_eq!(plays(&f.take()), [[1]]);
        assert!(f.step(10 * MIN - 1).is_empty());
        assert_eq!(plays(&f.step(10 * MIN)), [[2]]);
        assert_eq!(plays(&f.step(20 * MIN)), [[1]], "the queue starts again");
    }

    #[test]
    fn the_order_of_the_modes() {
        let games = vec![game(1, 2, 0), game(2, 5, 0), game(3, 1, 0)];
        let first = |mode| plays(&start(mode, games.clone(), MIN, Options::default()).take())[0][0];
        assert_eq!([Mode::Most, Mode::Least, Mode::Priority].map(first), [2, 3, 1]);
    }

    #[test]
    fn without_moving_on_or_looping_it_stops() {
        let options = Options { auto_next: false, ..Options::default() };
        let mut f = start(Mode::Sequential, vec![game(1, 3, 0), game(2, 3, 0)], MIN, options);
        assert_eq!(stopped(&f.step(MIN)), Some(Cause::Duration));
        let options = Options { looping: false, ..Options::default() };
        let mut f = start(Mode::Sequential, vec![game(1, 3, 0)], MIN, options);
        assert_eq!(stopped(&f.step(MIN)), Some(Cause::Finished));
        assert_eq!(stopped(&start(Mode::Fast, vec![], MIN, Options::default()).take()), Some(Cause::Finished));
    }

    #[test]
    fn one_game_is_sent_once() {
        let mut f = start(Mode::Sequential, vec![game(9, 5, 0)], MIN, Options::default());
        assert_eq!(plays(&f.take()).len(), 1);
        assert!(plays(&f.step(MIN)).is_empty() && plays(&f.step(2 * MIN)).is_empty());
        let mut f = start(Mode::Fast, vec![game(7, 4, 200)], MIN, Options::default());
        assert_eq!(plays(&f.take()), [[7]]);
        assert!(plays(&f.step(10 * MIN)).is_empty(), "no refresh of a single game");
        // the pool changed: sent again
        f.games.push(game(8, 1, 200));
        f.refresh_pool(10 * MIN);
        assert_eq!(plays(&f.take()), [[7, 8]]);
        let before = plays(&f.step(11 * MIN)).len() + plays(&f.step(12 * MIN)).len();
        assert_eq!(before, 2, "two games: every rotation refreshes");
    }

    #[test]
    fn fast_mode_warms_up_then_rotates() {
        let games = vec![game(1, 2, 60), game(2, 2, 100), game(3, 2, 500)];
        let options = Options { max_games: 2, ..Options::default() };
        let mut f = start(Mode::Fast, games, 0, options);
        assert_eq!(plays(&f.take()), [[1, 2]], "the cold ones first, no room left for the hot one");
        assert_eq!(f.tick(MIN).unwrap().duration_ms, 60 * MIN);
        assert!(plays(&f.step(59 * MIN)).is_empty());
        let out = f.step(60 * MIN);
        assert_eq!(plays(&out), [[1, 2]], "the rotation keeps the first two");
        assert!(f.games.iter().all(|g| g.playtime_min >= 120));
        assert!(f.tick(60 * MIN).unwrap().phase.unwrap().starts_with("rotate:"));
        let next = plays(&f.step(60 * MIN + 15_000));
        assert_eq!(next, [[1, 2]]);
    }

    #[test]
    fn hot_games_play_during_the_warm_up() {
        let mut f = start(Mode::Fast, vec![game(1, 2, 110), game(2, 2, 300)], 0, Options::default());
        assert_eq!(plays(&f.take()), [[1, 2]]);
        assert_eq!(f.current, Some(2));
        assert_eq!(plays(&f.step(15_000)).len(), 1, "refreshed at the rotation rhythm");
    }

    #[test]
    fn the_clocks_stand_still_while_another_device_plays() {
        let mut f = start(Mode::Sequential, vec![game(1, 3, 0), game(2, 3, 0)], 10 * MIN, Options::default());
        f.take();
        f.hold(5 * MIN);
        assert!(f.step(30 * MIN).is_empty());
        assert_eq!(f.tick(30 * MIN).unwrap().elapsed_ms, 5 * MIN);
        f.release(30 * MIN);
        assert!(f.step(34 * MIN).is_empty());
        assert_eq!(plays(&f.step(35 * MIN)), [[2]]);

        let mut f = start(Mode::Fast, vec![game(1, 2, 100)], 0, Options::default());
        f.take();
        f.hold(10 * MIN);
        f.release(40 * MIN);
        assert!(plays(&f.step(49 * MIN)).is_empty());
        assert_eq!(plays(&f.step(50 * MIN)), [[1]], "20 minutes of warm-up, 30 held");
    }

    #[test]
    fn games_without_cards_leave() {
        let mut f = start(Mode::Sequential, vec![game(1, 3, 0), game(2, 3, 0), game(3, 3, 0)], 10 * MIN, Options::default());
        f.step(10 * MIN);
        assert_eq!(f.current, Some(2));
        let none = HashSet::new();
        let left = f.update_games(&[game(1, 0, 0), game(2, 3, 0), game(3, 1, 0)], &none, true, 11 * MIN);
        assert_eq!(left.len(), 1);
        assert_eq!((f.current, f.index), (Some(2), 0), "the queue shifted back");
        // missing from a complete read twice, not once
        assert!(f.update_games(&[game(2, 3, 0)], &none, true, 12 * MIN).is_empty());
        assert!(f.update_games(&[game(2, 3, 0)], &none, false, 12 * MIN).is_empty(), "an incomplete read does not count");
        let left = f.update_games(&[game(2, 3, 0)], &none, true, 13 * MIN);
        assert_eq!(left[0].app_id, 3);
        f.take();
        // the game that plays is done: the next one at once
        let left = f.update_games(&[], &HashSet::from([2]), true, 14 * MIN);
        assert_eq!(left.len(), 1);
        assert_eq!(stopped(&f.take()), Some(Cause::Finished));
    }

    #[test]
    fn a_rebuilt_farm_keeps_the_warm_up() {
        let mut f = start(Mode::Fast, vec![game(1, 2, 0)], 0, Options::default());
        let place = f.place(30 * MIN + 5000);
        assert_eq!(f.games[0].playtime_min, 30);
        assert_eq!(place.passed_ms, 5000);
        let mut again = Farm::seeded(Mode::Fast, f.games.clone(), 0, &mut Options::default(), Some(place), 31 * MIN, 1);
        again.take();
        assert_eq!(again.tick(31 * MIN).unwrap().duration_ms, 90 * MIN);
    }
}
