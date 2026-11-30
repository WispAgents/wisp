//! SAML responses signed here with a real RSA key, and the ways an attacker bends them: each must be refused.
#![allow(clippy::unwrap_used, clippy::too_many_lines, clippy::needless_pass_by_value)]

use base64::engine::general_purpose::STANDARD;
use rsa::pkcs1v15::SigningKey;
use rsa::signature::{SignatureEncoding as _, Signer as _};
use sha2::{Digest, Sha256};

use super::super::c14n::{Opts, canonicalize};
use super::super::xml::{Element, Scope, parse};
use super::*;

const NOW: i64 = 1_800_000_000_000;
const SP: &str = "https://grid.test/saml/acme";
const ACS: &str = "https://grid.test/saml/acme/acs";
const IDP: &str = "https://idp.test/entity";
const REQ: &str = "_req1";

/// A self-signed certificate for `rsa_key()`, as metadata has it (base64 DER).
fn cert() -> String {
    use std::str::FromStr as _;
    use x509_cert::builder::{Builder as _, CertificateBuilder, Profile};
    use x509_cert::der::Encode as _;
    use x509_cert::name::Name;
    use x509_cert::serial_number::SerialNumber;
    use x509_cert::spki::SubjectPublicKeyInfoOwned;
    use x509_cert::time::Validity;
    let key = crate::auth::tests::rsa_key();
    let pubkey = rsa::pkcs8::EncodePublicKey::to_public_key_der(&key.to_public_key()).unwrap();
    let spki = SubjectPublicKeyInfoOwned::try_from(pubkey.as_bytes()).unwrap();
    let name = Name::from_str("CN=idp.test").unwrap();
    let signer = SigningKey::<Sha256>::new(key);
    let b = CertificateBuilder::new(
        Profile::Root,
        SerialNumber::from(1u32),
        Validity::from_now(std::time::Duration::from_secs(3600)).unwrap(),
        name,
        spki,
        &signer,
    )
    .unwrap();
    let c = b.build::<rsa::pkcs1v15::Signature>().unwrap();
    STANDARD.encode(c.to_der().unwrap())
}

pub(crate) fn idp_meta() -> String {
    format!(
        r#"<md:EntityDescriptor xmlns:md="urn:oasis:names:tc:SAML:2.0:metadata" entityID="{IDP}"><md:IDPSSODescriptor protocolSupportEnumeration="urn:oasis:names:tc:SAML:2.0:protocol"><md:KeyDescriptor use="signing"><ds:KeyInfo xmlns:ds="http://www.w3.org/2000/09/xmldsig#"><ds:X509Data><ds:X509Certificate>{}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></md:KeyDescriptor><md:SingleSignOnService Binding="urn:oasis:names:tc:SAML:2.0:bindings:HTTP-Redirect" Location="https://idp.test/sso"/></md:IDPSSODescriptor></md:EntityDescriptor>"#,
        cert()
    )
}

/// What the test response says.
#[derive(Clone)]
pub(crate) struct R {
    pub audience: String,
    pub recipient: String,
    pub in_response_to: String,
    pub not_after: i64,
    pub issuer: String,
    pub digest: String,
    pub now: i64,
    pub name_id: String,
    pub groups: Vec<String>,
    /// the response's own Destination and `InResponseTo` (outside the signed assertion)
    pub destination: String,
    pub response_irt: String,
    /// the assertion's ID (a new one each time, as identity providers make them)
    pub id: String,
}

pub(crate) fn ok() -> R {
    R {
        audience: SP.into(),
        recipient: ACS.into(),
        in_response_to: REQ.into(),
        not_after: NOW + 300_000,
        issuer: IDP.into(),
        digest: "http://www.w3.org/2001/04/xmlenc#sha256".into(),
        now: NOW,
        name_id: "ada@acme.com".into(),
        groups: vec!["wisp-admins".into(), "eng".into()],
        destination: ACS.into(),
        response_irt: REQ.into(),
        id: "a1".into(),
    }
}

fn find<'a>(e: &'a Element, scope: &Scope, local: &str) -> Option<(&'a Element, Scope)> {
    if e.local() == local {
        return Some((e, scope.clone()));
    }
    let inner = scope.with(e);
    e.elements().find_map(|k| find(k, &inner, local))
}

