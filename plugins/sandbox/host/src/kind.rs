//! wisp.sandbox's resource kind (ADR-0192 §7, ADR-0028): `sandbox_destinations:` in `wisp.yml`, the user's own
//! destinations as code. Non-secret config as it is; a key only as a `${secret:NAME}` reference (a literal one is
//! refused), read from secrets when it's applied and kept as the reference, so `wisp export` gives it back. Applied
//! through `sandbox.dest.add` / `sandbox.dest.remove`, so a declared destination is the one Settings shows and an agent
//! can't apply one (both are denied to agents). Sensitive: a destination makes sandboxes that bill the user's account,
//! and a changed image changes what runs there, so each is said in the plan.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use wisp_kernel::{BoxFuture, Call, Ctx, Result, Setup, WireError};
use wisp_resources_api::{KindInfo, Op, OpKind, RESOURCE_KIND, Resource, ResourceKind, schema_of};
use wisp_sandbox_api::provider::PROVIDER;

/// Where the references are kept beside the config (names only, never a value).
const REFS: &str = "refs";
/// Config keys the spec has as its own fields.
const OWN: [&str; 3] = ["agents", "maxSandboxes", "maxLifetimeHours"];

/// One of the user's own sandbox destinations.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DestinationSpec {
    /// docker | sbx | aws | gcp | azure | vercel | cloudflare | a plugin's own
    pub provider: String,
    /// the provider's non-secret fields (region, project, image…)
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub config: BTreeMap<String, Value>,
    /// its keys, each as `${secret:NAME}` (`wisp secret set NAME`), never the key itself
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secrets: BTreeMap<String, String>,
    /// what agents may do there: allow | default-only | deny
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_sandboxes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lifetime_hours: Option<u32>,
}

/// `${secret:NAME}`'s name.
pub fn reference(v: &str) -> Option<&str> {
    let n = v.strip_prefix("${secret:")?.strip_suffix('}')?;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))).then_some(n)
}

/// A stored destination (`sandbox.dest.list`'s) as its spec.
pub fn spec_of(d: &Value) -> Value {
    let mut config: Map<String, Value> = d.get("config").and_then(Value::as_object).cloned().unwrap_or_default();
    let refs = config.remove(REFS).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let mut spec = Map::new();
    spec.insert("provider".into(), d.get("provider").cloned().unwrap_or(Value::Null));
    for k in OWN {
        if let Some(v) = config.remove(k) {
            spec.insert(k.into(), v);
        }
    }
    if !config.is_empty() {
        spec.insert("config".into(), Value::Object(config));
    }
    let secrets: Map<String, Value> =
        refs.into_iter().filter_map(|(k, v)| Some((k, json!(format!("${{secret:{}}}", v.as_str()?))))).collect();
    if !secrets.is_empty() {
        spec.insert("secrets".into(), Value::Object(secrets));
    }
    Value::Object(spec)
}

/// What `sandbox.dest.add` is given for a spec: the config with the spec's own fields and the references in it, every
/// key `before` had and this one hasn't taken out (`null`).
pub fn config_for(spec: &DestinationSpec, before: Option<&DestinationSpec>) -> Map<String, Value> {
    let mut c: Map<String, Value> = spec.config.clone().into_iter().collect();
    if let Some(b) = before {
        for k in b.config.keys().filter(|k| !spec.config.contains_key(*k)) {
            c.insert(k.clone(), Value::Null);
        }
    }
    let own = [
        ("agents", spec.agents.as_ref().map(|a| json!(a))),
        ("maxSandboxes", spec.max_sandboxes.map(|n| json!(n))),
        ("maxLifetimeHours", spec.max_lifetime_hours.map(|n| json!(n))),
    ];
    for (k, v) in own {
        c.insert(k.into(), v.unwrap_or(Value::Null));
    }
    let refs: Map<String, Value> = spec.secrets.iter().filter_map(|(k, v)| Some((k.clone(), json!(reference(v)?)))).collect();
    c.insert(REFS.into(), Value::Object(refs));
    c
}

