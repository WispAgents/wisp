//! Where a phone keeps what lets it into a computer: the iPhone's Keychain, under the service the app before this one used
//! (`WispSshPlugin.swift`), so an update finds every sign-in. Elsewhere a file only this app reads.

#[cfg(not(target_arch = "wasm32"))]
mod at {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, PoisonError};

    static ONE: Mutex<()> = Mutex::new(());

    fn file() -> Option<std::path::PathBuf> {
        crate::here::kept_in().map(|f| f.with_file_name("sealed.json"))
    }

    fn all() -> BTreeMap<String, String> {
        file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn put(all: &BTreeMap<String, String>) -> Result<(), String> {
        use std::io::Write;
        let f = file().ok_or("this phone gave the app no folder")?;
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let new = f.with_extension("new");
        let mut o = std::fs::OpenOptions::new();
        o.create(true).truncate(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let body = serde_json::to_vec(all).map_err(|e| e.to_string())?;
        o.open(&new).and_then(|mut w| w.write_all(&body)).and_then(|()| std::fs::rename(&new, &f)).map_err(|e| e.to_string())
    }

    pub fn get(key: &str) -> Option<String> {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        all().remove(key)
    }

    pub fn set(key: &str, value: &str) -> Result<(), String> {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut a = all();
        a.insert(key.to_owned(), value.to_owned());
        put(&a)
    }

    pub fn remove(key: &str) {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut a = all();
        if a.remove(key).is_some() {
            let _ = put(&a);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod at {
    pub fn get(_: &str) -> Option<String> {
        None
    }
    pub fn set(_: &str, _: &str) -> Result<(), String> {
        Err("a browser signs in by itself".to_owned())
    }
    pub fn remove(_: &str) {}
}

use serde_json::json;

/// The words of an account, as the app before this named them in the phone's store.
fn slot(key: &str) -> String {
    format!("wisp.cloud.token.{key}")
}

/// An account's word. On a phone it's in the Keychain or the Keystore; elsewhere in a file only you can read.
#[must_use]
pub fn get(key: &str) -> Option<String> {
    if !crate::native::here() {
        return at::get(key);
    }
    let v = crate::native::ask("secureGet", &json!({ "key": slot(key) })).ok()?;
    v.get("value").and_then(serde_json::Value::as_str).filter(|x| !x.is_empty()).map(str::to_owned)
}

pub fn set(key: &str, value: &str) -> Result<(), String> {
    if !crate::native::here() {
        return at::set(key, value);
    }
    crate::native::ask("secureSet", &json!({ "key": slot(key), "value": value })).map(|_| ())
}

pub fn remove(key: &str) {
    if crate::native::here() {
        crate::native::tell("secureRemove", &json!({ "key": slot(key) }));
    } else {
        at::remove(key);
    }
}
