//! The update check and download, the rules of src/services/updater.js. `check` only looks: it reads GitHub's release list and compares it with the
//! running version. `download` runs only after the user pressed the update button and fetches a file of this project's own release (https, a host
//! allow list on every redirect, a size cap); the caller checks its SHA-256 against the digest GitHub lists and never runs a file without one.
//!
//! The Rust version has its own numbers: its releases are tagged `rust-<version>` next to the Electron version's `v<version>`, and only those count.

use crate::network::Network;
use serde_json::{Value, json};
use std::time::Duration;

const STORE: &str = "Miabeyefendi/steamedge";
const TAG_PREFIX: &str = "rust-";
const TIMEOUT: Duration = Duration::from_secs(12);
pub const MAX_BYTES: usize = 400 * 1024 * 1024;
const HOSTS: &[&str] =
    &["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com", "github-releases.githubusercontent.com"];

fn list_url() -> String {
    format!("https://api.github.com/repos/{STORE}/releases?per_page=30")
}

pub fn releases_page() -> String {
    format!("https://github.com/{STORE}/releases")
}

/// "1.0.10" is greater than "1.0.9": the parts are compared as numbers; a missing or broken part counts as 0.
pub fn compare_version(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> Vec<u64> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        s.split(['.', '-', '+']).map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
    };
    let (x, y) = (parts(a), parts(b));
    (0..x.len().max(y.len()))
        .map(|i| x.get(i).unwrap_or(&0).cmp(y.get(i).unwrap_or(&0)))
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

// One sentence the user understands instead of a raw network error
fn error_text(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "GitHub zamanında yanıt vermedi.".into()
    } else if e.is_connect() {
        "İnternet bağlantısı yok gibi görünüyor.".into()
    } else {
        e.to_string()
    }
}

/// The two files a release carries for the updater: the Setup (installed copies) and the zip (portable copies), with the SHA-256 GitHub lists.
pub fn pick_assets(release: &Value) -> Value {
    let list = release["assets"].as_array().cloned().unwrap_or_default();
    let find = |good: &dyn Fn(&str) -> bool| -> Value {
        let Some(a) = list.iter().find(|a| good(a["name"].as_str().unwrap_or_default()) && a["browser_download_url"].is_string()) else {
            return Value::Null;
        };
        let digest = a["digest"].as_str().unwrap_or_default();
        let sha =
            digest.strip_prefix("sha256:").filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).map(str::to_lowercase);
        json!({ "name": a["name"], "url": a["browser_download_url"], "size": a["size"].as_u64().unwrap_or(0), "sha256": sha })
    };
    let lower = |s: &str| s.to_lowercase();
    json!({
        "setup": find(&|n| { let n = lower(n); n.starts_with("steamedge-rust-setup") && n.ends_with(".exe") }),
        "zip": find(&|n| { let n = lower(n); n.starts_with("steamedge-rust-v") && n.ends_with("-win-x64.zip") }),
    })
}

/// Whether an address may be fetched: https and one of GitHub's own hosts.
pub fn allowed_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| HOSTS.contains(&h)))
}

/// The newest published Rust release against `installed`. Always the same shape:
/// { ok, installed, lastOne, isUpToDate, url, releaseName, releaseTs, assets, failure }
pub async fn check(network: &Network, installed: &str) -> Value {
    let mut out = json!({ "ok": false, "installed": installed, "lastOne": null, "isUpToDate": null, "url": releases_page(), "releaseName": null, "releaseTs": null });
    let failure = |mut out: Value, text: String| {
        out["failure"] = text.into();
        out
    };
    let client = match network.release_client(HOSTS) {
        Ok(c) => c,
        Err(e) => return failure(out, e.to_string()),
    };
    let request = client.get(list_url()).header("Accept", "application/vnd.github+json").timeout(TIMEOUT).send().await;
    let answer = match request {
        Ok(a) => a,
        Err(e) => return failure(out, error_text(&e)),
    };
    let status = answer.status().as_u16();
    // unauthenticated requests get 60 an hour: past that it is "not now", not a failure of the app
    if status == 403 || status == 429 {
        return failure(out, "GitHub istek sınırı aşıldı, biraz sonra tekrar dene.".into());
    }
    if !(200..300).contains(&status) {
        return failure(out, "GitHub beklenmeyen bir yanıt döndürdü (HTTP #).".replace('#', &status.to_string()));
    }
    let Ok(listing) = answer.json::<Value>().await else { return failure(out, "GitHub yanıtı okunamadı.".into()) };
    let Some(listing) = listing.as_array() else { return failure(out, "GitHub beklenmeyen bir yanıt döndürdü.".into()) };
    // drafts and prereleases are not offered; only the Rust version's own tags count
    let published: Vec<&Value> = listing
        .iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true && r["tag_name"].as_str().is_some_and(|t| t.starts_with(TAG_PREFIX)))
        .collect();
    let version = |r: &Value| r["tag_name"].as_str().unwrap_or_default().trim_start_matches(TAG_PREFIX).to_owned();
    let Some(newest) = published.iter().copied().reduce(|a, b| if compare_version(&version(b), &version(a)).is_gt() { b } else { a })
    else {
        return failure(out, "Yayımlanmış sürüm bulunamadı.".into());
    };
    let latest = version(newest);
    out["ok"] = true.into();
    out["isUpToDate"] = compare_version(installed, &latest).is_ge().into();
    out["lastOne"] = latest.into();
    out["url"] = newest["html_url"].as_str().map_or_else(releases_page, str::to_owned).into();
    out["releaseName"] = newest["name"].as_str().filter(|n| !n.is_empty()).or(newest["tag_name"].as_str()).into();
    // the caller turns it into releaseTs
    out["publishedAt"] = newest["published_at"].clone();
    out["assets"] = pick_assets(newest);
    out
}