/// A spec's problems beyond its schema, knowing the provider's fields (`None`: no such provider here).
pub fn problems(spec: &DestinationSpec, fields: Option<&[(String, bool)]>) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in &spec.secrets {
        if reference(v).is_none() {
            out.push(format!("secrets.{k} is a key written out: put it in secrets (wisp secret set NAME) and write ${{secret:NAME}}"));
        }
    }
    if let Some(a) = &spec.agents
        && !matches!(a.as_str(), "allow" | "default-only" | "deny")
    {
        out.push(format!("agents: {a} isn't allow, default-only or deny"));
    }
    let Some(fields) = fields else {
        out.push(format!("{} isn't a sandbox provider here (wisp sandbox dest providers)", spec.provider));
        return out;
    };
    for k in spec.config.keys() {
        if fields.iter().any(|(f, secret)| f == k && *secret) {
            out.push(format!("config.{k} is a key: it goes under secrets, as ${{secret:NAME}}"));
        }
    }
    for k in spec.secrets.keys() {
        if !fields.iter().any(|(f, secret)| f == k && *secret) {
            out.push(format!("secrets.{k}: {} has no such key", spec.provider));
        }
    }
    out
}

/// What the plan says of an op beyond its fields: a new place that bills the user, or a new image there.
pub fn said(op: &Op) -> Option<String> {
    let provider = op.spec.get("provider").and_then(Value::as_str).unwrap_or("?");
    let image = |v: Option<&Value>| v.and_then(|s| s.get("config")).and_then(|c| c.get("image")).and_then(Value::as_str).map(str::to_owned);
    match op.op {
        OpKind::Create => Some(format!("adds the {provider} sandbox destination {}: its sandboxes run, and bill, there", op.name)),
        OpKind::Update => {
            let (was, now) = (image(op.before.as_ref()), image(Some(&op.spec)));
            (was != now).then(|| {
                format!(
                    "changes the image {}'s sandboxes run: {} → {}",
                    op.name,
                    was.as_deref().unwrap_or("the provider's"),
                    now.as_deref().unwrap_or("the provider's")
                )
            })
        }
        OpKind::Delete => Some(format!("removes the sandbox destination {}", op.name)),
    }
}

struct DestinationKind {
    ctx: Ctx,
}

impl DestinationKind {
    fn fields(&self, provider: &str) -> Option<Vec<(String, bool)>> {
        let p = self.ctx.contributions(&PROVIDER).into_iter().find(|p| p.meta().id == provider)?;
        Some(p.meta().fields.into_iter().map(|f| (f.key, f.secret)).collect())
    }

    async fn secrets_of(&self, spec: &DestinationSpec) -> Result<BTreeMap<String, String>> {
        let store = wisp_kernel::services::secrets(&self.ctx)?;
        let mut out = BTreeMap::new();
        for (k, v) in &spec.secrets {
            let name = reference(v).ok_or_else(|| WireError::invalid(format!("secrets.{k} must be ${{secret:NAME}}")))?;
            let value = store
                .get(name)
                .await?
                .filter(|v| !v.is_empty())
                .ok_or_else(|| WireError::invalid(format!("the secret {name} isn't set here: wisp secret set {name}")))?;
            out.insert(k.clone(), value);
        }
        Ok(out)
    }
}

fn parse(v: &Value) -> Result<DestinationSpec> {
    serde_json::from_value(v.clone()).map_err(|e| WireError::invalid(format!("a sandbox destination: {e}")))
}

impl ResourceKind for DestinationKind {
    fn info(&self) -> KindInfo {
        KindInfo::new("sandbox_destination", "sandbox_destinations", "wisp.sandbox", schema_of::<DestinationSpec>()).order(46).sensitive()
    }

    fn read<'a>(&'a self, call: &'a Call) -> BoxFuture<'a, Result<Vec<Resource>>> {
        Box::pin(async move {
            let v = self.ctx.run_json(call, "sandbox.dest.list", json!({})).await?;
            Ok(v.get("destinations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|d| Some(Resource::new("sandbox_destination", d.get("name")?.as_str()?, spec_of(d))))
                .collect())
        })
    }

    fn check(&self, r: &Resource) -> Vec<String> {
        match parse(&r.spec) {
            Ok(spec) => problems(&spec, self.fields(&spec.provider).as_deref()),
            Err(e) => vec![e.message],
        }
    }

    fn describe(&self, op: &Op) -> Option<String> {
        said(op)
    }

    fn apply<'a>(&'a self, call: &'a Call, op: &'a Op) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if op.op == OpKind::Delete {
                return self.ctx.run_json(call, "sandbox.dest.remove", json!({ "name": op.name })).await.map(|_| ());
            }
            let spec = parse(&op.spec)?;
            let before = op.before.as_ref().map(parse).transpose()?;
            let mut secrets = self.secrets_of(&spec).await?;
            // a key no longer declared: taken out of secrets.json too ("" takes it out)
            for k in before.iter().flat_map(|b| b.secrets.keys()).filter(|k| !spec.secrets.contains_key(*k)) {
                secrets.insert(k.clone(), String::new());
            }
            let args =
                json!({ "name": op.name, "provider": spec.provider, "config": config_for(&spec, before.as_ref()), "secrets": secrets });
            self.ctx.run_json(call, "sandbox.dest.add", args).await.map(|_| ())
        })
    }
}

