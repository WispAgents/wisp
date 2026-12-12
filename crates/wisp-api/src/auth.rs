//! Who is asking (ADR-0008, v1 agent-token.js, edge case 3): every request speaks for one capability set,
//! decided here once, before any route runs; the route's permission is then checked against it.
//!
//! | what the request carries                         | caller                                       |
//! |--------------------------------------------------|----------------------------------------------|
//! | `x-wisp-token` = wisp's own (master) token        | the user set (`user:full`, `box` on a box)   |
//! | `x-wisp-token` = HMAC(master, `session:<id>`)     | `agent:session` for `<id>` only              |
//! | `x-wisp-token` = HMAC(master, `connectors`)       | `connector`                                  |
//! | `x-wisp-token` = anything else                    | 403 `bad token`, whatever the route          |
//! | via the proxy with `x-wisp-proxy-via: key`        | `apikey` (a grid API key, checked at the grid) |
//! | via the proxy with `x-wisp-proxy-via: hook`       | `public`: a webhook delivery the grid let in unsigned-in (open routes only) |
//! | via the proxy with `x-wisp-proxy-via: owner`, `member`, `viewer`, `deploy`, `plan` | a team hub's `hub:owner`, `hub:member`, `hub:viewer`, `hub:deploy`, `hub:plan` (ADR-0148) |
//! | via the proxy, otherwise                          | the user set                                 |
//! | the local page (Host and Origin checked)          | the user set                                 |
//! | `Authorization: Bearer` = the loopback token, not via the proxy (ADR-0171) | the user set (the phone app over SSH) |
//! | either of those two with `x-wisp-plugin: user.<x>` | `plugin:user.<x>`: an untrusted plugin's UI (ADR-0048), never more than the user |
//!
//! The session an agent token speaks for is named by the URL (`:id`, `:sid`), then `x-wisp-session`,
//! then the JSON body's `session`; a token for another session is a 403. The master token is never
//! handed to an agent.
use std::collections::BTreeMap;

use hmac::{Hmac, Mac};
use http::HeaderMap;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use wisp_kernel::Caller;

use crate::error::ApiError;
use crate::trust::header;

fn derive(master: &str, what: &str) -> String {
    // HMAC accepts a key of any length: new_from_slice can't fail for it
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(master.as_bytes()) else {
        return String::new();
    };
    mac.update(what.as_bytes());
    hex(&mac.finalize().into_bytes())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Constant-time equality (lengths may differ: that alone answers false).
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// The token a session's agent gets: it speaks for that session only.
pub fn session_token(master: &str, session: &str) -> String {
    derive(master, &format!("session:{session}"))
}

/// The token `server.json` carries (0600) for the phone app on an SSH computer (ADR-0171): sent as
/// `Authorization: Bearer`, it speaks for the user, as the local page does.
pub fn loopback_token(master: &str) -> String {
    derive(master, "loopback")
}

/// The token connector proxies get: it opens only the routes they use.
pub fn connector_token(master: &str) -> String {
    derive(master, "connectors")
}

/// The caller sets the edge itself names.
pub mod sets {
    pub const USER: &str = "user:full";
    pub const BOX: &str = "box";
    /// a person's own grid box with sandboxes on (ADR-0192): the box set, but its own sandboxes (machines) reachable
    pub const BOX_SANDBOXES: &str = "box:sandboxes";
    pub const CONNECTOR: &str = "connector";
    pub const APIKEY: &str = "apikey";
    /// an open route's caller without a token (a webhook from the internet)
    pub const PUBLIC: &str = "public";
    /// a team hub's people and keys, as the grid's edge names them (ADR-0148)
    pub const HUB_OWNER: &str = "hub:owner";
    pub const HUB_MEMBER: &str = "hub:member";
    pub const HUB_VIEWER: &str = "hub:viewer";
    pub const HUB_DEPLOY: &str = "hub:deploy";
    pub const HUB_PLAN: &str = "hub:plan";
    /// a GitHub App webhook the grid checked (its signature) and passed to a team's hub (ADR-0148 §8e)
    pub const GRID_GITHUB: &str = "grid:github";
}

/// The set a grid edge's `x-wisp-proxy-via` names, when it names one.
fn proxied_set(via: Option<&str>) -> Option<&'static str> {
    Some(match via? {
        "key" => sets::APIKEY,
        // a webhook delivery the grid let in without a sign-in (ADR-0146): no one, whatever route it reaches
        "hook" => sets::PUBLIC,
        "owner" => sets::HUB_OWNER,
        "member" => sets::HUB_MEMBER,
        "viewer" => sets::HUB_VIEWER,
        "deploy" => sets::HUB_DEPLOY,
        "plan" => sets::HUB_PLAN,
        "github" => sets::GRID_GITHUB,
        _ => return None,
    })
}

