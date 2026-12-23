//! Where a phone keeps what lets it into a computer: the iPhone's Keychain, under the service the app before this one used
//! (`WispSshPlugin.swift`), so an update finds every sign-in. Elsewhere a file only this app reads.

#[cfg(target_os = "ios")]
mod at {
    use security_framework::access_control::ProtectionMode;
    use security_framework::passwords::{PasswordOptions, delete_generic_password, generic_password, set_generic_password_options};
    use security_framework::passwords_options::AccessControlOptions;

    const SERVICE: &str = "dev.trywisp.mobile";

    pub fn get(key: &str) -> Option<String> {
        String::from_utf8(generic_password(PasswordOptions::new_generic_password(SERVICE, key)).ok()?).ok()
    }

    pub fn set(key: &str, value: &str) -> Result<(), String> {
        // read again after a restart once the phone was unlocked, on this phone only: never in a backup
        let mut o = PasswordOptions::new_generic_password(SERVICE, key);
        o.set_access_control(
            security_framework::access_control::SecAccessControl::create_with_protection(
                Some(ProtectionMode::AccessibleAfterFirstUnlockThisDeviceOnly),
                AccessControlOptions::empty().bits(),
            )
            .map_err(|e| e.to_string())?,
        );
        let _ = delete_generic_password(SERVICE, key);
        set_generic_password_options(value.as_bytes(), o).map_err(|e| e.to_string())
    }

    pub fn remove(key: &str) {
        let _ = delete_generic_password(SERVICE, key);
    }
}

#[cfg(all(not(target_os = "ios"), not(target_arch = "wasm32")))]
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

pub use at::{get, remove, set};
