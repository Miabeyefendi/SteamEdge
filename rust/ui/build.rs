//! The icon and the version of the exe. The update script reads the version back after a Setup.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../src/assets/icon.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let numbers = format!("{},0", version.replace('.', ","));
    let icon = root.join("../../src/assets/icon.ico").to_string_lossy().replace('\\', "/");
    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Miabeyefendi"
      VALUE "FileDescription", "SteamEdge"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "SteamEdge"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let (source, object) = (out.join("steamedge.rc"), out.join("steamedge.res.o"));
    std::fs::write(&source, script).expect("the resource script");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let done = Command::new(windres).arg(&source).arg(&object).status();
    assert!(done.is_ok_and(|s| s.success()), "windres (part of MinGW) made no resource object");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
