//! A team's own sign-in on its page (ADR-0152): whether it has one, who it lets in, the callback URL and SCIM base URL
//! to give the identity provider (each with Copy). An owner changes it with the guided setup (`teams_sso_setup.rs`) or
//! `wisp team sso`.
use super::esc;
use super::icons::SHIELD;

/// What the page says about a team's sign-in.
#[derive(Debug, Clone, Default)]
pub struct SsoRow {
    /// the grid lets teams have their own (grid.json `auth.teamSso`)
    pub on: bool,
    /// its issuer, when it has one
    pub issuer: Option<String>,
    pub domains: Vec<String>,
    pub required: bool,
    pub scim: bool,
    pub callback: String,
    /// a SAML sign-in: its ACS URL and entity ID, given to the provider instead of the redirect URI
    pub saml: Option<(String, String)>,
    pub scim_url: String,
    pub sign_in: String,
}

fn copy_row(what: &str, value: &str) -> String {
    format!(
        r#"<div class="r"><div class="tx"><b>{what}</b><small><code>{v}</code></small></div><button class="ghost line" type="button" data-copy="{v}"><span>Copy</span></button></div>"#,
        v = esc(value)
    )
}

/// The section's rows.
pub fn sso_rows(slug: &str, s: &SsoRow) -> String {
    if !s.on {
        return format!(
            r#"<div class="r"><span class="ic">{SHIELD}</span><div class="tx"><b>Off on this grid</b><small>Its operator turns on teams' own sign-in (grid.json <code>auth.teamSso</code>); until then {} signs in the grid's ways.</small></div></div>"#,
            esc(slug)
        );
    }
    let head = match &s.issuer {
        None => format!(
            r#"<div class="r"><span class="ic">{SHIELD}</span><div class="tx"><b>The grid's ways</b><small>Set your identity provider (Okta, Entra, Google Workspace, Keycloak…): <code>wisp team sso {} set sso.json</code></small></div></div>"#,
            esc(slug)
        ),
        Some(i) => {
            let who = if s.domains.is_empty() { "anyone it signs in".to_owned() } else { s.domains.join(", ") };
            format!(
                r#"<div class="r"><span class="ic">{SHIELD}</span><div class="tx"><b>{}</b><small>Lets in {} · {} · SCIM {}</small></div></div>"#,
                esc(i),
                esc(&who),
                if s.required { "required" } else { "optional" },
                if s.scim { "on" } else { "off" }
            )
        }
    };
    let provider = match &s.saml {
        Some((acs, entity)) => copy_row("Single sign-on URL (ACS) for your provider", acs) + &copy_row("Audience (entity ID)", entity),
        None => copy_row("Redirect URI for your provider", &s.callback),
    };
    head + &copy_row("Sign-in link", &s.sign_in) + &provider + &copy_row("SCIM base URL", &s.scim_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_says_off_unset_or_set_with_the_urls_to_copy() {
        let base = SsoRow {
            callback: "https://g.test/auth/sso%3Aacme/callback".into(),
            scim_url: "https://g.test/scim/v2/acme".into(),
            ..SsoRow::default()
        };
        assert!(sso_rows("acme", &base).contains("auth.teamSso"), "off on the grid");
        let unset = sso_rows("acme", &SsoRow { on: true, ..base.clone() });
        assert!(unset.contains("wisp team sso acme set") && unset.contains("data-copy=\"https://g.test/auth/sso%3Aacme/callback\""));
        let set = sso_rows(
            "acme",
            &SsoRow { on: true, issuer: Some("https://acme.okta.com".into()), domains: vec!["acme.com".into()], required: true, ..base },
        );
        assert!(set.contains("https://acme.okta.com") && set.contains("Lets in acme.com · required · SCIM off"), "{set}");
    }

    #[test]
    fn a_saml_sign_in_shows_its_acs_and_entity_id_not_a_redirect_uri() {
        let s = SsoRow {
            on: true,
            issuer: Some("https://saml.example.com/entityid".into()),
            callback: "https://g.test/auth/sso%3Aacme/callback".into(),
            saml: Some(("https://g.test/saml/acme/acs".into(), "https://g.test/saml/acme".into())),
            ..SsoRow::default()
        };
        let out = sso_rows("acme", &s);
        assert!(out.contains("https://g.test/saml/acme/acs") && out.contains("Audience (entity ID)"));
        assert!(!out.contains("Redirect URI"), "{out}");
    }
}