/// A response whose assertion `a1` is signed; `{SIG}` where the signature goes.
fn assertion(r: &R, id: &str, sig: &str) -> String {
    let t = |ms: i64| crate::mail::iso_of(ms);
    let groups = r.groups.iter().fold(String::new(), |mut out, g| {
        out.push_str("<saml:AttributeValue>");
        out.push_str(g);
        out.push_str("</saml:AttributeValue>");
        out
    });
    format!(
        r#"<saml:Assertion xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion" ID="{id}" Version="2.0" IssueInstant="{now}"><saml:Issuer>{iss}</saml:Issuer>{sig}<saml:Subject><saml:NameID Format="urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress">{nid}</saml:NameID><saml:SubjectConfirmation Method="urn:oasis:names:tc:SAML:2.0:cm:bearer"><saml:SubjectConfirmationData InResponseTo="{irt}" NotOnOrAfter="{na}" Recipient="{rcp}"/></saml:SubjectConfirmation></saml:Subject><saml:Conditions NotBefore="{nb}" NotOnOrAfter="{na}"><saml:AudienceRestriction><saml:Audience>{aud}</saml:Audience></saml:AudienceRestriction></saml:Conditions><saml:AttributeStatement><saml:Attribute Name="groups">{groups}</saml:Attribute></saml:AttributeStatement></saml:Assertion>"#,
        now = t(r.now),
        iss = r.issuer,
        irt = r.in_response_to,
        na = t(r.not_after),
        nb = t(r.now - 60_000),
        rcp = r.recipient,
        aud = r.audience,
        nid = r.name_id,
    )
}

fn response_xml(inner: &str) -> String {
    response_for(&ok(), inner)
}

fn response_for(r: &R, inner: &str) -> String {
    format!(
        r#"<samlp:Response xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol" ID="_resp" Version="2.0" IssueInstant="{}" Destination="{}" InResponseTo="{}"><samlp:Status><samlp:StatusCode Value="urn:oasis:names:tc:SAML:2.0:status:Success"/></samlp:Status>{inner}</samlp:Response>"#,
        crate::mail::iso_of(r.now),
        r.destination,
        r.response_irt
    )
}

/// `r`'s assertion, signed the way identity providers do.
pub(crate) fn signed(r: &R) -> String {
    let doc = response_for(r, &assertion(r, &r.id, ""));
    let root = parse(&doc).unwrap();
    let (a, scope) = find(&root, &Scope::default(), "Assertion").unwrap();
    let body = canonicalize(a, &scope, Opts { skip: None, inclusive: &[] });
    let digest = STANDARD.encode(Sha256::digest(body.as_bytes()));
    let si = format!(
        r##"<ds:SignedInfo><ds:CanonicalizationMethod Algorithm="http://www.w3.org/2001/10/xml-exc-c14n#"/><ds:SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"/><ds:Reference URI="#{id}"><ds:Transforms><ds:Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"/><ds:Transform Algorithm="http://www.w3.org/2001/10/xml-exc-c14n#"/></ds:Transforms><ds:DigestMethod Algorithm="{}"/><ds:DigestValue>{digest}</ds:DigestValue></ds:Reference></ds:SignedInfo>"##,
        r.digest,
        id = r.id
    );
    let sig0 = format!(
        r#"<ds:Signature xmlns:ds="http://www.w3.org/2000/09/xmldsig#">{si}<ds:SignatureValue>SIG</ds:SignatureValue></ds:Signature>"#
    );
    let doc = response_for(r, &assertion(r, &r.id, &sig0));
    let root = parse(&doc).unwrap();
    let (s, scope) = find(&root, &Scope::default(), "SignedInfo").unwrap();
    let c = canonicalize(s, &scope, Opts { skip: None, inclusive: &[] });
    let value = STANDARD.encode(SigningKey::<Sha256>::new(crate::auth::tests::rsa_key()).sign(c.as_bytes()).to_bytes());
    doc.replace(">SIG<", &format!(">{value}<"))
}

fn check(xml: &str) -> Result<Said> {
    let idp = idp(&idp_meta()).unwrap();
    response(&STANDARD.encode(xml), Expect { idp: &idp, sp_entity: SP, acs: ACS, request_id: REQ, now: NOW })
}

