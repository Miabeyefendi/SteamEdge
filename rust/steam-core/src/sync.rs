//! Hour sync: brings the total playtime of the chosen games to the same point. Steam credits time to every game that is open at once,
//! so the games that are behind run together until they reach the target. The rules are those of src/core/syncLedger.js and the sync
//! part of src/backend/hours.js. Nothing here reads the clock: "now" comes from outside, so hours of syncing are tested in a moment.

/// Steam's limit of games open at once; a parallel sync always uses all of it.
pub const MOST_GAMES: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub struct Want {
    pub app_id: u32,
    pub name: String,
    pub playtime_min: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub app_id: u32,
    pub name: String,
    pub start_min: u32,
    pub remaining_ms: u64,
    pub passed_ms: u64,
    pub finished: bool,
}

/// One entry as the page draws it, with the time since the last count added.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub app_id: u32,
    pub name: String,
    pub start_min: u32,
    pub current_min: u32,
    pub remaining_ms: u64,
    pub active: bool,
    pub finished: bool,
}

/// A step of the staged strategy: the games at `from_min` go up to `to_min` together.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub ids: Vec<u32>,
    pub from_min: u32,
    pub to_min: u32,
}

/// What a planned parallel sync does: how long it takes and when each game is done.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Plan {
    pub total_ms: u64,
    pub stages: usize,
    /// (app id, milliseconds from the start), the earliest first
    pub finishes: Vec<(u32, u64)>,
}

/// The time left to the target per game.
#[derive(Debug, Clone, Default)]
pub struct Ledger {
    pub entries: Vec<Entry>,
    pub active: Vec<u32>,
    pub last_count: u64,
    pub limit: usize,
}

impl Ledger {
    /// The games below the target; the others have nothing to do.
    pub fn new(games: &[Want], target_min: u32, now: u64) -> Self {
        let entries = games
            .iter()
            .filter(|g| g.playtime_min < target_min)
            .map(|g| Entry {
                app_id: g.app_id,
                name: if g.name.is_empty() { format!("App {}", g.app_id) } else { g.name.clone() },
                start_min: g.playtime_min,
                remaining_ms: u64::from(target_min - g.playtime_min) * 60_000,
                passed_ms: 0,
                finished: false,
            })
            .collect();
        Ledger { entries, active: Vec::new(), last_count: now, limit: MOST_GAMES }
    }

    /// Adds the time since the last count to the games that are open: Steam counts it the same way. Gives the names of the ones that
    /// reached the target now.
    pub fn count(&mut self, now: u64) -> Vec<String> {
        let passed = now.saturating_sub(self.last_count);
        self.last_count = now;
        let mut done = Vec::new();
        for e in self.entries.iter_mut().filter(|e| !e.finished) {
            if passed > 0 && self.active.contains(&e.app_id) {
                e.remaining_ms = e.remaining_ms.saturating_sub(passed);
                e.passed_ms += passed;
            }
            if e.remaining_ms == 0 {
                e.finished = true;
                done.push(e.name.clone());
            }
        }
        done
    }

    /// Time that went by without earning (no connection, the game open elsewhere) is not counted.
    pub fn skip_to(&mut self, now: u64) {
        self.last_count = now;
    }

    pub fn left(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.finished)
    }

    /// The games with the most time left go first: the one furthest behind starts early and the whole job ends soonest.
    pub fn next_active(&self) -> Vec<u32> {
        let mut left: Vec<&Entry> = self.left().collect();
        left.sort_by_key(|e| std::cmp::Reverse(e.remaining_ms));
        left.iter().take(self.limit.max(1)).map(|e| e.app_id).collect()
    }

    pub fn shown(&self, now: u64) -> Vec<Shown> {
        let pending = now.saturating_sub(self.last_count);
        self.entries
            .iter()
            .map(|e| {
                let active = self.active.contains(&e.app_id);
                let extra = if !e.finished && active { pending.min(e.remaining_ms) } else { 0 };
                Shown {
                    app_id: e.app_id,
                    name: e.name.clone(),
                    start_min: e.start_min,
                    current_min: e.start_min + u32::try_from((e.passed_ms + extra) / 60_000).unwrap_or(u32::MAX),
                    remaining_ms: e.remaining_ms - extra,
                    active,
                    finished: e.finished,
                }
            })
            .collect()
    }

    /// How long the rest takes, with the games capped by the limit.
    pub fn total_left_ms(&self) -> u64 {
        let left: Vec<(u32, u64)> = self.left().filter(|e| e.remaining_ms > 0).map(|e| (e.app_id, e.remaining_ms)).collect();
        simulate(left, self.limit).total_ms
    }
}

