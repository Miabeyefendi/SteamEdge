//! The games of an account: which ones still drop cards (the badge pages), the whole library, and the ones bought so recently that they can
//! still be refunded. The rules are those of SteamEngine.getDropGames, getOwnedGames and getRecentAppIds.

use crate::web::{Patience, Web};
use crate::{Error, Result};

const NOT_OWNER: &str = "Steam rozet sayfasını giriş yapılmamış gibi gönderdi; kalan kart bilgisi okunamadı.";
const EMPTY_LIBRARY: &str = "Oyun listesi boş döndü. Steam profilinde Gizlilik > \"Oyun ayrıntıları\" ayarını Herkese Açık yapmalısın; yoksa Steam kütüphaneni paylaşmaz.";
/// Steam answers a page number past the end with an earlier page; more than this is not read.
const MOST_PAGES: u32 = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct Drop {
    pub app_id: u32,
    pub name: String,
    pub remaining: u32,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Badges {
    pub games: Vec<Drop>,
    /// "No card drops remaining" on the badge row
    pub finished: Vec<u32>,
    /// Every page was read as the owner sees it. Only then may a game missing from the list count as done.
    pub complete: bool,
    pub pages: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Owned {
    pub app_id: u32,
    pub name: String,
    pub playtime_min: u32,
    pub has_stats: bool,
}

/// What one badge page holds.
#[derive(Debug, Default, PartialEq)]
struct Page {
    /// `None`: the page does not say whose view it is
    owner: Option<u64>,
    pages: Option<u32>,
    rows: Vec<Row>,
}

#[derive(Debug, PartialEq)]
struct Row {
    app_id: u32,
    drops: Option<u32>,
    finished: bool,
    name: Option<String>,
}

pub async fn badges(web: &Web, steam_id: u64) -> Result<Badges> {
    let mut out = Badges { complete: true, pages: 1, ..Badges::default() };
    let mut last_signature = String::new();
    let mut page = 1;
    while page <= out.pages.min(MOST_PAGES) {
        let url = format!("{}/badges/?l=english&p={page}", web.profile());
        let html = web.text(&url, Patience::NORMAL, "Rozet sayfası").await?;
        let read = read_page(&html);
        if page == 1 {
            // A page without the session shows no drops at all and would empty the queue: it is not used
            let owner = read.owner.map_or_else(|| owner_without_id(&html), |id| id == steam_id);
            if !owner {
                return Err(Error::Said(NOT_OWNER));
            }
            out.pages = read.pages.unwrap_or(1).max(1);
        }
        if read.rows.is_empty() {
            // a page in the middle that came back empty is a page Steam did not give
            out.complete &= !(page > 1 && page < out.pages);
            break;
        }
        let signature: Vec<String> = read.rows.iter().map(|r| r.app_id.to_string()).collect();
        let signature = signature.join(",");
        for row in read.rows {
            match row.drops {
                None if row.finished => out.finished.push(row.app_id),
                Some(_) if out.games.iter().any(|g| g.app_id == row.app_id) => {}
                Some(remaining) => {
                    let name = row.name.filter(|n| !n.is_empty()).unwrap_or_else(|| format!("App {}", row.app_id));
                    out.games.push(Drop { app_id: row.app_id, name, remaining });
                }
                None => {}
            }
        }
        // the same page again: the page numbers could not be read
        if signature == last_signature {
            break;
        }
        last_signature = signature;
        page += 1;
    }
    out.complete &= out.pages <= MOST_PAGES;
    out.finished.retain(|id| !out.games.iter().any(|g| g.app_id == *id));
    out.finished.dedup();
    Ok(out)
}

// When Steam changes the variable the page is still read: only the owner sees the drop texts
fn owner_without_id(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("card drop remaining") || lower.contains("card drops remaining") || !html.contains("class=\"badge_row")
}

fn digits(text: &str) -> &str {
    &text[..text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len())]
}

fn read_page(html: &str) -> Page {
    let mut page = Page::default();
    if let Some(at) = html.find("g_steamID") {
        let rest = html[at + 9..].trim_start().strip_prefix('=').map(str::trim_start);
        let rest = rest.map(|r| r.strip_prefix('"').unwrap_or(r));
        page.owner = rest.map(|r| if r.starts_with("false") { 0 } else { digits(r).parse().unwrap_or(0) });
    }
    // the largest page number among the links
    let numbers = html.match_indices("p=").filter(|(i, _)| *i > 0 && matches!(html.as_bytes()[i - 1], b'?' | b'&'));
    page.pages = numbers.filter_map(|(i, _)| digits(&html[i + 2..]).parse::<u32>().ok()).filter(|n| (1..1000).contains(n)).max();
    page.rows = html.split("class=\"badge_row").skip(1).filter_map(read_row).collect();
    page
}

fn number_after(row: &str, mark: &str) -> Option<u32> {
    row.find(mark).and_then(|at| digits(&row[at + mark.len()..]).parse().ok())
}

fn read_row(row: &str) -> Option<Row> {
    let app_id = number_after(row, "card_drop_info_gamebadge_").or_else(|| number_after(row, "steam://run/"))?;
    let lower = row.to_ascii_lowercase();
    Some(Row { app_id, drops: drops(&lower), finished: lower.contains("no card drops remaining"), name: drop_info_name(row) })
}

// "<n> card drops remaining", or "1 card drop remaining": the number is read whatever the word is
fn drops(lower: &str) -> Option<u32> {
    lower.match_indices("card drop").find_map(|(at, _)| {
        let after = lower[at + 9..].strip_prefix('s').unwrap_or(&lower[at + 9..]);
        let after_space = after.trim_start();
        if after_space.len() == after.len() || !after_space.starts_with("remaining") {
            return None;
        }
        let before = lower[..at].trim_end();
        if before.len() == lower[..at].len() {
            return None;
        }
        let start = before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        before[start..].parse().ok()
    })
}

fn drop_info_name(row: &str) -> Option<String> {
    const QUOTE: &str = "&quot;";
    let rest = row[row.find("ShowCardDropInfo(")? + 17..].trim_start().strip_prefix(QUOTE)?;
    // the name ends at a quote that the next argument follows; a name can hold quotes of its own
    let end = rest.match_indices(QUOTE).map(|(i, _)| i).find(|i| rest[i + QUOTE.len()..].trim_start().starts_with(','));
    let end = end.or_else(|| rest.find(QUOTE))?;
    Some(decode_game_name(&rest[..end]))
}

/// A game name as the badge page writes it: HTML entities and JavaScript escapes.
pub fn decode_game_name(raw: &str) -> String {
    let mut text = entities(raw);
    for (from, to) in [("&quot;", "\""), ("&apos;", "'"), ("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] {
        text = text.replace(from, to);
    }
    let text = escapes(&text);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// &#174; and &#x2122;
fn entities(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.find("&#") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let (hex, body) = match after.strip_prefix(['x', 'X']) {
            Some(h) => (true, h),
            None => (false, after),
        };
        let len = body.find(|c: char| if hex { !c.is_ascii_hexdigit() } else { !c.is_ascii_digit() }).unwrap_or(body.len());
        let code = u32::from_str_radix(&body[..len], if hex { 16 } else { 10 }).ok().and_then(char::from_u32);
        match (code, body[len..].strip_prefix(';')) {
            (Some(c), Some(next)) if len > 0 => {
                out.push(c);
                rest = next;
            }
            _ => {
                out.push_str("&#");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// é, \n, \" and the like
fn escapes(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('u') => {
                let code: String = chars.clone().skip(1).take(4).collect();
                match u32::from_str_radix(&code, 16).ok().and_then(char::from_u32).filter(|_| code.len() == 4) {
                    Some(decoded) => {
                        out.push(decoded);
                        chars.nth(4);
                    }
                    None => out.push(c),
                }
            }
            Some('n' | 'r') => {
                out.push(' ');
                chars.next();
            }
            Some(quoted @ ('"' | '\'' | '\\' | '/')) => {
                out.push(quoted);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// The whole library, with the playtime of every game.
pub async fn owned(web: &Web, steam_id: u64) -> Result<Vec<Owned>> {
    let url = format!(
        "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?access_token={}&steamid={steam_id}&include_appinfo=true&include_played_free_games=true&format=json",
        web.access_token()
    );
    let answer = web.json(&url, Patience::NORMAL, "Oyun listesi").await?;
    let list = owned_list(&answer["response"]);
    // "Game details: Private" gives an empty answer; without a word it looked like an empty library
    if list.is_empty() && answer["response"]["game_count"].as_u64().unwrap_or(0) == 0 {
        return Err(Error::Said(EMPTY_LIBRARY));
    }
    Ok(list)
}

fn owned_list(response: &serde_json::Value) -> Vec<Owned> {
    let mut list: Vec<Owned> = response["games"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            Some(Owned {
                app_id: u32::try_from(g["appid"].as_u64()?).ok()?,
                name: g["name"].as_str().unwrap_or_default().to_owned(),
                playtime_min: u32::try_from(g["playtime_forever"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX),
                has_stats: g["has_community_visible_stats"] == true,
            })
        })
        .collect();
    list.sort_by_cached_key(|g| g.name.to_lowercase());
    list
}

/// The apps of a package, from its product info: a 4 byte number, then binary key values.
pub fn package_apps(buffer: &[u8]) -> Vec<u32> {
    let root = crate::keyvalues::parse(buffer.get(4..).unwrap_or_default());
    let package = root.entries().first().map(|(_, p)| p);
    let apps = package.and_then(|p| p.get("appids"));
    apps.map(|a| a.entries().iter().filter_map(|(_, id)| u32::try_from(id.int()?).ok()).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = r#"<div class="badge_row is_link"><a class="badge_row_overlay" href="/gamecards/440/"></a>
        <div class="badge_title_stats_drops"><span class="progress_info_bold">3 card drops remaining</span>
        <a href="javascript:ShowCardDropInfo( &quot;Tom &quot;Big&quot; Clancy’s &amp; Co&#174;&quot;, 'card_drop_info_gamebadge_440_1_0' );">info</a></div></div>"#;

    #[test]
    fn a_badge_page() {
        let one = ROW.replace("3 card drops", "1 card drop").replace("440", "570");
        let done = r#"<div class="badge_row"><a href="steam://run/730">Play</a> <span>No card drops remaining</span></div>"#;
        let html = format!(r#"<script>g_steamID = "76561197960287930";</script><a href="?p=2">2</a><a href="?p=3">3</a>{ROW}{one}{done}"#);
        let page = read_page(&html);
        assert_eq!((page.owner, page.pages), (Some(76_561_197_960_287_930), Some(3)));
        assert_eq!(page.rows.len(), 3);
        assert_eq!(
            page.rows[0],
            Row { app_id: 440, drops: Some(3), finished: false, name: Some("Tom \"Big\" Clancy\u{2019}s & Co\u{ae}".into()) }
        );
        assert_eq!(page.rows[1].drops, Some(1), "one card left");
        assert_eq!((page.rows[2].app_id, page.rows[2].drops, page.rows[2].finished), (730, None, true));
    }

    #[test]
    fn whose_page_it_is() {
        assert_eq!(read_page("g_steamID = false;").owner, Some(0));
        assert_eq!(read_page("nothing").owner, None);
        assert!(owner_without_id(ROW) && owner_without_id("<p>no badges</p>"));
        assert!(!owner_without_id(r#"<div class="badge_row">a visitor sees no drops</div>"#));
    }

    #[test]
    fn names() {
        assert_eq!(decode_game_name("A&#x2122; \\\"B\\\"\\nC  &lt;D&gt;"), "A\u{2122} \"B\" C <D>");
        assert_eq!(decode_game_name("&#; &#xZZ; \\q"), "&#; &#xZZ; \\q");
    }

    #[test]
    fn a_library() {
        let answer = serde_json::json!({ "games": [
            { "appid": 2, "name": "beta", "playtime_forever": 30, "has_community_visible_stats": true },
            { "appid": 1, "name": "Alpha" },
            { "name": "no id" },
        ] });
        let list = owned_list(&answer);
        assert_eq!(list.iter().map(|g| g.app_id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!((list[1].playtime_min, list[1].has_stats), (30, true));
    }

    #[test]
    fn the_apps_of_a_package() {
        // 4 bytes, then { "123": { "appids": { "0": 440, "1": 570 } } }
        let mut buffer = vec![0, 0, 0, 0, 0];
        buffer.extend(b"123\0\0appids\0");
        for (key, id) in [(b"0\0", 440u32), (b"1\0", 570)] {
            buffer.push(2);
            buffer.extend(key);
            buffer.extend(id.to_le_bytes());
        }
        buffer.extend([8, 8, 8]);
        assert_eq!(package_apps(&buffer), [440, 570]);
        assert!(package_apps(&[1, 2]).is_empty());
    }
}
