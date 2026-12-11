//! The "Save as" and "Open" windows of Windows itself, over the main window, as Electron's dialog.showSaveDialog and showOpenDialog show them.

use std::path::PathBuf;
use tauri::AppHandle;
use tokio::sync::oneshot;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOLDERID_Documents, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT,
    SHCreateItemFromParsingName, SHGetKnownFolderPath, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR};

/// The user's Documents folder.
pub fn documents() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text.map(PathBuf::from)
    }
}

/// The kind of file the window offers: its name in the list and its extension.
#[derive(Clone, Copy)]
pub struct Kind {
    pub name: &'static str,
    pub extension: &'static str,
}

pub const CSV: Kind = Kind { name: "CSV", extension: "csv" };
pub const JSON: Kind = Kind { name: "JSON", extension: "json" };

// One question on a thread of its own: the window needs a COM apartment, and the app's threads are not one. `default`: a file name to save under,
// or None to open a file.
fn ask(owner: isize, title: &str, kind: Kind, folder: Option<PathBuf>, default: Option<String>) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileDialog = match default {
            Some(_) => CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()?,
            None => CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()?,
        };
        dialog.SetTitle(&HSTRING::from(title))?;
        let (name, spec) = (HSTRING::from(kind.name), HSTRING::from(format!("*.{}", kind.extension)));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
        dialog.SetDefaultExtension(&HSTRING::from(kind.extension))?;
        if let Some(file) = &default {
            dialog.SetFileName(&HSTRING::from(file.as_str()))?;
        }
        if let Some(folder) = folder
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder.as_os_str()), None)
        {
            let _ = dialog.SetFolder(&item);
        }
        let owner = (owner != 0).then_some(HWND(owner as _));
        match dialog.Show(owner) {
            Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
            other => other?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        Ok(text.map(PathBuf::from))
    }
}

async fn run(
    app: &AppHandle,
    title: String,
    kind: Kind,
    folder: Option<PathBuf>,
    default: Option<String>,
) -> Result<Option<PathBuf>, String> {
    let owner = crate::window::main_window(app).and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    let (tell, hear) = oneshot::channel();
    std::thread::spawn(move || {
        let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        let answer = ask(owner, &title, kind, folder, default).map_err(|e| e.message());
        if started {
            unsafe { CoUninitialize() };
        }
        let _ = tell.send(answer);
    });
    hear.await.map_err(|e| e.to_string())?
}

/// Where to save a file; `None` when the user closes the window.
pub async fn save(app: &AppHandle, title: String, kind: Kind, default: PathBuf) -> Result<Option<PathBuf>, String> {
    let name = default.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    run(app, title, kind, default.parent().map(PathBuf::from), Some(name)).await
}

/// Which file to open; `None` when the user closes the window.
pub async fn open(app: &AppHandle, title: String, kind: Kind) -> Result<Option<PathBuf>, String> {
    run(app, title, kind, None, None).await
}
