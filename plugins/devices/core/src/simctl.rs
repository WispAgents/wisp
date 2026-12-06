//! `xcrun simctl`: the simulators it lists, and the arguments of each control.

use serde_json::Value;
use wisp_devices_api::{Device, Kind, Platform, Power};

/// `iOS 27.2` from a runtime id (`com.apple.CoreSimulator.SimRuntime.iOS-27-2`, `…iOS-27-2-iPhone19-4`); `None` for
/// what isn't iOS (watchOS, tvOS, visionOS: not shown yet).
pub fn os_of(runtime: &str) -> Option<String> {
    let tail = runtime.rsplit("SimRuntime.").next()?;
    let mut parts = tail.split('-');
    let system = parts.next()?;
    if system != "iOS" {
        return None;
    }
    let major = parts.next().filter(|p| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty())?;
    let minor = parts.next().filter(|p| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty());
    Some(match minor {
        Some(m) => format!("iOS {major}.{m}"),
        None => format!("iOS {major}"),
    })
}

/// The simulators in `xcrun simctl list devices available -j`: booted first, then by name; newest system first.
pub fn devices(list: &Value) -> Vec<Device> {
    let mut out = Vec::new();
    let Some(by_runtime) = list.get("devices").and_then(Value::as_object) else { return out };
    for (runtime, sims) in by_runtime {
        let Some(os) = os_of(runtime) else { continue };
        for s in sims.as_array().into_iter().flatten() {
            if s.get("isAvailable").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let (Some(udid), Some(name)) = (s.get("udid").and_then(Value::as_str), s.get("name").and_then(Value::as_str)) else { continue };
            let power = match s.get("state").and_then(Value::as_str) {
                Some("Booted") => Power::Booted,
                Some("Booting") => Power::Booting,
                _ => Power::Shutdown,
            };
            out.push(Device {
                id: format!("ios:{udid}"),
                platform: Platform::Ios,
                kind: Kind::Simulator,
                name: name.to_owned(),
                os: os.clone(),
                power,
            });
        }
    }
    let rank = |p: Power| match p {
        Power::Booted => 0,
        Power::Booting => 1,
        Power::Shutdown => 2,
    };
    out.sort_by(|a, b| rank(a.power).cmp(&rank(b.power)).then_with(|| b.os.cmp(&a.os)).then_with(|| a.name.cmp(&b.name)));
    out
}

/// The udid in an `ios:<udid>` id: hex and dashes only, so it can't be read as an option or a path.
pub fn udid(id: &str) -> Option<&str> {
    let u = id.strip_prefix("ios:")?;
    (!u.is_empty() && u.len() <= 64 && !u.starts_with('-') && u.chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then_some(u)
}

/// A bundle id as `simctl` takes one: letters, digits, dots, dashes and underscores.
pub fn bundle(app: &str) -> Option<&str> {
    (!app.is_empty()
        && app.len() <= 200
        && !app.starts_with('-')
        && app.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    .then_some(app)
}

/// The privacy services `simctl privacy` knows.
pub const SERVICES: &[&str] = &[
    "all",
    "calendar",
    "contacts-limited",
    "contacts",
    "location",
    "location-always",
    "photos-add",
    "photos",
    "media-library",
    "microphone",
    "motion",
    "reminders",
    "siri",
];

/// What a control runs: `simctl`'s arguments, and its stdin (a push's payload). `Err` says why it can't, in words.
pub fn control(udid: &str, action: &str, value: &str, app: &str, service: &str) -> Result<(Vec<String>, Option<Vec<u8>>), String> {
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    match action {
        "appearance" => match value {
            "light" | "dark" => Ok((s(&["ui", udid, "appearance", value]), None)),
            _ => Err("Appearance is light or dark.".into()),
        },
        "location" => {
            if value.trim().is_empty() {
                return Ok((s(&["location", udid, "clear"]), None));
            }
            let (lat, lng) = latlng(value).ok_or("A place is latitude,longitude (46.52,6.63).")?;
            Ok((s(&["location", udid, "set", &format!("{lat},{lng}")]), None))
        }
        "push" => {
            let app = bundle(app).ok_or("Which app gets the push? Its bundle id (com.acme.shop).")?;
            let v: Value = serde_json::from_str(value).map_err(|e| format!("The push isn't JSON: {e}"))?;
            if v.get("aps").and_then(Value::as_object).is_none() {
                return Err("A push needs an \"aps\" object ({\"aps\":{\"alert\":\"Hi\"}}).".into());
            }
            let body = serde_json::to_vec(&v).map_err(|e| e.to_string())?;
            if body.len() > 4096 {
                return Err("A push is at most 4 KB.".into());
            }
            Ok((s(&["push", udid, app, "-"]), Some(body)))
        }
        "permission" => {
            let app = bundle(app).ok_or("Which app? Its bundle id (com.acme.shop).")?;
            if !matches!(value, "grant" | "revoke" | "reset") {
                return Err("A permission is granted, revoked or reset.".into());
            }
            if !SERVICES.contains(&service) {
                return Err(format!("simctl doesn't know the service \"{service}\"."));
            }
            Ok((s(&["privacy", udid, value, service, app]), None))
        }
        "url" => {
            let ok = value.split_once(':').is_some_and(|(scheme, _)| {
                !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            });
            if !ok || value.starts_with('-') {
                return Err("A link has a scheme (https://…, myapp://…).".into());
            }
            Ok((s(&["openurl", udid, value]), None))
        }
        "launch" => {
            let app = bundle(app).ok_or("Which app? Its bundle id (com.acme.shop).")?;
            Ok((s(&["launch", udid, app]), None))
        }
        _ => Err(format!("No control named \"{action}\".")),
    }
}

/// `46.52,6.63` (spaces allowed), in range.
pub fn latlng(v: &str) -> Option<(f64, f64)> {
    let (a, b) = v.split_once(',')?;
    let lat: f64 = a.trim().parse().ok()?;
    let lng: f64 = b.trim().parse().ok()?;
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lng)).then_some((lat, lng))
}