fn simulate(mut left: Vec<(u32, u64)>, limit: usize) -> Plan {
    let room = limit.clamp(1, MOST_GAMES);
    let mut plan = Plan::default();
    while !left.is_empty() && plan.stages < 500 {
        left.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
        let open = left.len().min(room);
        let dt = left[..open].iter().map(|(_, ms)| *ms).min().unwrap_or(0);
        plan.total_ms += dt;
        plan.stages += 1;
        for item in &mut left[..open] {
            item.1 -= dt;
            if item.1 == 0 {
                plan.finishes.push((item.0, plan.total_ms));
            }
        }
        left.retain(|(_, ms)| *ms > 0);
    }
    plan
}

/// A parallel sync of these games to the target, before it starts.
pub fn plan(games: &[Want], target_min: u32, limit: usize) -> Plan {
    let left =
        games.iter().filter(|g| g.playtime_min < target_min).map(|g| (g.app_id, u64::from(target_min - g.playtime_min) * 60_000)).collect();
    let mut plan = simulate(left, limit);
    plan.finishes.sort_by_key(|(_, at)| *at);
    plan
}

/// The steps of the staged strategy: e.g. 8h, 11h and 101h with a target of 101h → the 8h game to 11h, then the two to 101h.
pub fn steps(games: &[Want], target_min: u32) -> Vec<Step> {
    let mut levels: Vec<u32> = games.iter().map(|g| g.playtime_min).filter(|m| *m < target_min).collect();
    levels.sort_unstable();
    levels.dedup();
    let mut out = Vec::new();
    for (i, from) in levels.iter().enumerate() {
        let to = levels.get(i + 1).copied().unwrap_or(target_min).min(target_min);
        if to <= *from {
            continue;
        }
        let mut sorted: Vec<&Want> = games.iter().collect();
        sorted.sort_by_key(|g| g.playtime_min);
        let ids: Vec<u32> = sorted.iter().filter(|g| g.playtime_min <= *from).map(|g| g.app_id).collect();
        if !ids.is_empty() {
            out.push(Step { ids, from_min: *from, to_min: to });
        }
    }
    out
}

pub fn steps_ms(steps: &[Step]) -> u64 {
    steps.iter().map(|s| u64::from(s.to_min - s.from_min) * 60_000).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(app_id: u32, hours: u32) -> Want {
        Want { app_id, name: String::new(), playtime_min: hours * 60 }
    }

    #[test]
    fn a_parallel_plan() {
        let games = [want(1, 8), want(2, 11), want(3, 101)];
        let p = plan(&games, 101 * 60, MOST_GAMES);
        assert_eq!(p.total_ms, 93 * 3_600_000, "the game furthest behind sets the time");
        assert_eq!(p.finishes, [(2, 90 * 3_600_000), (1, 93 * 3_600_000)]);
        // one at a time: the time is the sum
        assert_eq!(plan(&games, 101 * 60, 1).total_ms, 183 * 3_600_000);
    }

    #[test]
    fn staged_steps() {
        let games = [want(1, 8), want(2, 11), want(3, 101)];
        let s = steps(&games, 101 * 60);
        assert_eq!(s, [Step { ids: vec![1], from_min: 480, to_min: 660 }, Step { ids: vec![1, 2], from_min: 660, to_min: 6060 }]);
        assert_eq!(steps_ms(&s), 93 * 3_600_000);
        assert!(steps(&games, 60).is_empty());
    }

    #[test]
    fn the_ledger_counts_open_games_only() {
        let mut l = Ledger::new(&[want(1, 0), want(2, 1), want(3, 5)], 120, 0);
        assert_eq!(l.entries.len(), 2, "a game past the target has nothing to do");
        l.active = l.next_active();
        assert_eq!(l.active, [1, 2]);
        assert_eq!(l.count(30 * 60_000), Vec::<String>::new());
        assert_eq!(l.count(60 * 60_000), ["App 2"].map(String::from), "game 2 had an hour left and it went by with it open");
        l.active = vec![1];
        assert_eq!(l.entries[0].remaining_ms, 60 * 60_000);
        l.skip_to(90 * 60_000);
        let shown = l.shown(100 * 60_000);
        assert_eq!((shown[0].current_min, shown[0].remaining_ms), (70, 50 * 60_000));
        assert_eq!(l.total_left_ms(), 60 * 60_000);
        assert_eq!(l.next_active(), [1]);
    }
}
