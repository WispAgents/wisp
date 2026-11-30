//! The grid as a SAML 2.0 service provider for a team (ADR-0154): the identity provider's metadata read, the
//! `AuthnRequest` sent with the HTTP-Redirect binding, and the `Response` posted back to the ACS checked.
//!
//! A response is taken only when all of these hold, else it's refused with what failed:
//! - it answers our own request (`InResponseTo`): identity provider-initiated sign-in isn't taken (it can't be bound to a browser);
//! - its status is Success; it holds exactly one `Assertion` and no `EncryptedAssertion`;
//! - the assertion is signed, or the response around it is (`dsig.rs`), and everything read is read from that element;
//! - the issuer is the identity provider's entity ID; the audience is ours; the bearer confirmation's recipient is our ACS, it isn't
//!   past `NotOnOrAfter`; `Conditions` hold now (3 minutes of clock skew either way); `Destination`, when there, is ours.
use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::dsig::{DS, ids, keys, verify};
use super::xml::{Element, Scope, parse};
use crate::error::{Result, bad};

pub const MD: &str = "urn:oasis:names:tc:SAML:2.0:metadata";
pub const SAMLP: &str = "urn:oasis:names:tc:SAML:2.0:protocol";
pub const SAML: &str = "urn:oasis:names:tc:SAML:2.0:assertion";
const REDIRECT: &str = "urn:oasis:names:tc:SAML:2.0:bindings:HTTP-Redirect";
const POST: &str = "urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST";
const SUCCESS: &str = "urn:oasis:names:tc:SAML:2.0:status:Success";
const BEARER: &str = "urn:oasis:names:tc:SAML:2.0:cm:bearer";
const TRANSIENT: &str = "urn:oasis:names:tc:SAML:2.0:nameid-format:transient";
const SKEW_MS: i64 = 180_000;

/// An identity provider, from its metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Idp {
    pub entity_id: String,
    /// its single sign-on URL for the HTTP-Redirect binding
    pub sso_url: String,
    /// its signing certificates (base64 DER)
    pub certs: Vec<String>,
}

fn refuse(why: &str) -> crate::GridError {
    bad(format!("The identity provider's SAML answer isn't taken: {why}."), 403)
}

/// The identity provider in `xml` (an `EntityDescriptor`, or the first in an `EntitiesDescriptor`).
pub fn idp(xml: &str) -> Result<Idp> {
    let root = parse(xml)?;
    let top = Scope::default();
    let (ed, scope) = if root.local() == "EntitiesDescriptor" {
        let ed = root.kids(&top, MD, "EntityDescriptor").next().ok_or_else(|| bad("The metadata names no identity provider.", 400))?;
        (ed, top.with(&root))
    } else {
        (&root, top)
    };
    if ed.local() != "EntityDescriptor" {
        return Err(bad("That isn't SAML metadata (an EntityDescriptor).", 400));
    }
    let entity_id = ed.attr("entityID").filter(|e| !e.is_empty()).ok_or_else(|| bad("The metadata has no entityID.", 400))?.to_owned();
    let in_ed = scope.with(ed);
    let d = ed.kids(&scope, MD, "IDPSSODescriptor").next().ok_or_else(|| bad("The metadata has no IDPSSODescriptor.", 400))?;
    let in_d = in_ed.with(d);
    let sso_url = d
        .kids(&in_ed, MD, "SingleSignOnService")
        .find(|s| s.attr("Binding") == Some(REDIRECT))
        .and_then(|s| s.attr("Location"))
        .filter(|l| l.starts_with("https://") || l.starts_with("http://"))
        .ok_or_else(|| bad("The metadata has no single sign-on URL for the HTTP-Redirect binding.", 400))?
        .to_owned();
    let mut certs = Vec::new();
    for kd in d.kids(&in_ed, MD, "KeyDescriptor").filter(|k| k.attr("use").is_none_or(|u| u == "signing")) {
        let in_kd = in_d.with(kd);
        for ki in kd.kids(&in_d, DS, "KeyInfo") {
            let in_ki = in_kd.with(ki);
            for xd in ki.kids(&in_kd, DS, "X509Data") {
                certs.extend(xd.kids(&in_ki, DS, "X509Certificate").map(|c| c.text().split_whitespace().collect::<String>()));
            }
        }
    }
    keys(&certs)?;
    Ok(Idp { entity_id, sso_url, certs })
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// Where the browser goes: the identity provider's sign-on URL with our `AuthnRequest` (`request_id`) deflated, and `relay`.
pub fn request_url(idp: &Idp, sp_entity: &str, acs: &str, request_id: &str, relay: &str, now: i64) -> Result<String> {
    use std::io::Write as _;
    let xml = format!(
        r#"<samlp:AuthnRequest xmlns:samlp="{SAMLP}" xmlns:saml="{SAML}" ID="{}" Version="2.0" IssueInstant="{}" Destination="{}" AssertionConsumerServiceURL="{}" ProtocolBinding="{POST}"><saml:Issuer>{}</saml:Issuer><samlp:NameIDPolicy AllowCreate="true"/></samlp:AuthnRequest>"#,
        esc(request_id),
        crate::mail::iso_of(now),
        esc(&idp.sso_url),
        esc(acs),
        esc(sp_entity)
    );
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(xml.as_bytes()).map_err(|e| bad(e.to_string(), 500))?;
    let deflated = z.finish().map_err(|e| bad(e.to_string(), 500))?;
    let q = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("SAMLRequest", &STANDARD.encode(deflated))
        .append_pair("RelayState", relay)
        .finish();
    Ok(format!("{}{}{q}", idp.sso_url, if idp.sso_url.contains('?') { '&' } else { '?' }))
}

/// Our metadata, for the team's identity provider: entity ID and ACS (HTTP-POST).
pub fn sp_metadata(sp_entity: &str, acs: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<md:EntityDescriptor xmlns:md="{MD}" entityID="{}"><md:SPSSODescriptor AuthnRequestsSigned="false" WantAssertionsSigned="true" protocolSupportEnumeration="urn:oasis:names:tc:SAML:2.0:protocol"><md:NameIDFormat>urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress</md:NameIDFormat><md:AssertionConsumerService Binding="{POST}" Location="{}" index="0" isDefault="true"/></md:SPSSODescriptor></md:EntityDescriptor>
"#,
        esc(sp_entity),
        esc(acs)
    )
}

