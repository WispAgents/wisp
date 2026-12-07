//! The apps on a simulator, from `simctl listapps` (turned into JSON by `plutil`): the user's first, by name.

use serde_json::Value;
use wisp_devices_api::App;

pub fn apps(list: &Value) -> Vec<App> {
    let Some(m) = list.as_object() else { return Vec::new() };
    let mut out: Vec<(bool, App)> = m
        .iter()
        .filter(|(_, v)| v.get("IsHidden").and_then(Value::as_i64) != Some(1) && v.get("IsHidden").and_then(Value::as_bool) != Some(true))
        .map(|(id, v)| {
            let name =
                ["CFBundleDisplayName", "CFBundleName"].iter().find_map(|k| v.get(*k).and_then(Value::as_str)).unwrap_or(id).to_owned();
            let user = v.get("ApplicationType").and_then(Value::as_str) == Some("User");
            (user, App { id: id.clone(), name })
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
    out.into_iter().map(|(_, a)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_users_apps_come_first_and_hidden_ones_never() {
        let l = json!({
            "com.apple.mobilesafari": { "ApplicationType": "System", "CFBundleDisplayName": "Safari" },
            "com.acme.shop": { "ApplicationType": "User", "CFBundleName": "Shop" },
            "com.apple.hidden": { "ApplicationType": "System", "IsHidden": 1 }
        });
        let a = apps(&l);
        assert_eq!(a.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["com.acme.shop", "com.apple.mobilesafari"]);
        assert_eq!(a[0].name, "Shop");
    }
}
