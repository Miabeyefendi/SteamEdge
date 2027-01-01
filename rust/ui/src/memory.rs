//! The memory readout of Settings > Advanced. The Rust version is one process.

use serde_json::{Value, json};
use windows::Win32::System::ProcessStatus::{EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::{AppHandle, images};

fn used_kb() -> Option<u64> {
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the structure is a local of the size that is passed.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) }.ok()?;
    Some(c.WorkingSetSize as u64 / 1024)
}

pub fn read(_app: &AppHandle, _gpu_on: bool) -> Value {
    used_kb().map_or_else(|| json!({ "ok": false }), |kb| json!({ "ok": true, "totalKb": kb }))
}

/// Deletes the kept pictures and hands the memory that is not in use back to Windows.
pub fn give_back(_app: &AppHandle) -> Value {
    let before = used_kb().unwrap_or(0);
    images::forget_files();
    // SAFETY: a plain call on this process.
    let _ = unsafe { EmptyWorkingSet(GetCurrentProcess()) };
    json!({ "ok": true, "gainKb": before.saturating_sub(used_kb().unwrap_or(before)) })
}