/// What a checked assertion says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Said {
    /// the assertion's ID, for the one-use check
    pub id: String,
    /// when it stops being valid (ms), for how long that check keeps it
    pub until: i64,
    pub name_id: String,
    pub name_id_format: String,
    /// attribute name (and friendly name) → values
    pub attrs: BTreeMap<String, Vec<String>>,
}

/// What a response must match.
#[derive(Debug, Clone, Copy)]
pub struct Expect<'a> {
    pub idp: &'a Idp,
    pub sp_entity: &'a str,
    pub acs: &'a str,
    pub request_id: &'a str,
    pub now: i64,
}

fn time_ok(e: &Element, now: i64) -> Result<()> {
    if let Some(nb) = e.attr("NotBefore") {
        let t = crate::mail::iso_ms(nb).ok_or_else(|| refuse("a time can't be read"))?;
        if now + SKEW_MS < t {
            return Err(refuse("it isn't valid yet (check the clocks)"));
        }
    }
    if let Some(na) = e.attr("NotOnOrAfter") {
        let t = crate::mail::iso_ms(na).ok_or_else(|| refuse("a time can't be read"))?;
        if now - SKEW_MS >= t {
            return Err(refuse("it has expired"));
        }
    }
    Ok(())
}

/// The `SAMLResponse` form field (base64), checked against `x`: what its assertion says.
#[allow(clippy::too_many_lines)] // one check after another, in the order the spec reads
pub fn response(b64: &str, x: Expect<'_>) -> Result<Said> {
    let raw = STANDARD.decode(b64.split_whitespace().collect::<String>()).map_err(|_| refuse("it isn't base64"))?;
    let text = String::from_utf8(raw).map_err(|_| refuse("it isn't UTF-8"))?;
    let root = parse(&text)?;
    let top = Scope::default();
    if root.local() != "Response" || top.with(&root).uri(root.prefix()) != Some(SAMLP) {
        return Err(refuse("it isn't a SAML Response"));
    }
    let inside = top.with(&root);
    if root.attr("InResponseTo") != Some(x.request_id) {
        return Err(refuse("it doesn't answer this sign-in (start again from wisp)"));
    }
    if root.attr("Destination").is_some_and(|d| d != x.acs) {
        return Err(refuse("it was sent to another address"));
    }
    let status = root
        .kids(&top, SAMLP, "Status")
        .next()
        .and_then(|s| s.kids(&inside, SAMLP, "StatusCode").next())
        .and_then(|c| c.attr("Value"))
        .unwrap_or_default();
    if status != SUCCESS {
        return Err(refuse(&format!("the identity provider said {}", status.rsplit(':').next().unwrap_or("no"))));
    }
    if root.kids(&top, SAML, "EncryptedAssertion").next().is_some() {
        return Err(refuse("its assertion is encrypted: turn assertion encryption off for wisp at the identity provider"));
    }
    let mut assertions = root.kids(&top, SAML, "Assertion");
    let a = assertions.next().ok_or_else(|| refuse("it has no assertion"))?;
    if assertions.next().is_some() {
        return Err(refuse("it has more than one assertion"));
    }
    let keys = keys(&x.idp.certs)?;
    let mut all = Vec::new();
    ids(&root, &mut all);
    // the assertion's own signature, else the response's (which covers the one assertion in it)
    let assertion_signed = a.kids(&inside, DS, "Signature").next().is_some();
    if assertion_signed {
        verify(a, &inside, &all, &keys)?;
    } else {
        verify(&root, &top, &all, &keys)?;
    }
    if root.kids(&top, SAML, "Issuer").next().is_some_and(|i| i.text().trim() != x.idp.entity_id) {
        return Err(refuse("another identity provider issued it"));
    }
    let in_a = inside.with(a);
    let issuer = a.kids(&inside, SAML, "Issuer").next().map(|i| i.text().trim().to_owned()).unwrap_or_default();
    if issuer != x.idp.entity_id {
        return Err(refuse("another identity provider issued the assertion"));
    }
    let subject = a.kids(&inside, SAML, "Subject").next().ok_or_else(|| refuse("the assertion has no subject"))?;
    let in_s = in_a.with(subject);
    let name_id = subject.kids(&in_a, SAML, "NameID").next().ok_or_else(|| refuse("the subject has no NameID"))?;
    let confirmed = subject.kids(&in_a, SAML, "SubjectConfirmation").filter(|c| c.attr("Method") == Some(BEARER)).any(|c| {
        c.kids(&in_s, SAML, "SubjectConfirmationData").any(|d| {
            d.attr("Recipient") == Some(x.acs)
                // signed, so a captured assertion can't be wrapped in a new response to another sign-in
                && d.attr("InResponseTo") == Some(x.request_id)
                && d.attr("NotOnOrAfter").is_some()
                && time_ok(d, x.now).is_ok()
        })
    });
    if !confirmed {
        return Err(refuse("its bearer confirmation isn't for this address, or it expired"));
    }
    let conds = a.kids(&inside, SAML, "Conditions").next().ok_or_else(|| refuse("the assertion has no conditions"))?;
    time_ok(conds, x.now)?;
    let in_c = in_a.with(conds);
    let ours = conds
        .kids(&in_a, SAML, "AudienceRestriction")
        .flat_map(|r| r.kids(&in_c, SAML, "Audience").map(|au| au.text().trim().to_owned()).collect::<Vec<_>>())
        .any(|au| au == x.sp_entity);
    if !ours {
        return Err(refuse(&format!("its audience isn't wisp's ({}): set it at the identity provider", x.sp_entity)));
    }
    let mut attrs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for st in a.kids(&inside, SAML, "AttributeStatement") {
        let in_st = in_a.with(st);
        for at in st.kids(&in_a, SAML, "Attribute") {
            let vals: Vec<String> =
                at.kids(&in_st, SAML, "AttributeValue").map(|v| v.text().trim().to_owned()).filter(|v| !v.is_empty()).collect();
            for n in [at.attr("Name"), at.attr("FriendlyName")].into_iter().flatten() {
                attrs.entry(n.to_owned()).or_default().extend(vals.iter().cloned());
            }
        }
    }
    let until = conds.attr("NotOnOrAfter").and_then(crate::mail::iso_ms).unwrap_or(x.now + 600_000);
    Ok(Said {
        id: a.attr("ID").unwrap_or_default().to_owned(),
        until,
        name_id: name_id.text().trim().to_owned(),
        name_id_format: name_id.attr("Format").unwrap_or_default().to_owned(),
        attrs,
    })
}

