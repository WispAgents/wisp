//! What the system gives an app and a browser doesn't: a clock that runs in both, and this run's number.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::{Instant, SystemTime, UNIX_EPOCH};
#[cfg(target_arch = "wasm32")]
pub use web_time::{Instant, SystemTime, UNIX_EPOCH};

/// A number this run has and others don't: the process, or one a page picked as it opened.
#[must_use]
pub fn pid() -> u32 {
    #[cfg(not(target_arch = "wasm32"))]
    return std::process::id();
    #[cfg(target_arch = "wasm32")]
    {
        use std::sync::OnceLock;
        static N: OnceLock<u32> = OnceLock::new();
        *N.get_or_init(|| getrandom::u32().unwrap_or(1))
    }
}

/// Keeps some words for the next time: in a file, or in the page's own storage under `name`.
pub fn keep(name: &str, file: Option<std::path::PathBuf>, words: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = file;
        if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok()).flatten() {
            let _ = st.set_item(&format!("wisp.app.{name}"), words);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = name;
        let Some(p) = file else { return };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // whole or not at all: a window that dies while it writes keeps what it had
        let new = p.with_extension("new");
        if std::fs::write(&new, words).is_ok() {
            let _ = std::fs::rename(new, p);
        }
    }
}

/// What was kept, the last time.
#[must_use]
pub fn kept(name: &str, file: Option<std::path::PathBuf>) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = file;
        web_sys::window()?.local_storage().ok()??.get_item(&format!("wisp.app.{name}")).ok()?
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = name;
        std::fs::read_to_string(file?).ok()
    }
}
