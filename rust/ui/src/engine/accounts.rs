//! The saved accounts. accounts.json holds all of them, session.json the one that opens at the next start.

use crate::storage::{Read, Storage};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

const ACCOUNTS: &str = "accounts.json";
const SESSION: &str = "session.json";
// A token sealed for this Windows user. Not the "enc1:" of the Electron version: that one is sealed with a key of its own folder.
const SEALED: &str = "dpapi1:";
// The Electron version's: Chromium's safeStorage, "v10" + a 12 byte nonce + AES-256-GCM, with the key in cache/chromium/Local State sealed by DPAPI
const ELECTRON_SEALED: &str = "enc1:";

static ELECTRON_KEY: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();

/// Reads the key of an Electron version's folder once, so its sealed tokens open here: copying its settings and cache/chromium folders over is
/// the whole import. A token opened this way is written in this version's own form the next time its file is written.
pub fn read_electron_key(storage: &Storage) {
    let _ = ELECTRON_KEY.set(electron_key(&storage.cache("chromium").join("Local State")));
}

fn electron_key(local_state: &std::path::Path) -> Option<Vec<u8>> {
    let state: serde_json::Value = serde_json::from_slice(&std::fs::read(local_state).ok()?).ok()?;
    let sealed = BASE64_STANDARD.decode(state["os_crypt"]["encrypted_key"].as_str()?).ok()?;
    crypt(sealed.strip_prefix(b"DPAPI")?, false).filter(|k| k.len() == 32)
}

fn open_electron(sealed: &str, key: &[u8]) -> Option<String> {
    let data = BASE64_STANDARD.decode(sealed).ok()?;
    let rest = data.strip_prefix(b"v10")?;
    if rest.len() < 12 + 16 {
        return None;
    }
    let (nonce, rest) = rest.split_at(12);
    let (body, tag) = rest.split_at(rest.len() - 16);
    String::from_utf8(gcm(key, nonce, body, tag)?).ok()
}

// AES-256-GCM through Windows' own BCrypt
fn gcm(key: &[u8], nonce: &[u8], body: &[u8], tag: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_AES_GCM_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_FLAGS,
        BCRYPT_KEY_HANDLE, BCryptDecrypt, BCryptDestroyKey, BCryptGenerateSymmetricKey,
    };
    let mut handle = BCRYPT_KEY_HANDLE::default();
    // SAFETY: every buffer outlives the calls that read or write it, and the key handle is destroyed before the function returns.
    unsafe {
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, None, key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr().cast_mut(),
            cbNonce: nonce.len() as u32,
            pbTag: tag.as_ptr().cast_mut(),
            cbTag: tag.len() as u32,
            ..Default::default()
        };
        let mut out = vec![0u8; body.len()];
        let mut written = 0u32;
        let done =
            BCryptDecrypt(handle, Some(body), Some(std::ptr::from_ref(&info).cast()), None, Some(&mut out), &mut written, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(handle);
        done.ok().ok()?;
        out.truncate(written as usize);
        Some(out)
    }
}

/// No `Debug`: the token must not reach a log.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub account_name: String,
    #[serde(rename = "steamID")]
    pub steam_id: String,
    pub refresh_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_login: bool,
}

impl Account {
    /// The token in plain text; `None` when it was sealed by another Windows user or on another computer.
    pub fn token(&self) -> Option<String> {
        open_text(&self.refresh_token)
    }

    // A token that cannot be opened here stays as it is: the account then asks for a sign-in instead of being lost
    fn stored(&self, seal: bool) -> Self {
        let token = self.token().map(|plain| seal_text(&plain, seal));
        Account { refresh_token: token.unwrap_or_else(|| self.refresh_token.clone()), ..self.clone() }
    }
}

/// A text as it goes into a file: sealed for this Windows user when `seal` asks for it and Windows can.
pub fn seal_text(plain: &str, seal: bool) -> String {
    match (seal && !plain.is_empty()).then(|| crypt(plain.as_bytes(), true)).flatten() {
        Some(sealed) => format!("{SEALED}{}", BASE64_STANDARD.encode(sealed)),
        None => plain.to_owned(),
    }
}

pub fn open_text(stored: &str) -> Option<String> {
    if let Some(sealed) = stored.strip_prefix(ELECTRON_SEALED) {
        return open_electron(sealed, ELECTRON_KEY.get()?.as_deref()?);
    }
    match stored.strip_prefix(SEALED) {
        Some(sealed) => String::from_utf8(crypt(&BASE64_STANDARD.decode(sealed).ok()?, false)?).ok(),
        None => Some(stored.to_owned()),
    }
}

