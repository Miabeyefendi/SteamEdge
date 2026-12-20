//! The interface is the one of the Electron version: its files are copied from ../../src, never kept twice.

use std::fs;
use std::path::Path;

fn main() {
    let source = Path::new("../../src");
    let dist = Path::new("dist");
    let _ = fs::remove_dir_all(dist);
    for part in ["main", "login", "assets", "utils/quickNav.js"] {
        println!("cargo:rerun-if-changed=../../src/{part}");
        copy(&source.join(part), &dist.join("src").join(part));
    }
    // the page of the hidden window that runs Steam's fee script (fee.rs)
    fs::write(dist.join("fee.html"), "<!doctype html><title>0</title>").unwrap();
    println!("cargo:rerun-if-changed=../../preload.js");
    tauri_build::build();
}

fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            copy(&entry.path(), &to.join(entry.file_name()));
        }
        return;
    }
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    if matches!(from.file_name().and_then(|n| n.to_str()), Some("main.html" | "login.html")) {
        // the pages reach the app through this address here
        let page = fs::read_to_string(from).unwrap();
        let wanted = page.replace("connect-src 'self';", "connect-src 'self' ipc: http://ipc.localhost;");
        assert_ne!(page, wanted, "{}: the content security policy changed, adapt build.rs", from.display());
        fs::write(to, wanted).unwrap();
    } else {
        fs::copy(from, to).unwrap();
    }
}
