//! SAML 2.0 for a team's own sign-in (ADR-0154): the service-provider side only, in pure Rust over `quick-xml`.
//!
//! - `xml.rs`: a strict XML tree (no DTD, no entities but XML's own, bounded size and depth);
//! - `c14n.rs`: exclusive canonicalization 1.0;
//! - `dsig.rs`: XML-DSig verification in the profile identity providers sign with (RSA-SHA256/512, enveloped);
//! - `sp.rs`: the identity provider's metadata, the `AuthnRequest`, and the `Response` checked into an identity.
pub mod c14n;
pub mod dsig;
pub mod sp;
pub mod xml;