pub fn register(s: &mut Setup) {
    let k: std::sync::Arc<dyn ResourceKind> = std::sync::Arc::new(DestinationKind { ctx: s.ctx() });
    s.contribute(&RESOURCE_KIND, k);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn spec(v: Value) -> DestinationSpec {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_destination_round_trips_with_its_references_never_its_keys() {
        let s = spec(json!({
            "provider": "aws", "config": { "region": "eu-west-1" },
            "secrets": { "access_key_id": "${secret:AWS_ID}", "secret_access_key": "${secret:AWS_KEY}" },
            "agents": "deny", "maxSandboxes": 3
        }));
        let c = config_for(&s, None);
        assert_eq!(c[REFS], json!({ "access_key_id": "AWS_ID", "secret_access_key": "AWS_KEY" }), "names, never values");
        assert_eq!((c["agents"].clone(), c["maxSandboxes"].clone(), c["maxLifetimeHours"].clone()), (json!("deny"), json!(3), Value::Null));
        // as sandbox.dest.list gives it back
        let stored: Map<String, Value> = c.into_iter().filter(|(_, v)| !v.is_null()).collect();
        let back = spec_of(&json!({ "name": "aws-work", "provider": "aws", "config": stored }));
        assert_eq!(spec(back), s, "export gives back what was applied");
    }

    #[test]
    fn a_key_taken_out_is_taken_out() {
        let was = spec(json!({ "provider": "gcp", "config": { "project": "p", "image": "i" } }));
        let now = spec(json!({ "provider": "gcp", "config": { "project": "p" } }));
        assert_eq!(config_for(&now, Some(&was))["image"], Value::Null);
    }

    #[test]
    fn literal_keys_and_unknown_fields_are_refused() {
        let fields = [("api_token".to_owned(), true), ("image".to_owned(), false)];
        let lit = spec(json!({ "provider": "cloudflare", "secrets": { "api_token": "cf-123" } }));
        assert!(problems(&lit, Some(&fields))[0].contains("written out"));
        let in_config = spec(json!({ "provider": "cloudflare", "config": { "api_token": "${secret:CF}" } }));
        assert!(problems(&in_config, Some(&fields))[0].contains("goes under secrets"));
        let odd = spec(json!({ "provider": "cloudflare", "secrets": { "image": "${secret:X}" }, "agents": "maybe" }));
        assert_eq!(problems(&odd, Some(&fields)).len(), 2);
        assert!(problems(&spec(json!({ "provider": "nope" })), None)[0].contains("isn't a sandbox provider"));
        let good = spec(json!({ "provider": "cloudflare", "secrets": { "api_token": "${secret:CF_TOKEN}" }, "config": { "image": "x" } }));
        assert_eq!(problems(&good, Some(&fields)), Vec::<String>::new());
        assert_eq!(reference("${secret:A_b.c-1}"), Some("A_b.c-1"));
        assert!(reference("${secret:}").is_none() && reference("${secret:a b}").is_none() && reference("tok").is_none());
        assert!(serde_json::from_value::<DestinationSpec>(json!({ "provider": "aws", "token": "x" })).is_err(), "no field but its own");
    }

    #[test]
    fn wisp_apply_requires_confirmation_when_a_destinations_image_changes() {
        let op = |kind, before: Option<Value>, spec: Value| Op {
            op: kind,
            kind: "sandbox_destination".into(),
            name: "aws-work".into(),
            spec,
            id: None,
            changes: Vec::new(),
            before,
        };
        let a = json!({ "provider": "aws", "config": { "image": "ghcr.io/me/a" } });
        let b = json!({ "provider": "aws", "config": { "image": "ghcr.io/me/b" } });
        assert!(said(&op(OpKind::Update, Some(a.clone()), b)).unwrap().contains("ghcr.io/me/a → ghcr.io/me/b"));
        let more = json!({ "provider": "aws", "config": { "image": "ghcr.io/me/a", "region": "x" } });
        assert_eq!(said(&op(OpKind::Update, Some(a.clone()), more)), None, "the same image: nothing to confirm");
        assert!(said(&op(OpKind::Create, None, a)).unwrap().contains("bill"));
    }
}
