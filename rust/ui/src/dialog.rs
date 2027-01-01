//! File dialogs for the shared modules: the request goes to the window as an event, the chosen path comes back here.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;
use tokio::sync::oneshot;

use crate::{AppHandle, emit};

#[derive(Clone, Copy)]
pub struct Kind;

pub const CSV: Kind = Kind;
pub const JSON: Kind = Kind;

static NEXT: AtomicU64 = AtomicU64::new(1);
static PENDING: Mutex<Option<HashMap<u64, oneshot::Sender<Option<PathBuf>>>>> = Mutex::new(None);

pub fn documents() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Documents"))
}

/// The window's answer; None when the dialog was closed.
pub fn answer(id: u64, path: Option<PathBuf>) {
    if let Some(reply) = PENDING.lock().unwrap().as_mut().and_then(|p| p.remove(&id)) {
        let _ = reply.send(path);
    }
}

async fn ask(app: &AppHandle, default: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (reply, answered) = oneshot::channel();
    PENDING.lock().unwrap().get_or_insert_default().insert(id, reply);
    let name = default.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    emit(app, "ui:dialog", json!({ "id": id, "name": name }));
    Ok(answered.await.ok().flatten())
}

pub async fn save(app: &AppHandle, _title: String, _kind: Kind, default: PathBuf) -> Result<Option<PathBuf>, String> {
    ask(app, Some(default)).await
}

pub async fn open(app: &AppHandle, _title: String, _kind: Kind) -> Result<Option<PathBuf>, String> {
    ask(app, None).await
}