/// Decides the agent's set for a session (`agent:session`, or `agent:capped` for a capped task).
pub type AgentSet = std::sync::Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

impl std::fmt::Debug for AuthOptions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthOptions")
            .field("user_set", &self.user_set)
            .field("via_proxy", &self.via_proxy)
            .field("public", &self.public)
            .finish_non_exhaustive()
    }
}

pub struct AuthOptions<'a> {
    pub master: &'a str,
    /// the set the person at the page speaks with: `user:full`, or `box` on a grid box
    pub user_set: &'a str,
    pub via_proxy: bool,
    /// an open route reached from outside: no token is `public`
    pub public: bool,
    pub agent_set: Option<&'a AgentSet>,
    /// an API key's set (`x-wisp-key`, a declared capability set's `key`)
    pub key_set: Option<&'a AgentSet>,
}

/// The session ids a request names, in the order they count.
pub fn named_sessions(params: &BTreeMap<String, String>, h: &HeaderMap, body: &[u8]) -> Vec<String> {
    let mut ids: Vec<String> = ["id", "sid"].iter().filter_map(|k| params.get(*k).filter(|v| !v.is_empty()).cloned()).collect();
    if let Some(s) = header(h, "x-wisp-session").filter(|s| !s.is_empty()) {
        ids.push(s.to_owned());
    }
    if ids.is_empty() && !body.is_empty() {
        // bySession routes name it in the body (v1 internal.js): only read when nothing else did
        if let Ok(serde_json::Value::Object(o)) = serde_json::from_slice::<serde_json::Value>(body)
            && let Some(serde_json::Value::String(s)) = o.get("session").filter(|s| s.as_str().is_some_and(|s| !s.is_empty()))
        {
            ids.push(s.clone());
        }
    }
    ids
}

pub fn resolve(h: &HeaderMap, params: &BTreeMap<String, String>, body: &[u8], o: &AuthOptions<'_>) -> Result<Caller, ApiError> {
    // an untrusted plugin's UI speaks as that plugin (ADR-0048): only ever less than the user, never a built-in
    let as_plugin = header(h, "x-wisp-plugin").filter(|p| untrusted_plugin_id(p)).map(str::to_owned);
    let user = || match &as_plugin {
        Some(p) => Caller { set: format!("plugin:{p}"), session: None, plugin: Some(p.clone()), surface: None },
        None => Caller { set: o.user_set.to_owned(), session: None, plugin: None, surface: None },
    };
    if let Some(token) = h.get("x-wisp-token") {
        let token = token.to_str().map_err(|_| ApiError::BadToken)?;
        if same(token, o.master) {
            return Ok(user());
        }
        if same(token, &connector_token(o.master)) {
            return Ok(Caller { set: sets::CONNECTOR.into(), session: None, plugin: None, surface: None });
        }
        for id in named_sessions(params, h, body) {
            if same(token, &session_token(o.master, &id)) {
                let set = o.agent_set.and_then(|f| f(&id)).unwrap_or_else(|| "agent:session".into());
                return Ok(Caller { set, session: Some(id), plugin: None, surface: None });
            }
        }
        return Err(ApiError::BadToken);
    }
    if crate::phone::token_ok(h, o.master, o.via_proxy) {
        return Ok(user());
    }
    if let Some(key) = h.get("x-wisp-key") {
        let key = key.to_str().map_err(|_| ApiError::BadToken)?;
        return match o.key_set.and_then(|f| f(key)) {
            Some(set) => Ok(Caller { set, session: None, plugin: None, surface: None }),
            None => Err(ApiError::BadToken),
        };
    }
    if o.via_proxy
        && let Some(set) = proxied_set(header(h, "x-wisp-proxy-via"))
    {
        return Ok(Caller { set: set.into(), session: None, plugin: None, surface: None });
    }
    if o.public {
        return Ok(Caller { set: sets::PUBLIC.into(), session: None, plugin: None, surface: None });
    }
    Ok(user())
}