#[test]
fn metadata_is_read_and_a_request_is_deflated_into_the_redirect() {
    let i = idp(&idp_meta()).unwrap();
    assert_eq!((i.entity_id.as_str(), i.sso_url.as_str(), i.certs.len()), (IDP, "https://idp.test/sso", 1));
    let url = request_url(&i, SP, ACS, REQ, "st8", NOW).unwrap();
    let q: std::collections::HashMap<String, String> = url::Url::parse(&url).unwrap().query_pairs().into_owned().collect();
    assert_eq!(q["RelayState"], "st8");
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut flate2::read::DeflateDecoder::new(&STANDARD.decode(&q["SAMLRequest"]).unwrap()[..]), &mut xml)
        .unwrap();
    assert!(xml.contains(&format!("ID=\"{REQ}\"")) && xml.contains(ACS) && xml.contains(SP), "{xml}");
    assert!(sp_metadata(SP, ACS).contains(ACS));
    assert!(idp("<r/>").is_err());
}

#[test]
fn a_signed_response_is_taken_and_read_into_an_identity() {
    let said = check(&signed(&ok())).unwrap();
    assert_eq!(said.name_id, "ada@acme.com");
    assert_eq!(said.attrs["groups"], ["wisp-admins", "eng"]);
    assert_eq!(said.id, "a1");
    let idn = said.identity("acme", "", "groups").unwrap();
    assert_eq!(
        (idn.provider.as_str(), idn.subject.as_str(), idn.email.as_str(), idn.email_verified),
        ("sso:acme", "ada@acme.com", "ada@acme.com", true)
    );
    assert_eq!(crate::team_sso::groups(&idn.claims, "groups"), ["wisp-admins", "eng"]);
}

#[test]
fn every_bent_response_is_refused() {
    let refused = |xml: String, why: &str| {
        let e = check(&xml).unwrap_err().to_string();
        assert!(e.contains(why), "wanted {why:?}, got {e}");
    };
    let good = signed(&ok());
    // tampering with signed content
    refused(good.replace("ada@acme.com", "eve@acme.com"), "changed");
    // signature wrapping: an unsigned evil assertion next to (or around) the signed one
    let evil = assertion(&ok(), "a2", "").replace("ada@", "eve@");
    refused(good.replace("</samlp:Status>", &format!("</samlp:Status>{evil}")), "more than one assertion");
    // the signed assertion moved into an extension, an unsigned one in its place
    let a_start = good.find("<saml:Assertion").unwrap();
    let a_end = good.find("</saml:Assertion>").unwrap() + "</saml:Assertion>".len();
    let signed_a = &good[a_start..a_end];
    let wrapped = response_xml(&format!("<samlp:Extensions>{signed_a}</samlp:Extensions>{}", evil.replace("a2", "a1")));
    assert!(check(&wrapped).is_err(), "a wrapped signature never vouches for another element");
    // a reference to another element
    refused(good.replace("URI=\"#a1\"", "URI=\"#_resp\""), "reference");
    // a weak digest
    refused(signed(&R { digest: "http://www.w3.org/2000/09/xmldsig#sha1".into(), ..ok() }), "SHA-1");
    // wrong audience, recipient, request, issuer; expired
    refused(signed(&R { audience: "https://other.test".into(), ..ok() }), "audience");
    refused(signed(&R { recipient: "https://evil.test/acs".into(), ..ok() }), "bearer confirmation");
    refused(signed(&R { in_response_to: "_other".into(), ..ok() }), "bearer confirmation");
    refused(signed(&R { issuer: "https://evil.test".into(), ..ok() }), "issued");
    refused(signed(&R { not_after: NOW - 400_000, ..ok() }), "bearer confirmation");
    // the response for another sign-in, unsigned
    refused(good.replacen(&format!("InResponseTo=\"{REQ}\""), "InResponseTo=\"_x\"", 1), "doesn't answer");
    // an unsigned response
    let unsigned = response_xml(&assertion(&ok(), "a1", ""));
    refused(unsigned, "no Signature");
    // a signature no key of the IdP's made
    let sv = good.find("<ds:SignatureValue>").unwrap() + "<ds:SignatureValue>".len();
    let flip = if &good[sv..=sv] == "A" { "B" } else { "A" };
    refused(format!("{}{flip}{}", &good[..sv], &good[sv + 1..]), "no signing certificate");
    // an encrypted assertion, a failed status, a DOCTYPE
    refused(response_xml("<saml:EncryptedAssertion xmlns:saml=\"urn:oasis:names:tc:SAML:2.0:assertion\"/>"), "encrypted");
    refused(good.replace("status:Success", "status:Requester"), "Requester");
    refused(format!("<!DOCTYPE r [<!ENTITY x \"y\">]>{good}"), "DOCTYPE");
}
