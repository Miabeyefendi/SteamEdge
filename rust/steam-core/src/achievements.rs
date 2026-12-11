//! The achievements of a game as the pages show them: the state from Steam, the global unlock percentages and the account's own unlock times.

use crate::stats::GameStats;
use crate::web::{Patience, Web};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

pub const NO_SCHEMA: &str = "Bu oyunun başarım şeması yok";
pub const PROTECTED: &str = "Bu başarım oyun tarafından korunuyor, dışarıdan açılamaz.";

/// One achievement as the pages show it. A rarity or a time Steam did not give stays `None`, never a made-up value.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub api_name: String,
    pub name: String,
    pub description: String,
    pub achieved: bool,
    pub icon: Option<String>,
    /// ms since 1970
    pub unlock_time: Option<u64>,
    pub rarity: Option<f64>,
    pub protected: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone)]
pub struct List {
    pub achievements: Vec<Shown>,
    /// false only when the percentages could not be read and nothing was kept from before
    pub rarity_ok: bool,
}

pub fn shown(stats: &GameStats, rarity: &HashMap<String, f64>, times: &HashMap<String, u64>) -> Vec<Shown> {
    let url = |file: &Option<String>| {
        file.as_ref().map(|f| format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/{}/{f}", stats.app_id))
    };
    stats
        .achievements
        .iter()
        .map(|a| {
            let achieved = stats.unlocked(a);
            let icon = if achieved { url(&a.icon) } else { url(&a.icon_gray).or_else(|| url(&a.icon)) };
            Shown {
                api_name: a.api_name.clone(),
                name: a.name.clone(),
                description: a.description.clone(),
                achieved,
                icon,
                unlock_time: times.get(&a.api_name).copied(),
                rarity: rarity.get(&a.api_name).copied().filter(|p| p.is_finite()),
                protected: a.protected,
                hidden: a.hidden,
            }
        })
        .collect()
}

// ---- the global unlock percentages ----
// Realistic Mode orders its queue by them. A failed request used to leave every rarity unknown and the order fell back to the schema's, which looked like rare ones
// first; so an answer is kept for a day in a small file, a request is tried again, and a stale answer is better than none (the percentages move by tenths in a year).

const RARITY_AGE_MS: u64 = 24 * 3_600_000;
const RARITY_MAX: usize = 300;

#[derive(Default)]
struct RarityCache {
    file: Option<PathBuf>,
    loaded: bool,
    entries: HashMap<u32, (u64, HashMap<String, f64>)>,
}

static RARITY: Mutex<Option<RarityCache>> = Mutex::new(None);

/// Where the percentages are kept between runs.
pub fn set_rarity_file(file: PathBuf) {
    *RARITY.lock().unwrap() = Some(RarityCache { file: Some(file), ..Default::default() });
}

fn with_cache<T>(how: impl FnOnce(&mut RarityCache) -> T) -> T {
    let mut guard = RARITY.lock().unwrap();
    let cache = guard.get_or_insert_with(RarityCache::default);
    if !cache.loaded {
        cache.loaded = true;
        let read = cache.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        if let Some(serde_json::Value::Object(all)) = read.and_then(|t| serde_json::from_str(&t).ok()) {
            for (app, entry) in all {
                let (Ok(app), Some(map)) = (app.parse(), entry.get("map").and_then(|m| m.as_object())) else { continue };
                let map = map.iter().filter_map(|(k, v)| v.as_f64().map(|p| (k.clone(), p))).collect();
                cache.entries.insert(app, (entry.get("ts").and_then(serde_json::Value::as_u64).unwrap_or(0), map));
            }
        }
    }
    how(cache)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn kept_rarity(app_id: u32, fresh: bool) -> Option<HashMap<String, f64>> {
    with_cache(|c| c.entries.get(&app_id).filter(|(at, _)| !fresh || now_ms().saturating_sub(*at) <= RARITY_AGE_MS).map(|(_, m)| m.clone()))
}

fn keep_rarity(app_id: u32, map: HashMap<String, f64>) {
    with_cache(|c| {
        c.entries.insert(app_id, (now_ms(), map));
        if c.entries.len() > RARITY_MAX {
            let mut by_age: Vec<(u32, u64)> = c.entries.iter().map(|(k, (at, _))| (*k, *at)).collect();
            by_age.sort_by_key(|(_, at)| *at);
            for (k, _) in by_age.iter().take(c.entries.len() - RARITY_MAX) {
                c.entries.remove(k);
            }
        }
        let Some(file) = c.file.clone() else { return };
        let out: serde_json::Map<String, serde_json::Value> =
            c.entries.iter().map(|(k, (at, map))| (k.to_string(), serde_json::json!({ "ts": at, "map": map }))).collect();
        // a cache that cannot be written is still a cache in memory
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::Value::Object(out).to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    })
}

/// Steam gives `percent` as text ("74.1") in some answers and as a number in others.
pub fn read_percentages(answer: &serde_json::Value) -> Option<HashMap<String, f64>> {
    let list = answer.get("achievementpercentages")?;
    let mut map = HashMap::new();
    for a in list.get("achievements").and_then(|x| x.as_array()).into_iter().flatten() {
        let (Some(name), Some(percent)) = (a.get("name").and_then(|n| n.as_str()), a.get("percent")) else { continue };
        let value = percent.as_f64().or_else(|| percent.as_str().and_then(|t| t.trim().parse().ok()));
        if let Some(v) = value.filter(|v: &f64| v.is_finite()) {
            map.insert(name.to_owned(), v);
        }
    }
    Some(map)
}

/// (percentages, ok). A game Steam answers for with an empty list is a valid, empty answer.
pub async fn rarity(web: Option<&Web>, app_id: u32) -> (HashMap<String, f64>, bool) {
    if let Some(map) = kept_rarity(app_id, true) {
        return (map, true);
    }
    if let Some(web) = web {
        let url = format!(
            "https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v0002/?gameid={app_id}&format=json"
        );
        for round in 0..2 {
            let patience = Patience { tries: 3, limit: Duration::from_secs(15) };
            if let Some(map) = web.public_json(&url, patience, "Nadirlik").await.ok().as_ref().and_then(read_percentages) {
                keep_rarity(app_id, map.clone());
                return (map, true);
            }
            if round == 0 {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
    match kept_rarity(app_id, false) {
        Some(map) => (map, true),
        None => (HashMap::new(), false),
    }
}

/// The account's own unlock times. Best effort: empty on a private profile or any failure.
pub async fn unlock_times(web: &Web, steam_id: u64, app_id: u32) -> HashMap<String, u64> {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v1/?access_token={}&steamid={steam_id}&appid={app_id}&format=json",
        web.access_token()
    );
    let patience = Patience { tries: 2, limit: Duration::from_secs(12) };
    let Ok(answer) = web.json(&url, patience, "Açılma tarihleri").await else { return HashMap::new() };
    answer["playerstats"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["achieved"].as_u64().unwrap_or(0) != 0)
        .filter_map(|a| Some((a["apiname"].as_str()?.to_owned(), a["unlocktime"].as_u64().filter(|t| *t > 0)? * 1000)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_as_text_or_number() {
        let answer = serde_json::json!({ "achievementpercentages": { "achievements": [
            { "name": "A", "percent": "74.1" }, { "name": "B", "percent": 3.5 }, { "name": "C", "percent": "x" }
        ] } });
        let map = read_percentages(&answer).unwrap();
        assert_eq!((map["A"], map["B"], map.len()), (74.1, 3.5, 2));
        assert!(read_percentages(&serde_json::json!({})).is_none());
        // a game Steam has no percentages for: valid and empty
        assert!(read_percentages(&serde_json::json!({ "achievementpercentages": {} })).unwrap().is_empty());
    }
}
