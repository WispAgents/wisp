//! Android over `adb`: the devices it lists, the arguments of each control (run in the device's shell, so every
//! value is quoted for it), and the user's apps.

use wisp_devices_api::{App, Device, Kind, Platform, Power};

/// One line of `adb devices -l`: serial, state (`device`, `offline`, `unauthorized`, …) and model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    pub serial: String,
    pub state: String,
    pub model: String,
}

/// The devices in `adb devices -l`, the header and daemon chatter left out.
pub fn attached(out: &str) -> Vec<Attached> {
    out.lines()
        .filter(|l| !l.starts_with("List of devices") && !l.starts_with('*') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let serial = words.next()?.to_owned();
            let state = words.next()?.to_owned();
            serial_ok(&serial).then_some(())?;
            let model = words.find_map(|w| w.strip_prefix("model:")).unwrap_or_default().replace('_', " ");
            Some(Attached { serial, state, model })
        })
        .collect()
}

/// A serial as wisp passes one to `adb -s`: no option, no path, no shell.
pub fn serial_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '_' | '-'))
}

/// The serial in an `android:<serial>` id.
pub fn serial(id: &str) -> Option<&str> {
    id.strip_prefix("android:").filter(|s| serial_ok(s))
}

/// The AVD in an `avd:<name>` id: an emulator that isn't running.
pub fn avd(id: &str) -> Option<&str> {
    id.strip_prefix("avd:").filter(|s| {
        !s.is_empty()
            && s.len() <= 128
            && !s.starts_with('-')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

/// A device as the list shows it: an emulator (`emulator-5554`) or a phone; `os` is `Android 16` when known.
pub fn device(a: &Attached, os: Option<&str>, avd_name: Option<&str>) -> Device {
    let emulator = a.serial.starts_with("emulator-");
    let name = match (avd_name, a.model.as_str()) {
        (Some(n), _) if emulator => n.replace('_', " "),
        (_, "") => a.serial.clone(),
        (_, m) => m.to_owned(),
    };
    Device {
        id: format!("android:{}", a.serial),
        platform: Platform::Android,
        kind: if emulator { Kind::Emulator } else { Kind::Phone },
        name,
        os: os.map_or_else(|| "Android".to_owned(), |v| format!("Android {}", v.trim())),
        power: if a.state == "device" { Power::Booted } else { Power::Booting },
    }
}

/// An AVD that isn't running, from `emulator -list-avds`.
pub fn avds(out: &str, running: &[String]) -> Vec<Device> {
    out.lines()
        .map(str::trim)
        .filter(|n| avd(&format!("avd:{n}")).is_some() && !running.iter().any(|r| r == n))
        .map(|n| Device {
            id: format!("avd:{n}"),
            platform: Platform::Android,
            kind: Kind::Emulator,
            name: n.replace('_', " "),
            os: "Android".to_owned(),
            power: Power::Shutdown,
        })
        .collect()
}

/// A word for the device's shell (`adb shell` joins its arguments and the device's `sh` splits them again).
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// An app's package name (`com.acme.shop`).
pub fn package(app: &str) -> Option<&str> {
    (!app.is_empty()
        && app.len() <= 200
        && !app.starts_with(['-', '.'])
        && app.contains('.')
        && app.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_')))
    .then_some(app)
}

/// The Android permissions behind each service the Permissions dialog offers (the iOS names, so one dialog serves
/// both).
pub fn permissions(service: &str) -> Option<&'static [&'static str]> {
    Some(match service {
        "camera" => &["android.permission.CAMERA"],
        "microphone" => &["android.permission.RECORD_AUDIO"],
        "location" | "location-always" => &["android.permission.ACCESS_FINE_LOCATION", "android.permission.ACCESS_COARSE_LOCATION"],
        "contacts" | "contacts-limited" => &["android.permission.READ_CONTACTS", "android.permission.WRITE_CONTACTS"],
        "photos" | "photos-add" | "media-library" => &["android.permission.READ_MEDIA_IMAGES", "android.permission.READ_MEDIA_VIDEO"],
        "calendar" => &["android.permission.READ_CALENDAR", "android.permission.WRITE_CALENDAR"],
        "notifications" => &["android.permission.POST_NOTIFICATIONS"],
        "motion" => &["android.permission.ACTIVITY_RECOGNITION"],
        _ => return None,
    })
}

/// The services the Permissions dialog lists for Android.
pub const SERVICES: &[&str] = &["camera", "microphone", "location", "contacts", "photos", "calendar", "notifications", "motion"];

/// What a control runs on the device: each entry is one `adb -s <serial> …` call's arguments after the serial.
/// `location` sets an emulator's GPS (`adb emu geo fix`: an emulator only); `push` shows a notification (Android
/// has no local push: a test notification with the payload's title and body, from the shell).
pub fn control(action: &str, value: &str, app: &str, service: &str, emulator: bool) -> Result<Vec<Vec<String>>, String> {
    let sh = |cmd: String| vec!["shell".to_owned(), cmd];
    match action {
        "appearance" => match value {
            "light" => Ok(vec![sh("cmd uimode night no".to_owned())]),
            "dark" => Ok(vec![sh("cmd uimode night yes".to_owned())]),
            _ => Err("Appearance is light or dark.".into()),
        },
        "location" => {
            if !emulator {
                return Err("A phone's location can't be set from wisp; an emulator's can.".into());
            }
            if value.trim().is_empty() {
                return Err("A place is latitude,longitude (46.52,6.63).".into());
            }
            let (lat, lng) = crate::simctl::latlng(value).ok_or("A place is latitude,longitude (46.52,6.63).")?;
            // geo fix takes longitude first
            Ok(vec![vec!["emu".into(), "geo".into(), "fix".into(), lng.to_string(), lat.to_string()]])
        }
        "push" => {
            let (title, body) = notification(value)?;
            Ok(vec![sh(format!("cmd notification post -S bigtext -t {} wisp {}", quote(&title), quote(&body)))])
        }
        "permission" => {
            let app = package(app).ok_or("Which app? Its package name (com.acme.shop).")?;
            let perms = permissions(service).ok_or_else(|| format!("Android has no permission for \"{service}\" here."))?;
            match value {
                "grant" | "revoke" => Ok(perms.iter().map(|p| sh(format!("pm {value} {app} {p}"))).collect()),
                "reset" => Ok(perms
                    .iter()
                    .map(|p| sh(format!("pm revoke {app} {p}; pm clear-permission-flags {app} {p} user-set user-fixed")))
                    .collect()),
                _ => Err("A permission is granted, revoked or reset.".into()),
            }
        }
        "url" => {
            let ok = value.split_once(':').is_some_and(|(scheme, _)| {
                !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            });
            if !ok || value.starts_with('-') {
                return Err("A link has a scheme (https://…, myapp://…).".into());
            }
            Ok(vec![sh(format!("am start -a android.intent.action.VIEW -d {}", quote(value)))])
        }
        "launch" => {
            let app = package(app).ok_or("Which app? Its package name (com.acme.shop).")?;
            // its launcher activity, started by name (`monkey` exits 251 on Android 16, launched or not)
            Ok(vec![sh(format!(
                "c=$(cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER {app} | tail -n 1); \
                 case \"$c\" in */*) am start -n \"$c\" ;; *) echo \"Error: no app {app} on this device (wisp_device apps lists them)\"; exit 1 ;; esac"
            ))])
        }
        _ => Err(format!("No control named \"{action}\".")),
    }
}

/// A push payload's title and body: `{"aps":{"alert":{"title","body"}}}`, `{"aps":{"alert":"…"}}`, or plain
/// `{"title","body"}`.
pub fn notification(value: &str) -> Result<(String, String), String> {
    let v: serde_json::Value = serde_json::from_str(value).map_err(|e| format!("The push isn't JSON: {e}"))?;
    let alert = v.pointer("/aps/alert").cloned().unwrap_or(v);
    let (title, body) = match &alert {
        serde_json::Value::String(s) => ("wisp".to_owned(), s.clone()),
        serde_json::Value::Object(o) => {
            let get = |k: &str| o.get(k).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
            (get("title"), get("body"))
        }
        _ => (String::new(), String::new()),
    };
    if title.is_empty() && body.is_empty() {
        return Err("A push needs a title or a body ({\"aps\":{\"alert\":{\"title\":\"Hi\",\"body\":\"…\"}}}).".into());
    }
    let cut = |s: String| s.chars().take(500).collect::<String>();
    Ok((cut(if title.is_empty() { "wisp".to_owned() } else { title }), cut(body)))
}

/// The user's apps from `pm list packages -3`, by name.
pub fn apps(out: &str) -> Vec<App> {
    let mut v: Vec<App> = out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .filter_map(package)
        .map(|p| App { id: p.to_owned(), name: p.to_owned() })
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_devices_lists_serials_states_and_models() {
        let out = "* daemon started successfully\nList of devices attached\nemulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:1\nR5CT1 unauthorized usb:1-1 transport_id:2\n-x device\n\n";
        let a = attached(out);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], Attached { serial: "emulator-5554".into(), state: "device".into(), model: "sdk gphone64 arm64".into() });
        assert_eq!(a[1].state, "unauthorized");
        let d = device(&a[0], Some("16\n"), Some("Pixel_9"));
        assert_eq!(
            (d.id.as_str(), d.kind, d.name.as_str(), d.os.as_str(), d.power),
            ("android:emulator-5554", Kind::Emulator, "Pixel 9", "Android 16", Power::Booted)
        );
        let p = device(&a[1], None, None);
        assert_eq!((p.kind, p.name.as_str(), p.power), (Kind::Phone, "R5CT1", Power::Booting));
    }

    #[test]
    fn ids_never_carry_an_option_or_a_shell() {
        assert_eq!(serial("android:emulator-5554"), Some("emulator-5554"));
        assert_eq!(serial("android:192.168.1.4:5555"), Some("192.168.1.4:5555"));
        assert_eq!(serial("android:-s"), None);
        assert_eq!(serial("android:a;rm"), None);
        assert_eq!(avd("avd:Pixel_9_API_36"), Some("Pixel_9_API_36"));
        assert_eq!(avd("avd:../x"), None);
        assert_eq!(avds("Pixel_9\nwisptest\n", &["wisptest".into()]).len(), 1);
    }

    #[test]
    fn controls_quote_what_the_user_typed() {
        let url = control("url", "https://x.dev/a?b='c'", "", "", false).unwrap_or_default();
        assert_eq!(url[0][1], r"am start -a android.intent.action.VIEW -d 'https://x.dev/a?b='\''c'\'''");
        let push = control("push", r#"{"aps":{"alert":{"title":"Hi","body":"It's $HOME"}}}"#, "", "", false).unwrap_or_default();
        assert_eq!(push[0][1], r"cmd notification post -S bigtext -t 'Hi' wisp 'It'\''s $HOME'");
        assert!(control("url", "-x", "", "", false).is_err());
        assert!(control("permission", "grant", "com.x;reboot", "camera", false).is_err());
    }

    #[test]
    fn location_is_an_emulators_and_longitude_comes_first() {
        assert_eq!(control("location", "46.52,6.63", "", "", true).unwrap_or_default(), vec![vec!["emu", "geo", "fix", "6.63", "46.52"]]);
        assert!(control("location", "46.52,6.63", "", "", false).is_err());
    }

    #[test]
    fn a_permission_is_each_android_permission_of_the_service() {
        let g = control("permission", "grant", "com.acme.shop", "location", false).unwrap_or_default();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0][1], "pm grant com.acme.shop android.permission.ACCESS_FINE_LOCATION");
        assert!(control("permission", "grant", "com.acme.shop", "siri", false).is_err());
    }

    #[test]
    fn a_push_reads_aps_alert_or_plain_fields() {
        assert_eq!(notification(r#"{"aps":{"alert":"Hello"}}"#), Ok(("wisp".into(), "Hello".into())));
        assert_eq!(notification(r#"{"title":"T","body":"B"}"#), Ok(("T".into(), "B".into())));
        assert!(notification(r#"{"aps":{}}"#).is_err());
    }

    #[test]
    fn apps_are_package_names() {
        let a = apps("package:com.b.app\npackage:dev.trywisp.mobile\nnoise\n");
        assert_eq!(a.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["com.b.app", "dev.trywisp.mobile"]);
    }
}
