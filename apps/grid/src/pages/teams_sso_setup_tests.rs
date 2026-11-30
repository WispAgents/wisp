//! The guided setup's pages: each step says what it must, and nothing turns on without a test.
#![allow(clippy::unwrap_used)]

use super::*;

fn s(step: u8) -> Setup {
    Setup {
        step,
        provider: "okta".into(),
        redirect_uri: "https://g.test/auth/sso%3Aacme/callback".into(),
        acs: "https://g.test/saml/acme/acs".into(),
        entity_id: "https://g.test/saml/acme".into(),
        sign_in: "https://g.test/sso/acme".into(),
        default_role: "member".into(),
        session_hours: 12,
        ..Setup::default()
    }
}

#[test]
fn each_step_says_what_it_must() {
    let one = setup("/teams/acme", &Setup { provider: String::new(), ..s(1) }, "tok");
    assert!(one.contains("Microsoft Entra ID") && one.contains("Any SAML 2.0 provider") && one.contains(r#"name="provider" value="okta""#));
    let two = setup("/teams/acme", &s(2), "tok");
    assert!(two.contains("In Okta") && two.contains("data-copy=\"https://g.test/auth/sso%3Aacme/callback\""), "the redirect URI to copy");
    assert!(two.contains("Next after a test sign-in") && !two.contains("step=3\">Next"), "no next before a test");
    assert!(two.contains("<b>Create App Integration</b>"), "the preset's words, marked up");
    // SAML: the ACS and entity ID, and the metadata fields
    let saml = setup("/teams/acme", &Setup { provider: "saml".into(), saml: true, ..s(2) }, "tok");
    assert!(saml.contains("https://g.test/saml/acme/acs") && saml.contains("metadataUrl") && !saml.contains("clientSecret"));
    // tested: the result, the role it gives, and the way on
    let tested = Setup {
        tested: true,
        connected: true,
        tested_as: Some(Tested { email: "ada@acme.com".into(), email_verified: true, groups: vec!["eng".into()] }),
        preview: Some("member".into()),
        ..s(2)
    };
    let two = setup("/teams/acme", &tested, "tok");
    assert!(two.contains("ada@acme.com") && two.contains("<code>eng</code>") && two.contains("step=3\">Next: who gets in"));
    let three = setup("/teams/acme", &Setup { step: 3, ..tested.clone() }, "tok");
    assert!(three.contains("comes in as <b>member</b>") && three.contains(r#"name="groupRoles""#));
    let four = setup("/teams/acme", &Setup { step: 4, required: true, ..tested.clone() }, "tok");
    assert!(four.contains(">Turn on<") && four.contains("owners always can") && four.contains("every 12 hours"));
    assert!(setup("/teams/acme", &Setup { step: 4, required: true, session_hours: 168, ..tested.clone() }, "tok").contains("every 7 days"));
    // steps 3 and 4 before a test: step 2
    assert!(setup("/teams/acme", &s(4), "tok").contains("Save and test sign-in"));
    // editing what's live says so
    assert!(setup("/teams/acme", &Setup { step: 4, live: true, ..tested }, "tok").contains("Save the changes"));
}

#[test]
fn the_status_leads_into_the_setup_and_out() {
    assert!(status("/teams/acme", "", false, false, "t").contains("sso?step=1\">Set up SSO"));
    assert!(status("/teams/acme", "", false, true, "t").contains("Continue the setup"));
    let live = status("/teams/acme", "<div>rows</div>", true, false, "t");
    assert!(live.contains("rows") && live.contains("/sso/off") && live.contains("step=2\">Edit"));
}