pub fn list(storage: &Storage) -> Vec<Account> {
    match storage.read(ACCOUNTS) {
        Read::Found(v) => serde_json::from_value(v).unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub fn active(storage: &Storage) -> Option<Account> {
    match storage.read(SESSION) {
        Read::Found(v) => serde_json::from_value(v).ok().filter(|a: &Account| a.token().is_some_and(|t| !t.is_empty())),
        _ => None,
    }
}

fn save(storage: &Storage, accounts: &[Account], seal: bool) -> std::io::Result<()> {
    let stored: Vec<_> = accounts.iter().map(|a| a.stored(seal)).collect();
    write(storage, ACCOUNTS, serde_json::to_value(stored)?, seal)
}

pub fn set_active(storage: &Storage, account: &Account, seal: bool) -> std::io::Result<()> {
    write(storage, SESSION, serde_json::to_value(account.stored(seal))?, seal)
}

fn write(storage: &Storage, file: &str, value: serde_json::Value, seal: bool) -> std::io::Result<()> {
    storage.write(file, &value)?;
    // the copy before this one could still hold the token in plain text
    if seal {
        storage.forget_backups(file);
    }
    Ok(())
}

pub fn clear_active(storage: &Storage) {
    storage.remove(SESSION);
}

/// Adds a sign-in, or renews the token of an account that is already there.
pub fn add(storage: &Storage, new: Account, activate: bool, seal: bool) -> std::io::Result<()> {
    let mut all = list(storage);
    match all.iter_mut().find(|a| a.steam_id == new.steam_id) {
        Some(known) => *known = Account { added_at: known.added_at, ..new.clone() },
        None => all.push(new.clone()),
    }
    save(storage, &all, seal)?;
    if activate { set_active(storage, &new, seal) } else { Ok(()) }
}

/// Takes an account off the list; returns the ones that are left, `None` when it was not there.
pub fn remove(storage: &Storage, id: &str, seal: bool) -> std::io::Result<Option<Vec<Account>>> {
    let mut all = list(storage);
    let before = all.len();
    all.retain(|a| a.steam_id != id);
    if all.len() == before {
        return Ok(None);
    }
    save(storage, &all, seal)?;
    Ok(Some(all))
}

pub fn mark_needs_login(storage: &Storage, id: &str, seal: bool) -> std::io::Result<()> {
    let mut all = list(storage);
    all.iter_mut().filter(|a| a.steam_id == id).for_each(|a| a.needs_login = true);
    save(storage, &all, seal)
}

/// Writes both files again the way "Seal login tokens" asks for.
pub fn reseal(storage: &Storage, seal: bool) -> std::io::Result<()> {
    let all = list(storage);
    if !all.is_empty() {
        save(storage, &all, seal)?;
    }
    active(storage).map_or(Ok(()), |a| set_active(storage, &a, seal))
}

pub fn sealing_works() -> bool {
    crypt(b"test", true).is_some()
}

fn crypt(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len().try_into().ok()?, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input is only read and outlives the call; the output is the system's own memory, copied once and then given back.
    unsafe {
        if seal {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
        }
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::temporary;

    // A real sample of the Electron version's safeStorage: STEAMEDGE_ENC1_DIR holds out.txt (an "enc1:" value of "token-ÄÖ-123") and ud/Local State,
    // both made by Electron itself for this Windows user. `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn an_electron_token_opens() {
        let dir = std::path::PathBuf::from(std::env::var("STEAMEDGE_ENC1_DIR").unwrap());
        let key = electron_key(&dir.join("ud").join("Local State")).expect("the key opens");
        let text = std::fs::read_to_string(dir.join("out.txt")).unwrap();
        assert_eq!(open_electron(text.strip_prefix(ELECTRON_SEALED).unwrap(), &key).as_deref(), Some("token-ÄÖ-123"));
        assert_eq!(open_electron(text.strip_prefix(ELECTRON_SEALED).unwrap(), &[7u8; 32]), None, "a wrong key gives nothing");
    }

    #[test]
    fn a_broken_electron_value_gives_nothing() {
        assert_eq!(open_electron("djEw", &[1u8; 32]), None);
        assert_eq!(open_electron("not base64!", &[1u8; 32]), None);
        assert_eq!(electron_key(std::path::Path::new("Z:/nothing/Local State")), None);
    }

    fn account(id: &str, token: &str) -> Account {
        Account {
            account_name: format!("name{id}"),
            steam_id: id.into(),
            refresh_token: token.into(),
            added_at: Some(1),
            needs_login: false,
        }
    }

    #[test]
    fn sealed_and_opened_again() {
        let s = temporary("accounts");
        add(&s, account("1", "first"), true, false).unwrap();
        add(&s, account("2", "second"), false, false).unwrap();
        assert_eq!(active(&s).unwrap().steam_id, "1", "adding an account does not change the one on screen");
        reseal(&s, true).unwrap();
        assert!(list(&s).iter().all(|a| a.refresh_token.starts_with(SEALED)));
        assert_eq!(list(&s)[1].token().unwrap(), "second");
        assert_eq!(active(&s).unwrap().token().unwrap(), "first");
        reseal(&s, false).unwrap();
        assert_eq!(list(&s)[0].refresh_token, "first");
        add(&s, account("1", "renewed"), true, false).unwrap();
        assert_eq!((list(&s).len(), list(&s)[0].refresh_token.as_str()), (2, "renewed"));
        mark_needs_login(&s, "1", false).unwrap();
        assert_eq!(list(&s).iter().map(|a| a.needs_login).collect::<Vec<_>>(), [true, false]);
        add(&s, account("1", "again"), true, false).unwrap();
        assert!(!list(&s)[0].needs_login, "a new sign-in clears the mark");
        assert!(remove(&s, "3", false).unwrap().is_none());
        assert_eq!(remove(&s, "1", false).unwrap().unwrap()[0].steam_id, "2");
    }

    #[test]
    fn a_token_of_another_computer_is_kept() {
        let s = temporary("accounts-foreign");
        save(&s, &[account("1", "dpapi1:AAAA")], true).unwrap();
        assert!(list(&s)[0].token().is_none());
        assert_eq!(list(&s)[0].refresh_token, "dpapi1:AAAA");
    }
}