/// The names identity providers put an address under, when the team names none.
const EMAIL_NAMES: [&str; 5] = [
    "email",
    "mail",
    "emailaddress",
    "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress",
    "urn:oid:0.9.2342.19200300.100.1.3",
];
/// The names groups come under, besides the team's `groupsClaim`.
const GROUP_NAMES: [&str; 3] = ["groups", "http://schemas.microsoft.com/ws/2008/06/identity/claims/groups", "memberOf"];

impl Said {
    /// As an identity for team `slug`'s sign-in: its address from `email_attr` (or the usual names, or a `NameID` that's
    /// an address), its groups under `groups_claim` in its claims. A transient `NameID` changes at every sign-in, so
    /// the address is the subject then.
    pub fn identity(&self, slug: &str, email_attr: &str, groups_claim: &str) -> Result<crate::auth::Identity> {
        let first = |n: &str| self.attrs.get(n).and_then(|v| v.first()).cloned();
        let email = if email_attr.is_empty() { EMAIL_NAMES.iter().find_map(|n| first(n)) } else { first(email_attr) }
            .or_else(|| self.name_id.contains('@').then(|| self.name_id.clone()))
            .unwrap_or_default()
            .to_lowercase();
        let subject = if self.name_id_format == TRANSIENT || self.name_id.is_empty() { email.clone() } else { self.name_id.clone() };
        if subject.is_empty() {
            return Err(refuse("it names nobody (no NameID and no address)"));
        }
        let mut groups: Vec<String> = Vec::new();
        for n in std::iter::once(groups_claim).chain(GROUP_NAMES) {
            for g in self.attrs.get(n).into_iter().flatten() {
                if !groups.contains(g) {
                    groups.push(g.clone());
                }
            }
        }
        let name = first("displayName")
            .or_else(|| first("name"))
            .or_else(|| first("http://schemas.microsoft.com/identity/claims/displayname"))
            .unwrap_or_default();
        Ok(crate::auth::Identity {
            provider: format!("sso:{slug}"),
            subject,
            email_verified: !email.is_empty(),
            login: email.clone(),
            email,
            name,
            claims: serde_json::json!({ groups_claim: groups }),
            ..crate::auth::Identity::default()
        })
    }
}

#[cfg(test)]
#[path = "sp_tests.rs"]
pub(crate) mod tests;
