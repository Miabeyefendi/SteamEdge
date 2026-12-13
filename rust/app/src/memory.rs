//! Settings > Advanced: the app's real memory use, as app:memory of src/backend/system.js, and giving memory back.
//! The Rust version is its own engine plus the WebView2 processes of its windows. Newer WebView2 runtimes start those under
//! Explorer, not under this process, so they are found from the browser process WebView2 itself names, and that process's
//! descendants. Which of them draws and which runs the GPU is not told without an extra package, so they are one row together
//! ("Tab", the interface processes).

use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA};

/// The WebView2 browser process of the app's windows; they all share it.
fn browser_process(app: &AppHandle) -> Option<u32> {
    let window = app.webview_windows().into_values().next()?;
    let (tell, told) = std::sync::mpsc::channel();
    window
        .with_webview(move |webview| {
            let mut id = 0u32;
            // SAFETY: the controller is alive while this runs on the window's thread, and the id is written into a local.
            let read = unsafe { webview.controller().CoreWebView2().and_then(|core| core.BrowserProcessId(&mut id)) };
            let _ = tell.send(read.ok().map(|()| id));
        })
        .ok()?;
    told.recv_timeout(Duration::from_secs(2)).ok().flatten()
}

/// This process, the WebView2 browser process and every process under either.
fn family(app: &AppHandle) -> Vec<u32> {
    let me = std::process::id();
    let mut parent_of: HashMap<u32, u32> = HashMap::new();
    // SAFETY: the snapshot is only read through its own entry structure and closed once.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![me] };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            parent_of.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    let mut found = vec![me];
    found.extend(browser_process(app).filter(|id| *id != me));
    // a few rounds reach the grandchildren; a parent id reused by an unrelated process cannot point back into a loop
    for _ in 0..4 {
        let more: Vec<u32> =
            parent_of.iter().filter(|(id, parent)| found.contains(parent) && !found.contains(id) && **id != 0).map(|(id, _)| *id).collect();
        if more.is_empty() {
            break;
        }
        found.extend(more);
    }
    found
}

fn with_process<R>(id: u32, rights: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS, work: impl FnOnce(HANDLE) -> R) -> Option<R> {
    // SAFETY: the handle is used only inside `work` and closed after it.
    unsafe {
        let handle = OpenProcess(rights, false, id).ok()?;
        let out = work(handle);
        let _ = CloseHandle(handle);
        Some(out)
    }
}

/// (private bytes, working set) in bytes
fn usage(id: u32) -> Option<(u64, u64)> {
    with_process(id, PROCESS_QUERY_LIMITED_INFORMATION, |handle| {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        // SAFETY: the counters structure is as big as the size given.
        unsafe { GetProcessMemoryInfo(handle, std::ptr::from_mut(&mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), counters.cb) }
            .ok()
            .map(|()| (counters.PrivateUsage as u64, counters.WorkingSetSize as u64))
    })
    .flatten()
}

fn working_set(app: &AppHandle) -> u64 {
    family(app).into_iter().filter_map(usage).map(|(_, set)| set).sum()
}

pub fn read(app: &AppHandle, gpu_on: bool) -> Value {
    let me = std::process::id();
    let (mut own, mut pages) = (0u64, 0u64);
    for id in family(app) {
        let Some((private, set)) = usage(id) else { continue };
        let kb = if private > 0 { private } else { set } / 1024;
        if id == me { own += kb } else { pages += kb }
    }
    let mut list = vec![json!({ "typeName": "Browser", "kb": own })];
    if pages > 0 {
        list.push(json!({ "typeName": "Tab", "kb": pages }));
    }
    json!({ "totalKb": own + pages, "processList": list, "gpuOn": gpu_on })
}

/// Gives back the memory the processes hold but do not use now; what they need again comes back from the page file.
/// The Electron version empties the image cache instead: WebView2 offers that only through an extra package.
pub fn give_back(app: &AppHandle) -> Value {
    let earlier = working_set(app);
    for id in family(app) {
        // SAFETY: the handle is valid for the call.
        with_process(id, PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, |handle| unsafe { EmptyWorkingSet(handle) });
    }
    std::thread::sleep(std::time::Duration::from_millis(600));
    let later = working_set(app);
    json!({ "ok": true, "gainKb": earlier.saturating_sub(later) / 1024 })
}
