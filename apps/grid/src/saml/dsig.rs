//! XML-DSig verification for SAML (ADR-0154), the strict profile identity providers sign with: an enveloped signature
//! that is a child of the element it signs, one `Reference` to that element's `ID`, exclusive canonicalization, RSA with
//! SHA-256 or SHA-512. Anything else (SHA-1, other transforms, other key types, a reference elsewhere) is refused.
//!
//! Against signature wrapping, the caller names the element it will read (`signed`); this checks the signature that is
//! that element's own child references that same element, and that its `ID` is the only one of its value in the
//! document. The keys are the identity provider's from its metadata: a certificate inside the message is ignored.
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rsa::RsaPublicKey;
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier as _;
use sha2::{Digest, Sha256, Sha512};

use super::c14n::{Opts, canonicalize};
use super::xml::{Element, Scope};
use crate::error::{Result, bad};

pub const DS: &str = "http://www.w3.org/2000/09/xmldsig#";
const EXC_C14N: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
const ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
const RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const RSA_SHA512: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512";
const SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
const SHA512: &str = "http://www.w3.org/2001/04/xmlenc#sha512";

fn refuse(why: &str) -> crate::GridError {
    bad(format!("The identity provider's signature isn't valid: {why}."), 403)
}

/// Every `ID` attribute's value in `e`'s subtree.
pub fn ids(e: &Element, out: &mut Vec<String>) {
    if let Some(id) = e.attr("ID") {
        out.push(id.to_owned());
    }
    for k in e.elements() {
        ids(k, out);
    }
}

/// An `InclusiveNamespaces PrefixList` under a transform or canonicalization method.
fn prefixes(m: &Element) -> Vec<String> {
    m.elements()
        .find(|k| k.local() == "InclusiveNamespaces")
        .and_then(|k| k.attr("PrefixList"))
        .map(|l| l.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn one<'a>(mut it: impl Iterator<Item = &'a Element>, what: &str) -> Result<&'a Element> {
    let first = it.next().ok_or_else(|| refuse(&format!("no {what}")))?;
    if it.next().is_some() {
        return Err(refuse(&format!("more than one {what}")));
    }
    Ok(first)
}

/// The public keys of `certs` (base64 DER X.509, as metadata has them).
pub fn keys(certs: &[String]) -> Result<Vec<RsaPublicKey>> {
    use rsa::pkcs8::DecodePublicKey as _;
    use x509_cert::der::{Decode as _, Encode as _};
    let mut out = Vec::new();
    for c in certs {
        let raw: String = c.chars().filter(|c| !c.is_whitespace()).collect();
        let der = STANDARD.decode(raw).map_err(|_| bad("A signing certificate in the metadata isn't base64.", 400))?;
        let cert = x509_cert::Certificate::from_der(&der).map_err(|_| bad("A signing certificate in the metadata isn't X.509.", 400))?;
        let spki = cert.tbs_certificate.subject_public_key_info.to_der().map_err(|_| bad("A certificate's key can't be read.", 400))?;
        let key =
            RsaPublicKey::from_public_key_der(&spki).map_err(|_| bad("A signing certificate's key isn't RSA (only RSA is taken).", 400))?;
        out.push(key);
    }
    if out.is_empty() {
        return Err(bad("The metadata has no signing certificate.", 400));
    }
    Ok(out)
}

/// Whether `signed` (with `scope`, the declarations above it, and `all_ids`, every `ID` in the document) carries a
/// valid signature of itself by one of `keys`. Its `Signature` child is the one verified.
pub fn verify(signed: &Element, scope: &Scope, all_ids: &[String], keys: &[RsaPublicKey]) -> Result<()> {
    let id = signed.attr("ID").filter(|i| !i.is_empty()).ok_or_else(|| refuse("the signed element has no ID"))?;
    if all_ids.iter().filter(|i| *i == id).count() != 1 {
        return Err(refuse("its ID isn't unique"));
    }
    let sig = one(signed.kids(scope, DS, "Signature"), "Signature")?;
    let in_sig = scope.with(signed);
    let si = one(sig.kids(&in_sig, DS, "SignedInfo"), "SignedInfo")?;
    let in_si = in_sig.with(sig);
    let cm = one(si.kids(&in_si, DS, "CanonicalizationMethod"), "CanonicalizationMethod")?;
    if cm.attr("Algorithm") != Some(EXC_C14N) {
        return Err(refuse("SignedInfo isn't canonicalized with exclusive c14n"));
    }
    let sm = one(si.kids(&in_si, DS, "SignatureMethod"), "SignatureMethod")?.attr("Algorithm").unwrap_or_default();
    let r = one(si.kids(&in_si, DS, "Reference"), "Reference")?;
    if r.attr("URI") != Some(&format!("#{id}")) {
        return Err(refuse("it doesn't reference the element it's in"));
    }
    let in_ref = in_si.with(si);
    let mut inclusive = Vec::new();
    let mut c14n = false;
    if let Some(ts) = r.kids(&in_ref, DS, "Transforms").next() {
        for t in ts.kids(&in_ref.with(r), DS, "Transform") {
            match t.attr("Algorithm") {
                Some(ENVELOPED) => {}
                Some(EXC_C14N) => {
                    c14n = true;
                    inclusive = prefixes(t);
                }
                _ => return Err(refuse("it uses a transform wisp doesn't take")),
            }
        }
    }
    if !c14n {
        return Err(refuse("its reference isn't canonicalized with exclusive c14n"));
    }
    let dm = one(r.kids(&in_ref, DS, "DigestMethod"), "DigestMethod")?.attr("Algorithm").unwrap_or_default();
    let want = STANDARD
        .decode(one(r.kids(&in_ref, DS, "DigestValue"), "DigestValue")?.text().split_whitespace().collect::<String>())
        .map_err(|_| refuse("its digest isn't base64"))?;
    let body = canonicalize(signed, scope, Opts { skip: Some(sig), inclusive: &inclusive });
    let have: Vec<u8> = match dm {
        SHA256 => Sha256::digest(body.as_bytes()).to_vec(),
        SHA512 => Sha512::digest(body.as_bytes()).to_vec(),
        _ => return Err(refuse("its digest is SHA-1 or unknown (SHA-256 or SHA-512 only)")),
    };
    if !crate::secrets::safe_equal(&crate::secrets::hex(&have), &crate::secrets::hex(&want)) {
        return Err(refuse("the signed content was changed"));
    }
    let signed_info = canonicalize(si, &in_si, Opts { skip: None, inclusive: &prefixes(cm) });
    let sv = STANDARD
        .decode(one(sig.kids(&in_si, DS, "SignatureValue"), "SignatureValue")?.text().split_whitespace().collect::<String>())
        .map_err(|_| refuse("its signature isn't base64"))?;
    let s = Signature::try_from(sv.as_slice()).map_err(|_| refuse("its signature can't be read"))?;
    let ok = keys.iter().any(|k| match sm {
        RSA_SHA256 => VerifyingKey::<Sha256>::new(k.clone()).verify(signed_info.as_bytes(), &s).is_ok(),
        RSA_SHA512 => VerifyingKey::<Sha512>::new(k.clone()).verify(signed_info.as_bytes(), &s).is_ok(),
        _ => false,
    });
    if !matches!(sm, RSA_SHA256 | RSA_SHA512) {
        return Err(refuse("it's signed with SHA-1 or an unknown method (RSA-SHA256 or RSA-SHA512 only)"));
    }
    if !ok {
        return Err(refuse("no signing certificate of the identity provider verifies it"));
    }
    Ok(())
}
