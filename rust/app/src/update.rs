//! The update check and install, the rules of src/backend/update.js. Nothing is downloaded or run on its own: the app looks once, 15 seconds after it
//! starts (a window shows only when there is a new version), and again when the top bar button is pressed. "Update now" fetches the file of the
//! release, checks its SHA-256 and hands over to a small script that outlives the app: an installed copy opens the new Setup, a portable copy copies
//! the new files over its folder without touching settings, cache and logs.

use crate::log::Level;
use crate::{App, emit, now_ms};
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use steam_core::network::Network;
use steam_core::update;
use tauri::{AppHandle, Manager};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALLER: &str = "unins000.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

static LAST: Mutex<Option<Value>> = Mutex::new(None);
static CHECKING: AtomicBool = AtomicBool::new(false);
static INSTALLING: AtomicBool = AtomicBool::new(false);

// ASCII only: Windows PowerShell 5.1 reads a script without a BOM in the ANSI code page
const PORTABLE_SCRIPT: &str = "param([int]$ProcId, [string]$Source, [string]$Dest, [string]$Exe, [string]$Work)\r
$ErrorActionPreference = 'Continue'\r
try { Wait-Process -Id $ProcId -Timeout 90 -ErrorAction SilentlyContinue } catch {}\r
Start-Sleep -Seconds 2\r
for ($i = 0; $i -lt 3; $i++) {\r
  robocopy $Source $Dest /E /XD settings cache logs /R:2 /W:1 /NFL /NDL /NJH /NJS | Out-Null\r
  if ($LASTEXITCODE -lt 8) { break }\r
  Start-Sleep -Seconds 3\r
}\r
Start-Process -FilePath $Exe\r
Start-Sleep -Seconds 3\r
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue\r
";

const INSTALL_SCRIPT: &str = "param([int]$ProcId, [string]$Setup, [string]$Exe, [string]$Work, [string]$Dest, [string]$OldVer, [string]$SetupArgs = \"/SP- /CLOSEAPPLICATIONS\")\r
$ErrorActionPreference = 'Continue'\r
try { Wait-Process -Id $ProcId -Timeout 90 -ErrorAction SilentlyContinue } catch {}\r
for ($i = 0; $i -lt 60; $i++) {\r
  $left = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe })\r
  if ($left.Count -eq 0) { break }\r
  if ($i -ge 20) { $left | Stop-Process -Force -ErrorAction SilentlyContinue }\r
  Start-Sleep -Seconds 1\r
}\r
$Bak = Join-Path (Join-Path $Dest 'cache') 'update-backup'\r
robocopy (Join-Path $Dest 'settings') (Join-Path $Bak 'settings') /E /R:1 /W:1 /NFL /NDL /NJH /NJS | Out-Null\r
$p = Start-Process -FilePath $Setup -ArgumentList $SetupArgs -PassThru\r
$p.WaitForExit()\r
while (Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($Setup)) -ErrorAction SilentlyContinue) { Start-Sleep -Seconds 1 }\r
robocopy (Join-Path $Bak 'settings') (Join-Path $Dest 'settings') /E /XC /XN /XO /R:1 /W:1 /NFL /NDL /NJH /NJS | Out-Null\r
if ($LASTEXITCODE -lt 8) { Remove-Item -LiteralPath $Bak -Recurse -Force -ErrorAction SilentlyContinue }\r
Start-Sleep -Seconds 1\r
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue\r
$now = (Get-Item -LiteralPath $Exe -ErrorAction SilentlyContinue).VersionInfo.ProductVersion\r
if ($now -eq $OldVer -and -not (Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe })) { Start-Process -FilePath $Exe }\r
";