/// The surfaces a client may name in `x-wisp-surface` (ADR-0159); anything else counts as none.
pub const SURFACES: [&str; 3] = ["ui", "cli", "tui"];

/// Where a request came from (ADR-0159), for usage stats only: `/api/mcp` is `mcp` whatever sent it (an agent, the
/// user's editor through `wisp mcp`); else the client's own `x-wisp-surface` when it's one of [`SURFACES`]; else an
/// API key's call is `api`. None: unknown (a script with the token, an old client).
pub fn surface(path: &str, h: &HeaderMap) -> Option<&'static str> {
    if path == "/api/mcp" || path.starts_with("/api/mcp/") {
        return Some("mcp");
    }
    if let Some(s) = header(h, "x-wisp-surface").and_then(|s| SURFACES.into_iter().find(|k| *k == s)) {
        return Some(s);
    }
    h.contains_key("x-wisp-key").then_some("api")
}

/// A plugin the user installed (`user.<name>`): the only ids `x-wisp-plugin` may name.
pub fn untrusted_plugin_id(id: &str) -> bool {
    id.strip_prefix("user.")
        .is_some_and(|n| !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
}

/// Rules the edge keeps whatever the capability data says (v1 edge case 3): a grid API key never
/// manages API keys, and a connector token opens only the connectors' token route.
pub fn edge_denies(caller: &Caller, permission: &str) -> bool {
    match caller.set.as_str() {
        sets::APIKEY | sets::HUB_OWNER | sets::HUB_MEMBER | sets::HUB_VIEWER | sets::HUB_DEPLOY | sets::HUB_PLAN => {
            permission.starts_with("apikeys:") || permission.starts_with("grid:apikeys")
        }
        sets::CONNECTOR => !permission.starts_with("connectors:"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_s_surface_is_its_path_then_its_word_then_its_key() {
        let h = |pairs: &[(&'static str, &'static str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(*k, http::HeaderValue::from_static(v));
            }
            m
        };
        assert_eq!(surface("/api/mcp", &h(&[("x-wisp-surface", "cli")])), Some("mcp"), "wisp mcp's calls are MCP's");
        assert_eq!(surface("/api/cmd", &h(&[("x-wisp-surface", "cli")])), Some("cli"));
        assert_eq!(surface("/api/events", &h(&[("x-wisp-surface", "ui")])), Some("ui"));
        assert_eq!(surface("/api/cmd", &h(&[("x-wisp-surface", "<script>")])), None, "only the known words");
        assert_eq!(surface("/api/cmd", &h(&[("x-wisp-key", "k")])), Some("api"));
        assert_eq!(surface("/api/cmd", &h(&[])), None);
        assert_eq!(surface("/api/mcpx", &h(&[])), None);
    }

    const M: &str = "master-token-0123456789abcdef";

    fn hm(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }
    fn opts(via: bool) -> AuthOptions<'static> {
        AuthOptions { master: M, user_set: "user:full", via_proxy: via, public: false, agent_set: None, key_set: None }
    }
    fn params(id: &str) -> BTreeMap<String, String> {
        BTreeMap::from([("id".to_owned(), id.to_owned())])
    }

    #[test]
    fn tokens_match_v1() {
        // v1: createHmac('sha256', master).update('session:abc').digest('hex')
        assert_eq!(session_token("k", "abc").len(), 64);
        assert_ne!(session_token(M, "a"), session_token(M, "b"));
        assert_ne!(connector_token(M), session_token(M, "connectors"));
        assert_eq!(
            derive("key", "The quick brown fox jumps over the lazy dog"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
    }

    /// ADR-0048: the app sends an untrusted plugin's UI calls with `x-wisp-plugin`: they speak as that plugin (its
    /// own capability set), never as more; a built-in's id, or an agent's token, isn't lowered or raised by it.
    #[test]
    fn an_untrusted_uis_call_speaks_as_its_plugin_and_never_as_more() {
        let page = resolve(&hm(&[("x-wisp-plugin", "user.theme")]), &BTreeMap::new(), b"", &opts(false)).unwrap();
        assert_eq!((page.set.as_str(), page.plugin.as_deref()), ("plugin:user.theme", Some("user.theme")));
        let master = resolve(&hm(&[("x-wisp-token", M), ("x-wisp-plugin", "user.theme")]), &BTreeMap::new(), b"", &opts(false)).unwrap();
        assert_eq!(master.set, "plugin:user.theme");
        for id in ["wisp.plugins", "user.", "user.a b", "kernel"] {
            assert_eq!(resolve(&hm(&[("x-wisp-plugin", id)]), &BTreeMap::new(), b"", &opts(false)).unwrap().set, "user:full", "{id}");
        }
        let t = session_token(M, "s1");
        let agent = resolve(&hm(&[("x-wisp-token", &t), ("x-wisp-plugin", "user.theme")]), &params("s1"), b"", &opts(false)).unwrap();
        assert_eq!(agent.set, "agent:session", "an agent's token stays an agent's");
    }

    #[test]
    fn master_is_the_user_set() {
        let c = resolve(&hm(&[("x-wisp-token", M)]), &BTreeMap::new(), b"", &opts(false)).unwrap();
        assert_eq!(c.set, "user:full");
        let on_box = AuthOptions { user_set: "box", ..opts(false) };
        assert_eq!(resolve(&hm(&[("x-wisp-token", M)]), &BTreeMap::new(), b"", &on_box).unwrap().set, "box");
    }

    #[test]
    fn agent_token_speaks_for_its_session_only() {
        let t = session_token(M, "s1");
        let c = resolve(&hm(&[("x-wisp-token", &t)]), &params("s1"), b"", &opts(false)).unwrap();
        assert_eq!((c.set.as_str(), c.session.as_deref()), ("agent:session", Some("s1")));
        assert!(matches!(resolve(&hm(&[("x-wisp-token", &t)]), &params("s2"), b"", &opts(false)), Err(ApiError::BadToken)));
        // the header names it when the URL doesn't
        assert!(resolve(&hm(&[("x-wisp-token", &t), ("x-wisp-session", "s1")]), &BTreeMap::new(), b"", &opts(false)).is_ok());
        // then the body
        assert!(resolve(&hm(&[("x-wisp-token", &t)]), &BTreeMap::new(), br#"{"session":"s1"}"#, &opts(false)).is_ok());
        assert!(resolve(&hm(&[("x-wisp-token", &t)]), &BTreeMap::new(), br#"{"session":"s2"}"#, &opts(false)).is_err());
        // the URL wins over the body: naming another session in the body doesn't help
        assert!(resolve(&hm(&[("x-wisp-token", &t)]), &params("s2"), br#"{"session":"s1"}"#, &opts(false)).is_err());
        // nothing named: a 403
        assert!(resolve(&hm(&[("x-wisp-token", &t)]), &BTreeMap::new(), b"", &opts(false)).is_err());
    }

    #[test]
    fn capped_sessions_get_their_set() {
        let f: AgentSet = std::sync::Arc::new(|id: &str| (id == "s1").then(|| "agent:capped".to_owned()));
        let o = AuthOptions { agent_set: Some(&f), ..opts(false) };
        let c = resolve(&hm(&[("x-wisp-token", &session_token(M, "s1"))]), &params("s1"), b"", &o).unwrap();
        assert_eq!(c.set, "agent:capped");
    }

    #[test]
    fn wrong_token_is_403_whatever_else() {
        assert!(matches!(resolve(&hm(&[("x-wisp-token", "nope")]), &BTreeMap::new(), b"", &opts(true)), Err(ApiError::BadToken)));
        assert!(matches!(resolve(&hm(&[("x-wisp-token", "")]), &BTreeMap::new(), b"", &opts(false)), Err(ApiError::BadToken)));
    }

    #[test]
    fn connectors_and_api_keys() {
        let c = resolve(&hm(&[("x-wisp-token", &connector_token(M))]), &BTreeMap::new(), b"", &opts(false)).unwrap();
        assert_eq!(c.set, "connector");
        assert!(edge_denies(&c, "settings:write"));
        assert!(!edge_denies(&c, "connectors:token"));
        let k = resolve(&hm(&[("x-wisp-proxy-via", "key")]), &BTreeMap::new(), b"", &opts(true)).unwrap();
        assert_eq!(k.set, "apikey");
        assert!(edge_denies(&k, "apikeys:create"));
        assert!(!edge_denies(&k, "runtime:create"));
        // not through the proxy, the header means nothing
        assert_eq!(resolve(&hm(&[("x-wisp-proxy-via", "key")]), &BTreeMap::new(), b"", &opts(false)).unwrap().set, "user:full");
        // a webhook the grid let in unsigned-in is no one, never the box's owner
        assert_eq!(resolve(&hm(&[("x-wisp-proxy-via", "hook")]), &BTreeMap::new(), b"", &opts(true)).unwrap().set, "public");
    }

    /// ADR-0148: a hub's member, viewer and keys each speak for their own set, only from behind the grid's proxy; a
    /// word the edge doesn't send is the person's set, as before.
    #[test]
    fn a_hubs_people_and_keys_get_their_sets() {
        let set = |via: &str, proxy: bool| resolve(&hm(&[("x-wisp-proxy-via", via)]), &BTreeMap::new(), b"", &opts(proxy)).unwrap().set;
        assert_eq!(set("member", true), "hub:member");
        assert_eq!(set("viewer", true), "hub:viewer");
        assert_eq!(set("deploy", true), "hub:deploy");
        assert_eq!(set("plan", true), "hub:plan");
        assert_eq!(set("member", false), "user:full", "not through the proxy, the header means nothing");
        assert_eq!(set("owner", true), "hub:owner");
        assert_eq!(set("admin", true), "user:full", "a word the edge doesn't send is the person's set");
        let member = Caller { set: "hub:member".into(), session: None, plugin: None, surface: None };
        assert!(edge_denies(&member, "apikeys:create"));
        // what each set holds, from capabilities.json
        let may =
            |set: &str, p: &str| wisp_kernel::caps::allowed(&Caller { set: set.into(), session: None, plugin: None, surface: None }, p);
        // a hub's machines are its own sandboxes: its people reach them (a box's person never reaches a machine)
        assert!(may("hub:owner", "machines:add") && may("hub:member", "machines:list") && !may("box", "machines:list"));
        // a box or a sandbox shows its pages to the wisp that keeps it (ADR-0212); an agent never opens one through the link
        assert!(may("box", "machine:page") && may("user:full", "machine:page") && !may("agent:session", "machine:page"));
        assert!(!may("hub:owner", "grid-client:computer") && !may("hub:owner", "update:apply"));
        // a person's own box with sandboxes on: its sandboxes are machines it reaches, the rest as a box (ADR-0192)
        assert!(may("box:sandboxes", "machines:update") && may("box:sandboxes", "sandbox:launch"));
        assert!(
            !may("box:sandboxes", "grid-client:computer")
                && !may("box:sandboxes", "update:apply")
                && !may("box:sandboxes", "notify:native")
        );
        assert!(may("hub:member", "runtime:create") && may("hub:member", "automations:fire"));
        for p in ["secrets:read{key:x}", "settings:set", "plugins:install", "accounts:add", "resources:apply", "grid-client:keysCreate"] {
            assert!(!may("hub:member", p), "a member may not {p}");
            assert!(!may("hub:viewer", p), "a viewer may not {p}");
        }
        // a deploy reaches what each kind reads and applies through (crew, triggers, projects…), and does no work
        assert!(may("hub:deploy", "resources:apply") && may("hub:deploy", "resources:plan") && may("hub:deploy", "crew:read"));
        for p in ["runtime:create", "session:followUp", "resources:secretSet", "secrets:read{key:x}", "machines:route", "automations:fire"]
        {
            assert!(!may("hub:deploy", p), "a deploy key may not {p}");
            assert!(!may("hub:plan", p), "a plan key may not {p}");
        }
        // a plan key holds the same set, read-only (the kernel refuses its writes: wisp-kernel kernel_dispatch.rs)
        assert!(wisp_kernel::caps::set_of("hub:plan").is_some_and(|s| s.read_only));
        assert!(!wisp_kernel::caps::set_of("hub:deploy").is_some_and(|s| s.read_only));
    }
}
