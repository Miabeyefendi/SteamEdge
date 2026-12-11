//! The "Save as" window of Windows itself, over the main window, as Electron's dialog.showSaveDialog shows it.

use std::path::PathBuf;
use tauri::AppHandle;
use tokio::sync::oneshot;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOLDERID_Documents, FileSaveDialog, IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderPath,
    SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, HSTRING, w};

/// The user's Documents folder.
pub fn documents() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text.map(PathBuf::from)
    }
}

// One question on a thread of its own: the window needs a COM apartment, and the app's threads are not one
fn ask(owner: isize, title: &str, folder: Option<PathBuf>, name: &str) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetTitle(&HSTRING::from(title))?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("CSV"), pszSpec: w!("*.csv") }])?;
        dialog.SetDefaultExtension(w!("csv"))?;
        dialog.SetFileName(&HSTRING::from(name))?;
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

/// Where to save a CSV file; `None` when the user closes the window.
pub async fn save_csv(app: &AppHandle, title: String, default: PathBuf) -> Result<Option<PathBuf>, String> {
    let owner = crate::window::main_window(app).and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    let (tell, hear) = oneshot::channel();
    std::thread::spawn(move || {
        let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        let name = default.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let answer = ask(owner, &title, default.parent().map(PathBuf::from), &name).map_err(|e| e.message());
        if started {
            unsafe { CoUninitialize() };
        }
        let _ = tell.send(answer);
    });
    hear.await.map_err(|e| e.to_string())?
}
