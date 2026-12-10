//! The data next to the program: settings, saved sign-ins, the place of the window.
//!
//! Every file is written to a .tmp, flushed and renamed, and the previous one stays as .bak. A file that cannot be read, and whose .bak cannot
//! either, is copied to .corrupt and never written over.

use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Storage {
    root: PathBuf,
    unreadable: Mutex<HashSet<PathBuf>>,
    // one at a time: two writes of a file would share its .tmp
    writing: Mutex<()>,
}

pub enum Read {
    Found(Value),
    Missing,
    Corrupt,
}

impl Storage {
    /// Next to the program; in the user's own folder when that place cannot be written to.
    pub fn open() -> std::io::Result<Self> {
        if let Some(root) = std::env::var_os("STEAMEDGE_DATA") {
            return Self::at(root.into());
        }
        let exe = std::env::current_exe()?;
        if let Some(beside) = exe.parent() {
            let test = beside.join(".write-test");
            if fs::write(&test, "x").is_ok() {
                let _ = fs::remove_file(&test);
                return Self::at(beside.to_owned());
            }
        }
        let home = std::env::var_os("APPDATA").ok_or_else(|| std::io::Error::other("no folder to write to"))?;
        Self::at(Path::new(&home).join("SteamEdge Rust"))
    }

    pub fn at(root: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(root.join("settings").join("accounts"))?;
        fs::create_dir_all(root.join("cache"))?;
        Ok(Storage { root, unreadable: Mutex::default(), writing: Mutex::default() })
    }

    pub fn cache(&self, name: &str) -> PathBuf {
        self.root.join("cache").join(name)
    }

    pub fn exists(&self, name: &str) -> bool {
        self.file(name).exists()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join("settings").join(name)
    }

    pub fn read(&self, name: &str) -> Read {
        let file = self.file(name);
        let parse = |p: &Path| fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok());
        if !file.exists() {
            return Read::Missing;
        }
        if let Some(v) = parse(&file).or_else(|| parse(&beside(&file, ".bak"))) {
            return Read::Found(v);
        }
        let _ = fs::copy(&file, beside(&file, ".corrupt"));
        self.unreadable.lock().unwrap().insert(file);
        Read::Corrupt
    }

    /// For a file that may simply be replaced when it is damaged.
    pub fn read_loose(&self, name: &str) -> Read {
        fs::read(self.file(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).map_or(Read::Missing, Read::Found)
    }

    pub fn write(&self, name: &str, value: &Value) -> std::io::Result<()> {
        let file = self.file(name);
        if self.unreadable.lock().unwrap().contains(&file) {
            return Err(std::io::Error::other("the file could not be read and is kept as it is"));
        }
        let _one = self.writing.lock().unwrap();
        let tmp = beside(&file, ".tmp");
        let mut out = fs::File::create(&tmp)?;
        out.write_all(&serde_json::to_vec_pretty(value)?)?;
        out.sync_all()?;
        drop(out);
        if file.exists() {
            let _ = fs::copy(&file, beside(&file, ".bak"));
        }
        fs::rename(tmp, file)
    }

    /// Removes a file and the copies that could bring it back.
    pub fn remove(&self, name: &str) {
        let _one = self.writing.lock().unwrap();
        let file = self.file(name);
        for end in ["", ".bak", ".tmp"] {
            let _ = fs::remove_file(beside(&file, end));
        }
    }

    /// Removes the older copies of a file that holds a login token.
    pub fn forget_backups(&self, name: &str) {
        let _one = self.writing.lock().unwrap();
        for end in [".bak", ".tmp"] {
            let _ = fs::remove_file(beside(&self.file(name), end));
        }
    }
}

fn beside(file: &Path, end: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(end);
    name.into()
}

#[cfg(test)]
pub fn temporary(name: &str) -> Storage {
    let root = std::env::temp_dir().join(format!("steamedge-rust-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    Storage::at(root).unwrap()
}

#[cfg(test)]
impl Drop for Storage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_broken_file_comes_back_from_its_backup_or_is_kept() {
        let s = temporary("storage");
        assert!(matches!(s.read("a.json"), Read::Missing));
        s.write("a.json", &json!({ "n": 1 })).unwrap();
        s.write("a.json", &json!({ "n": 2 })).unwrap();
        fs::write(s.file("a.json"), "{ broken").unwrap();
        assert!(matches!(s.read("a.json"), Read::Found(v) if v["n"] == 1));
        fs::write(beside(&s.file("a.json"), ".bak"), "").unwrap();
        assert!(matches!(s.read("a.json"), Read::Corrupt));
        assert!(s.write("a.json", &json!({})).is_err());
        assert_eq!(fs::read_to_string(s.file("a.json")).unwrap(), "{ broken");
    }

    #[test]
    fn writes_at_the_same_time() {
        let s = temporary("together");
        std::thread::scope(|scope| {
            for n in 0..8 {
                let s = &s;
                scope.spawn(move || (0..10).for_each(|_| s.write("a.json", &json!({ "n": n })).unwrap()));
            }
        });
        assert!(matches!(s.read_loose("a.json"), Read::Found(_)));
    }
}
