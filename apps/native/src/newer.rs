//! A newer build of the app on this phone (ADR-0258). Google Play or `TestFlight` puts it in place; the app only says it's
//! out, and opens the one it came from.

use std::time::Duration;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::state::App;

/// How long an answer stands: a build comes out a day at most.
const OLD: Duration = Duration::from_secs(3600);

/// Where this phone gets its apps.
pub const STORE: &str = if cfg!(target_os = "ios") { "TestFlight" } else { "Google Play" };

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newer {
    pub build: i64,
    pub url: String,
}

/// `{build, url}`, or `{}` when this is the newest.
fn of(v: &Value) -> Option<Newer> {
    let url = s(v, "url");
    Some(Newer { build: v.get("build")?.as_i64()?, url: (!url.is_empty()).then(|| url.to_owned())? })
}

impl App {
    /// Asks the phone, as the app starts and when it's come back to.
    pub fn look_newer(&mut self) {
        if !crate::native::here() || self.pocket.looked.is_some_and(|t| t.elapsed() < OLD) {
            return;
        }
        self.pocket.looked = Some(crate::sys::Instant::now());
        self.phone("newerBuild", &json!({}), |a, r| match r {
            Ok(v) => a.pocket.newer = of(&v),
            // no line, or not from a store: asked again the next time
            Err(_) => a.pocket.looked = None,
        });
    }

    /// The one to say on Home, unless you put it off.
    #[must_use]
    pub fn newer(&self) -> Option<&Newer> {
        self.pocket.newer.as_ref().filter(|n| n.build > self.pocket.put_off)
    }

    pub fn get_newer(&mut self) {
        let Some(n) = self.pocket.newer.clone() else { return };
        self.phone("openExternal", &json!({ "url": n.url }), |a, r| {
            if let Err(e) = r {
                a.say(e);
            }
        });
    }

    /// Not said on Home again until there's one after it.
    pub fn put_off_newer(&mut self) {
        let Some(n) = &self.pocket.newer else { return };
        self.pocket.put_off = n.build;
        self.pocket.keep();
    }
}