fn network(state: &App) -> Network {
    // the proxy of the account on screen, as the Electron version's requests use it
    Network::new(&state.data_text(&state.active(), "proxyUrl")).or_else(|_| Network::new("")).expect("a network without a proxy")
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    // SAFETY: both buffers live through the call.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.ok().ok()?;
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// One check; two never run at once (the button can be pressed while the start check runs).
pub async fn check(app: &AppHandle, manual: bool) -> Value {
    if CHECKING.swap(true, Ordering::SeqCst) {
        return LAST.lock().unwrap().clone().unwrap_or_else(|| json!({ "ok": false, "failure": "Kontrol zaten sürüyor." }));
    }
    let state = app.state::<App>();
    let mut out = update::check(&network(&state), VERSION).await;
    let published = out.as_object_mut().and_then(|o| o.remove("publishedAt"));
    out["releaseTs"] = published
        .as_ref()
        .and_then(Value::as_str)
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.timestamp_millis())
        .into();
    out["ts"] = now_ms().into();
    out["byHand"] = manual.into();
    if let Some(failure) = out["failure"].as_str() {
        out["failure"] = state.t(failure).into();
    }
    let line = if out["ok"] == true {
        if out["isUpToDate"] == true {
            format!("up to date ({VERSION})")
        } else {
            format!("new version {}", out["lastOne"].as_str().unwrap_or_default())
        }
    } else {
        out["failure"].as_str().unwrap_or_default().to_owned()
    };
    state.log.write(if out["ok"] == true { Level::Info } else { Level::Warn }, &format!("update check: {line}"));
    *LAST.lock().unwrap() = Some(out.clone());
    emit(app, "update:status", out.clone());
    CHECKING.store(false, Ordering::SeqCst);
    out
}

/// The one check at the start, late enough for the window and the Steam session to settle; and the old update folders go.
pub fn start_up(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        check(&app, false).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        sweep_temp();
    });
}

// Folders of an update that was started and not cleaned up (the Setup cancelled, the computer switched off), once they are old enough
fn sweep_temp() {
    let Ok(list) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for entry in list.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = name.strip_prefix("SteamEdge-update-").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let old =
            entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e > Duration::from_secs(600));
        if ours && old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn quote(v: &str) -> String {
    format!("\"\"{v}\"\"")
}

// A PowerShell started straight without a console ends at once, and a plain child can end with its parent: wscript starts the hidden PowerShell
// from a one-line script, which keeps running after the app has quit
fn start_script(work: &Path, script: &Path, params: &[(&str, String)]) -> std::io::Result<()> {
    let args: Vec<String> = params
        .iter()
        .map(|(k, v)| if v.chars().all(|c| c.is_ascii_digit()) { format!("-{k} {v}") } else { format!("-{k} {}", quote(v)) })
        .collect();
    let vbs = work.join("start.vbs");
    let line = format!(
        "CreateObject(\"WScript.Shell\").Run \"powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File {} {}\", 0, False\r\n",
        quote(&script.to_string_lossy()),
        args.join(" ")
    );
    std::fs::write(&vbs, line)?;
    Command::new("wscript.exe").arg(vbs).creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP).spawn().map(|_| ())
}

fn ps_quote(s: &Path) -> String {
    format!("'{}'", s.to_string_lossy().replace('\'', "''"))
}

async fn install(app: &AppHandle) -> Value {
    let state = app.state::<App>();
    let refused = |text: &str| json!({ "ok": false, "error": text });
    if cfg!(debug_assertions) {
        return refused("Kendi kendine güncelleme yalnızca paketli Windows sürümünde çalışır.");
    }
    let status = LAST.lock().unwrap().clone().unwrap_or_default();
    if status["ok"] != true || status["isUpToDate"] != false || !status["assets"].is_object() {
        return refused("Önce yeni sürüm denetlenmeli.");
    }
    let Ok(exe) = std::env::current_exe() else { return refused("Güncelleme başarısız.") };
    let folder = exe.parent().map(PathBuf::from).unwrap_or_default();
    let installed = folder.join(UNINSTALLER).exists();
    let asset = &status["assets"][if installed { "setup" } else { "zip" }];
    if !asset.is_object() {
        return refused("Bu yayında güncelleme dosyası yok, yayın sayfasından indirebilirsin.");
    }
    if !installed {
        let probe = folder.join(".write-test");
        if std::fs::write(&probe, "x").and_then(|_| std::fs::remove_file(&probe)).is_err() {
            return refused("Uygulama klasörüne yazılamıyor, yayın sayfasından indir.");
        }
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return refused("Güncelleme zaten sürüyor.");
    }
    let work = std::env::temp_dir().join(format!("SteamEdge-update-{}", now_ms()));
    match prepare(app, asset, &exe, &folder, installed, &work).await {
        Ok(()) => {
            // the page shows "restarting" for a moment, then the app really ends (the tray would keep it alive)
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                app.exit(0);
            });
            json!({ "ok": true, "installed": installed })
        }
        Err(e) => {
            INSTALLING.store(false, Ordering::SeqCst);
            let _ = std::fs::remove_dir_all(&work);
            state.log.write(Level::Warn, &format!("update install failed: {e}"));
            json!({ "ok": false, "error": state.t(&e) })
        }
    }
}

