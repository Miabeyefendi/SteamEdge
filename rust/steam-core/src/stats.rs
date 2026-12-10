//! Achievements of a game, read from and written to Steam's servers directly.

use crate::keyvalues::{self, Value};
use std::collections::BTreeMap;
use steam_vent_proto::steammessages_clientserver_userstats::CMsgClientGetUserStatsResponse;

#[derive(Debug, Clone, PartialEq)]
pub struct Achievement {
    pub stat_id: u32,
    pub bit: u32,
    pub api_name: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub icon_gray: Option<String>,
    /// The description stays secret until it is unlocked.
    pub hidden: bool,
    /// Only the game's own server can write it; Steam refuses everyone else with EResult 8.
    pub protected: bool,
}

#[derive(Debug, Clone)]
pub struct GameStats {
    pub app_id: u32,
    /// Steam checks every write against this and answers with the next one.
    pub crc: u32,
    pub achievements: Vec<Achievement>,
    pub values: BTreeMap<u32, u32>,
}

impl GameStats {
    /// `None` when the game has no statistics.
    pub fn from_response(app_id: u32, response: &CMsgClientGetUserStatsResponse) -> Option<Self> {
        if response.schema().is_empty() {
            return None;
        }
        Some(GameStats {
            app_id,
            crc: response.crc_stats(),
            achievements: read_schema(app_id, response.schema()),
            values: response.stats.iter().map(|s| (s.stat_id(), s.stat_value())).collect(),
        })
    }

    pub fn unlocked(&self, a: &Achievement) -> bool {
        self.values.get(&a.stat_id).is_some_and(|v| v & mask(a.bit) != 0)
    }

    /// The new value of every statistic that `changes` (name, unlock) touches. Unknown and protected achievements are left out.
    pub fn changed_values(&self, changes: &[(&str, bool)]) -> BTreeMap<u32, u32> {
        let mut dirty = BTreeMap::new();
        for (name, unlock) in changes {
            let Some(a) = self.achievements.iter().find(|a| a.api_name == *name && !a.protected) else { continue };
            let value = dirty.entry(a.stat_id).or_insert_with(|| self.values.get(&a.stat_id).copied().unwrap_or(0));
            if *unlock { *value |= mask(a.bit) } else { *value &= !mask(a.bit) }
        }
        dirty
    }
}

fn mask(bit: u32) -> u32 {
    1u32.checked_shl(bit).unwrap_or(0)
}

fn read_schema(app_id: u32, schema: &[u8]) -> Vec<Achievement> {
    let root = keyvalues::parse(schema);
    let game = root.get(&app_id.to_string()).or_else(|| root.entries().iter().map(|(_, v)| v).find(|v| v.get("stats").is_some()));
    let Some(stats) = game.and_then(|g| g.get("stats")) else { return Vec::new() };
    let mut list = Vec::new();
    for (stat_id, stat) in stats.entries() {
        // only the statistics that hold achievements have "bits"
        let (Ok(id), Some(bits)) = (stat_id.parse(), stat.get("bits")) else { continue };
        for (index, bit) in bits.entries() {
            let (Ok(position), false) = (index.parse(), bit.entries().is_empty()) else { continue };
            let display = |key: &str| bit.get("display").and_then(|d| d.get(key));
            let file = |key: &str| display(key).and_then(Value::text).filter(|s| !s.is_empty());
            let api_name = bit.get("name").and_then(Value::text).filter(|s| !s.is_empty());
            let permission = bit.get("permission").and_then(Value::int).unwrap_or(0);
            list.push(Achievement {
                stat_id: id,
                bit: position,
                name: localized(display("name")).or_else(|| api_name.clone()).unwrap_or_else(|| "?".into()),
                description: localized(display("desc")).unwrap_or_default(),
                api_name: api_name.unwrap_or_else(|| format!("{stat_id}_{index}")),
                icon: file("icon"),
                icon_gray: file("icon_gray"),
                hidden: permission & 1 != 0,
                protected: permission & 2 != 0,
            });
        }
    }
    list
}

// The same choice as the Electron version: Turkish, then English, then whatever the game has.
fn localized(value: Option<&Value>) -> Option<String> {
    let value = value?;
    let plain = |v: &Value| v.text().filter(|s| !s.is_empty());
    if value.entries().is_empty() {
        return plain(value);
    }
    ["turkish", "english"].iter().find_map(|l| value.get(l).and_then(plain)).or_else(|| value.entries().first().and_then(|(_, v)| plain(v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(key: &str, value: &str) -> Vec<u8> {
        [b"\x01", key.as_bytes(), b"\0", value.as_bytes(), b"\0"].concat()
    }
    fn int(key: &str, value: i32) -> Vec<u8> {
        [b"\x02", key.as_bytes(), b"\0", &value.to_le_bytes()[..]].concat()
    }
    fn object(key: &str, children: &[Vec<u8>]) -> Vec<u8> {
        [b"\x00", key.as_bytes(), b"\0", &children.concat()[..], b"\x08"].concat()
    }

    fn sample() -> GameStats {
        let schema = object(
            "480",
            &[object(
                "stats",
                &[
                    object(
                        "1",
                        &[object(
                            "bits",
                            &[
                                object(
                                    "0",
                                    &[
                                        text("name", "WIN"),
                                        object(
                                            "display",
                                            &[
                                                object("name", &[text("english", "Winner"), text("turkish", "Kazanan")]),
                                                text("icon", "a.jpg"),
                                            ],
                                        ),
                                    ],
                                ),
                                object("31", &[int("name", 7), int("permission", 1)]),
                                object("3", &[text("name", "SERVER"), int("permission", 2)]),
                            ],
                        )],
                    ),
                    object("2", &[text("name", "just_a_counter")]),
                ],
            )],
        );
        let mut response = CMsgClientGetUserStatsResponse::new();
        response.set_schema(schema);
        response.set_crc_stats(99);
        let mut s = steam_vent_proto::steammessages_clientserver_userstats::cmsg_client_get_user_stats_response::Stats::new();
        s.set_stat_id(1);
        s.set_stat_value(1 << 31);
        response.stats.push(s);
        GameStats::from_response(480, &response).unwrap()
    }

    #[test]
    fn reads_achievements() {
        let g = sample();
        assert_eq!(g.crc, 99);
        assert_eq!(g.achievements.len(), 3);
        let [win, seven, server] = &g.achievements[..] else { unreachable!() };
        assert_eq!((win.name.as_str(), win.icon.as_deref()), ("Kazanan", Some("a.jpg")));
        assert_eq!((seven.api_name.as_str(), seven.hidden, seven.protected), ("7", true, false));
        assert!(server.protected && !server.hidden);
        assert!(!g.unlocked(win) && g.unlocked(seven));
    }

    #[test]
    fn changes_keep_the_other_bits() {
        let g = sample();
        assert_eq!(g.changed_values(&[("WIN", true)]), BTreeMap::from([(1, 1 << 31 | 1)]));
        assert_eq!(g.changed_values(&[("WIN", true), ("7", false)]), BTreeMap::from([(1, 1)]));
        assert!(g.changed_values(&[("SERVER", true), ("NOPE", true)]).is_empty());
    }

    #[test]
    fn a_game_without_statistics() {
        assert!(GameStats::from_response(480, &CMsgClientGetUserStatsResponse::new()).is_none());
    }
}
