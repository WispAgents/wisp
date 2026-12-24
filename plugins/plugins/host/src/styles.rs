//! `plugins.styles` (ADR-0007, ADR-0048): the `contributes.partStyles` of every plugin that is on and trusted (a
//! built-in, or one of yours you trusted), for the shell to write into `@layer plugins`. An untrusted or switched-off
//! plugin gives none. Each map was checked against the allow-list when its manifest loaded
//! (`wisp_kernel::part_styles`); the shell compiles with the same list, so nothing else reaches the page.
//! When the answer may have changed (a plugin switched, trusted, installed or removed), every client gets a
//! `plugins.changed` notice and asks again.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::{Ctx, Manifest, Result};

/// The notice every client gets when what `plugins.styles` (or `plugins.ui`) answers may have changed.
pub const CHANGED: &str = "plugins.changed";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginStyles {
    pub plugin: String,
    pub part_styles: Value,
    /// `contributes.look` (ADR-0230): values only, so any plugin of yours that's on gives its own, trusted or not. A
    /// scene's shader is code, and goes only from one you trusted (ADR-0234)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Value>,
    /// what of it was kept, as one word: its files are the same as long as this is
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
}

/// A built-in (no trust field, or "trusted") or a plugin of yours you trusted (install.rs sets it from the mark).
pub fn trusted(m: &Manifest) -> bool {
    m.trust.as_deref().is_none_or(|t| t == "trusted")
}

/// The styles of the plugins in `on` (by id) that have any: part styles of a trusted one, a look of any, in `manifests` order.
pub fn pick(manifests: &[Manifest], on: &[String]) -> Vec<PluginStyles> {
    manifests
        .iter()
        .filter(|m| on.contains(&m.id))
        .filter_map(|m| {
            let has = |s: &&Value| s.as_object().is_some_and(|o| !o.is_empty());
            let s = m.contributes.get("partStyles").filter(|_| trusted(m)).filter(has);
            let s = s.filter(|s| wisp_kernel::part_styles::check(s).is_empty());
            let look = m.contributes.get("look").filter(has).filter(|l| wisp_kernel::look::check(l).is_empty());
            (s.is_some() || look.is_some()).then(|| PluginStyles {
                plugin: m.id.clone(),
                part_styles: s.cloned().unwrap_or_else(|| serde_json::json!({})),
                look: look.map(|l| if trusted(m) { l.clone() } else { wisp_kernel::scene::without_shaders(l) }),
                mark: None,
            })
        })
        .collect()
}

/// In the order they were turned on: the last one's colours are what you see.
pub async fn list(ctx: &Ctx) -> Result<Vec<PluginStyles>> {
    let on: Vec<String> = ctx.plugins()?.into_iter().filter(|p| p.state != "off").map(|p| p.id).collect();
    let mut got = Vec::new();
    let root = ctx.service::<wisp_kernel::services::Paths>().map(|p| p.join("plugins"));
    for mut p in pick(&ctx.manifests(), &on) {
        let mut since = String::new();
        if let Ok(r) = &root {
            since = crate::kept::on_since(r, &p.plugin).await;
            p.mark = crate::kept::kept_mark(r, &p.plugin).await;
        }
        got.push((since, p));
    }
    got.sort_by(|a, b| (&a.0, &a.1.plugin).cmp(&(&b.0, &b.1.plugin)));
    Ok(got.into_iter().map(|x| x.1).collect())
}

/// Tells every client to ask again (`plugins.changed`); a wisp without clients has no notify service.
pub fn changed(ctx: &Ctx, id: &str) {
    if let Ok(n) = wisp_kernel::services::notify(ctx) {
        n.notice(CHANGED, serde_json::json!({ "id": id }), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest(id: &str, trust: Option<&str>, styles: &Value) -> Manifest {
        let mut m = Manifest::embedded(
            &json!({ "wispPlugin": 1, "id": id, "name": id, "version": "1.0.0", "api": "^1", "contributes": { "partStyles": styles } })
                .to_string(),
        );
        m.trust = trust.map(str::to_owned);
        m
    }

    #[test]
    fn only_trusted_plugins_that_are_on_give_styles() {
        let s = json!({ "composer.send": { "background": "hotpink" } });
        let ms = [
            manifest("user.mine", Some("trusted"), &s),
            manifest("user.theirs", Some("untrusted"), &s),
            manifest("user.off", Some("trusted"), &s),
            manifest("wisp.theme", None, &s),
            manifest("user.empty", Some("trusted"), &json!({})),
        ];
        let on = ["user.mine", "user.theirs", "wisp.theme", "user.empty"].map(str::to_owned);
        let got: Vec<String> = pick(&ms, &on).into_iter().map(|p| p.plugin).collect();
        assert_eq!(got, ["user.mine", "wisp.theme"]);
    }

    #[test]
    fn a_shader_leaves_only_with_a_plugin_you_trusted_and_a_gradient_with_any() {
        let look = json!({ "scenes": { "home": { "shader": "sky.wgsl" }, "send": { "gradient": "linear", "stops": [["#101010", 0], ["#202020", 1]] } } });
        let of = |trust| {
            let mut m = manifest("user.sky", Some(trust), &json!({}));
            m.contributes.insert("look".into(), look.clone());
            pick(&[m], &["user.sky".to_owned()]).remove(0).look.unwrap_or_default()
        };
        assert_eq!(of("trusted"), look);
        let without = of("untrusted");
        assert!(without["scenes"].get("home").is_none() && without["scenes"].get("send").is_some(), "{without}");
    }

    #[test]
    fn styles_the_allow_list_refuses_never_leave() {
        let ms = [manifest("user.bad", Some("trusted"), &json!({ "composer.send": { "background": "red; } body { display: none" } }))];
        assert_eq!(pick(&ms, &["user.bad".to_owned()]), Vec::<PluginStyles>::new());
    }
}