async fn prepare(app: &AppHandle, asset: &Value, exe: &Path, folder: &Path, installed: bool, work: &Path) -> Result<(), String> {
    let state = app.state::<App>();
    let name = asset["name"].as_str().unwrap_or_default();
    // a name from the release list is only a file name here
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.contains("..") {
        return Err("İndirme adresi geçersiz.".into());
    }
    let Some(digest) = asset["sha256"].as_str() else { return Err("Yayında doğrulama değeri yok, indirme yapılmadı.".into()) };
    std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
    state.log.write(Level::Info, &format!("update: downloading {name}"));
    let progress_app = app.clone();
    let mut last = 0;
    let body = update::download(
        &network(&state),
        asset["url"].as_str().unwrap_or_default(),
        asset["size"].as_u64().unwrap_or(0),
        |done, total| {
            // a few events a second are enough for the bar
            if done - last >= 256 * 1024 || done as u64 == total {
                last = done;
                emit(&progress_app, "update:progress", json!({ "phase": "download", "done": done, "total": total }));
            }
        },
    )
    .await?;
    if sha256(&body).as_deref() != Some(digest) {
        return Err("İndirilen dosya doğrulanamadı, silindi.".into());
    }
    let file = work.join(name);
    std::fs::write(&file, &body).map_err(|e| e.to_string())?;
    drop(body);
    emit(app, "update:progress", json!({ "phase": "install" }));
    let script = work.join("update.ps1");
    let pid = std::process::id().to_string();
    let text = |p: &Path| p.to_string_lossy().into_owned();
    if installed {
        state.log.write(Level::Info, "update: the Setup opens when the app has quit");
        std::fs::write(&script, INSTALL_SCRIPT).map_err(|e| e.to_string())?;
        let params = [
            ("ProcId", pid),
            ("Setup", text(&file)),
            ("Exe", text(exe)),
            ("Work", text(work)),
            ("Dest", text(folder)),
            ("OldVer", VERSION.into()),
        ];
        return start_script(work, &script, &params).map_err(|e| e.to_string());
    }
    let extract = work.join("files");
    let command = format!("Expand-Archive -LiteralPath {} -DestinationPath {} -Force", ps_quote(&file), ps_quote(&extract));
    let done = tauri::async_runtime::spawn_blocking(move || {
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &command])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("Güncelleme paketi beklenen yapıda değil.".into());
    }
    // the zip holds one folder (SteamEdge-Rust-v<version>-win-x64); the files to copy are the ones next to the exe
    let exe_name = exe.file_name().unwrap_or_default();
    let source = if extract.join(exe_name).exists() {
        Some(extract.clone())
    } else {
        std::fs::read_dir(&extract).ok().and_then(|d| d.flatten().find(|e| e.path().is_dir())).map(|e| e.path())
    };
    let Some(source) = source.filter(|s| s.join(exe_name).exists()) else {
        return Err("Güncelleme paketi beklenen yapıda değil.".into());
    };
    std::fs::write(&script, PORTABLE_SCRIPT).map_err(|e| e.to_string())?;
    state.log.write(Level::Info, &format!("update: portable copy over {}", folder.display()));
    let params = [("ProcId", pid), ("Source", text(&source)), ("Dest", text(folder)), ("Exe", text(exe)), ("Work", text(work))];
    start_script(work, &script, &params).map_err(|e| e.to_string())
}

pub async fn answer(app: &AppHandle, channel: &str) -> Option<Value> {
    Some(match channel {
        "update:check" => check(app, true).await,
        "update:lastStatus" => LAST.lock().unwrap().clone().unwrap_or(Value::Null),
        "update:install" => install(app).await,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_is_sha256() {
        assert_eq!(sha256(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }

    #[test]
    fn the_scripts_are_ascii() {
        assert!(PORTABLE_SCRIPT.is_ascii() && INSTALL_SCRIPT.is_ascii());
        assert_eq!(quote("C:\\a b"), "\"\"C:\\a b\"\"");
    }
}