/// Fetches a release file into memory; `progress(done, total)` while it comes. `Err` is a sentence for the user.
pub async fn download(network: &Network, url: &str, size: u64, mut progress: impl FnMut(usize, u64)) -> Result<Vec<u8>, String> {
    const BAD_ADDRESS: &str = "İndirme adresi geçersiz.";
    const TOO_BIG: &str = "İndirilecek dosya beklenenden büyük.";
    if !allowed_url(url) {
        return Err(BAD_ADDRESS.into());
    }
    let client = network.release_client(HOSTS).map_err(|e| e.to_string())?;
    let mut answer = client.get(url).send().await.map_err(|e| error_text(&e))?;
    if !allowed_url(answer.url().as_str()) {
        return Err(BAD_ADDRESS.into());
    }
    let status = answer.status().as_u16();
    if status != 200 {
        return Err("GitHub beklenmeyen bir yanıt döndürdü (HTTP #).".replace('#', &status.to_string()));
    }
    let total = answer.content_length().filter(|n| *n > 0).unwrap_or(size);
    if total > MAX_BYTES as u64 {
        return Err(TOO_BIG.into());
    }
    let mut body = Vec::with_capacity(total as usize);
    loop {
        let piece = tokio::time::timeout(TIMEOUT * 5, answer.chunk()).await.map_err(|_| "GitHub zamanında yanıt vermedi.".to_owned())?;
        match piece.map_err(|e| error_text(&e))? {
            Some(bytes) => {
                body.extend_from_slice(&bytes);
                if body.len() > MAX_BYTES {
                    return Err(TOO_BIG.into());
                }
                progress(body.len(), total);
            }
            None => break,
        }
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::*;

    #[test]
    fn versions_are_numbers() {
        assert_eq!(compare_version("1.0.10", "1.0.9"), Greater);
        assert_eq!(compare_version("v1.0.0", "1.0"), Equal);
        assert_eq!(compare_version("1.0.0", "1.0.1-beta"), Less);
        assert_eq!(compare_version("x", "0.0.0"), Equal);
    }

    #[test]
    fn only_github_files_with_a_digest_are_taken() {
        let hex = "a".repeat(64);
        let release = json!({ "assets": [
            { "name": "SteamEdge-Setup-5.0.0.exe", "browser_download_url": "https://github.com/x", "digest": format!("sha256:{hex}") },
            { "name": "SteamEdge-Rust-Setup-1.0.1.exe", "browser_download_url": "https://github.com/a", "size": 9, "digest": format!("sha256:{hex}") },
            { "name": "SteamEdge-Rust-v1.0.1-win-x64.zip", "browser_download_url": "https://github.com/b", "digest": "md5:1" } ] });
        let a = pick_assets(&release);
        assert_eq!((a["setup"]["url"].as_str(), a["setup"]["sha256"].as_str()), (Some("https://github.com/a"), Some(hex.as_str())));
        assert!(a["zip"]["sha256"].is_null());
        assert!(
            allowed_url("https://objects.githubusercontent.com/f")
                && !allowed_url("http://github.com/f")
                && !allowed_url("https://evil.com/f")
        );
    }
}