/// The next orientation a Rotate press goes to, clockwise.
pub fn next_orientation(now: &str) -> &'static str {
    match now {
        "portrait" => "landscape_left",
        "landscape_left" => "portrait_upside_down",
        "portrait_upside_down" => "landscape_right",
        _ => "portrait",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ios_runtimes_become_their_version_and_others_are_left_out() {
        assert_eq!(os_of("com.apple.CoreSimulator.SimRuntime.iOS-27-2").as_deref(), Some("iOS 27.2"));
        assert_eq!(os_of("com.apple.CoreSimulator.SimRuntime.iOS-27-2-iPhone19-4").as_deref(), Some("iOS 27.2"));
        assert_eq!(os_of("com.apple.CoreSimulator.SimRuntime.watchOS-12-0"), None);
        assert_eq!(os_of("nonsense"), None);
    }

    #[test]
    fn the_list_puts_booted_first_and_skips_unavailable_ones() {
        let list = json!({ "devices": {
            "com.apple.CoreSimulator.SimRuntime.iOS-27-2": [
                { "udid": "B", "name": "iPhone 17", "state": "Shutdown", "isAvailable": true },
                { "udid": "A", "name": "iPhone 17 Pro", "state": "Booted", "isAvailable": true },
                { "udid": "C", "name": "Broken", "state": "Shutdown", "isAvailable": false }
            ],
            "com.apple.CoreSimulator.SimRuntime.watchOS-12-0": [ { "udid": "W", "name": "Watch", "state": "Booted" } ]
        }});
        let d = devices(&list);
        assert_eq!(d.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["ios:A", "ios:B"]);
        assert_eq!(d[0].power, Power::Booted);
        assert_eq!(d[0].os, "iOS 27.2");
    }

    #[test]
    fn ids_and_bundles_are_checked_before_they_reach_a_command_line() {
        assert_eq!(udid("ios:AAA1D1A0-1FEA-4550"), Some("AAA1D1A0-1FEA-4550"));
        assert_eq!(udid("ios:--help"), None);
        assert_eq!(udid("ios:-AB"), None, "never an option");
        assert_eq!(udid("ios:../x"), None);
        assert_eq!(udid("android:x"), None);
        assert_eq!(bundle("com.acme.shop"), Some("com.acme.shop"));
        assert_eq!(bundle("-rf"), None);
        assert_eq!(bundle("a b"), None);
    }

    #[test]
    fn each_control_becomes_its_simctl_arguments() {
        let (a, _) = control("U", "appearance", "dark", "", "").unwrap_or_default();
        assert_eq!(a, ["ui", "U", "appearance", "dark"]);
        let (a, _) = control("U", "location", " 46.52 , 6.63 ", "", "").unwrap_or_default();
        assert_eq!(a, ["location", "U", "set", "46.52,6.63"]);
        let (a, _) = control("U", "location", "", "", "").unwrap_or_default();
        assert_eq!(a, ["location", "U", "clear"]);
        let (a, input) = control("U", "push", r#"{"aps":{"alert":"Hi"}}"#, "com.acme.shop", "").unwrap_or_default();
        assert_eq!(a, ["push", "U", "com.acme.shop", "-"]);
        assert_eq!(input.as_deref(), Some(br#"{"aps":{"alert":"Hi"}}"#.as_slice()));
        let (a, _) = control("U", "permission", "grant", "com.acme.shop", "location").unwrap_or_default();
        assert_eq!(a, ["privacy", "U", "grant", "location", "com.acme.shop"]);
        let (a, _) = control("U", "url", "myapp://settings", "", "").unwrap_or_default();
        assert_eq!(a, ["openurl", "U", "myapp://settings"]);
    }

    #[test]
    fn a_bad_control_says_why() {
        assert!(control("U", "appearance", "blue", "", "").is_err());
        assert!(control("U", "location", "200,0", "", "").is_err());
        assert!(control("U", "push", r#"{"alert":"Hi"}"#, "com.acme.shop", "").is_err(), "no aps");
        assert!(control("U", "push", r#"{"aps":{}}"#, "", "").is_err(), "no app");
        let big = format!(r#"{{"aps":{{"alert":"{}"}}}}"#, "x".repeat(5000));
        assert!(control("U", "push", &big, "com.acme.shop", "").is_err(), "over 4 KB");
        assert!(control("U", "permission", "grant", "com.acme.shop", "notifications").is_err());
        assert!(control("U", "url", "-x", "", "").is_err());
        assert!(control("U", "explode", "", "", "").is_err());
    }

    #[test]
    fn rotate_goes_round() {
        let mut o = "portrait";
        let mut seen = Vec::new();
        for _ in 0..4 {
            o = next_orientation(o);
            seen.push(o);
        }
        assert_eq!(seen, ["landscape_left", "portrait_upside_down", "landscape_right", "portrait"]);
    }
}
