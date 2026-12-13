#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

fn v(name: &str, value: &str) -> Vec<(String, String)> {
    vec![(name.to_owned(), value.to_owned())]
}

#[test]
fn a_name_is_an_env_var_that_shapes_nothing() {
    for ok in ["VERCEL_TOKEN", "STRIPE_API_KEY", "_X", "A1"] {
        assert!(name_ok(ok).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "vercel",
        "1X",
        "A-B",
        "A B",
        "PATH",
        "HOME",
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
        "WISP_TOKEN",
        "NODE_OPTIONS",
        "OP_SERVICE_ACCOUNT_TOKEN",
    ] {
        assert!(name_ok(bad).is_err(), "{bad}");
    }
    assert!(name_ok(&"A".repeat(65)).is_err());
}

#[test]
fn a_value_must_be_long_enough_to_hide() {
    assert!(value_ok("1234567").is_err());
    assert!(value_ok("12345678").is_ok());
    assert!(value_ok(&"x".repeat(MAX_LEN + 1)).is_err());
}

#[test]
fn a_reference_names_a_vault_an_item_and_a_field() {
    assert_eq!(reference_scheme("op://Work/Vercel/credential"), Some("op"));
    assert_eq!(reference_scheme("op://Work/Sentry CI/section/token"), Some("op"));
    for not in [
        "sk-live-123",
        "https://example.com",
        "op://Work/Vercel",
        "op://Work//x",
        " op://a/b/c",
        "op://a/b/c\n",
        "OP://a/b/c",
        "op://a/b/c/d/e",
    ] {
        assert_eq!(reference_scheme(not), None, "{not}");
    }
}

#[test]
fn request_keys_round_trip() {
    let k = request_key("t-1:2", "VERCEL_TOKEN");
    assert_eq!(parse_request_key(&k), Some(("t-1:2", "VERCEL_TOKEN")));
    assert_eq!(parse_request_key("token:1password"), None);
}

#[test]
fn hide_masks_the_value_as_written_and_as_json_escapes_it() {
    assert_eq!(hide("token is vcp_fake_value_0123", &v("VERCEL_TOKEN", "vcp_fake_value_0123")).unwrap(), "token is [secret VERCEL_TOKEN]");
    let tricky = "pa\"ss\\word\nline2";
    let line = serde_json::json!({ "text": format!("got {tricky} ok") }).to_string();
    let out = hide(&line, &v("PW", tricky)).unwrap();
    assert!(!out.contains("pa\\\"ss"), "{out}");
    assert!(out.contains("[secret PW]"), "{out}");
    assert_eq!(hide("nothing here", &v("A", "abcdefgh")), None);
    // a value too short to hide is left (it was refused when given)
    assert_eq!(hide("abc", &v("A", "abc")), None);
}

#[test]
fn hide_leaves_no_value_in_any_line_that_holds_it() {
    // every placement of the value in a line, raw or JSON-escaped, at every offset: the value is gone after
    let values = ["vcp_fake_value_0123", "with space and \"quotes\"", "üñî©ødé-secret", "line1\nline2-secret"];
    for value in values {
        let quoted = serde_json::to_string(value).unwrap();
        let forms = [value.to_owned(), quoted[1..quoted.len() - 1].to_owned()];
        for form in &forms {
            for pre in ["", "x", "{\"a\":\"", "a\\n"] {
                for post in ["", "y", "\"}", " tail"] {
                    let line = format!("{pre}{form}{post}");
                    let out = hide(&line, &v("K", value)).unwrap_or(line.clone());
                    assert!(!out.contains(form.as_str()), "{line:?} → {out:?}");
                }
            }
        }
    }
}

#[test]
fn ops_json_becomes_labels_and_references_and_its_values_are_dropped() {
    let item = r#"{"id":"i1","title":"Vercel","fields":[
        {"id":"credential","label":"credential","type":"CONCEALED","value":"vcp_secret_9","reference":"op://Work/Vercel/credential"},
        {"id":"notes","label":"notes","type":"STRING","value":"","reference":"op://Work/Vercel/notes"},
        {"id":"username","label":"username","type":"STRING","value":"bot","reference":"op://Work/Vercel/username"}]}"#;
    let f = fields(item);
    assert_eq!(f.len(), 2, "the empty field isn't offered");
    assert!(f[0].concealed && !f[1].concealed);
    assert!(!serde_json::to_string(&f).unwrap().contains("vcp_secret_9"), "no value is kept");
    let i = items(
        r#"[{"id":"b","title":"beta","vault":{"name":"Work"}},{"id":"a","title":"Alpha","category":"LOGIN","vault":{"name":"Work"}}]"#,
    );
    assert_eq!(i.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Alpha", "beta"]);
    assert_eq!(vaults(r#"[{"id":"v","name":"Work"}]"#), vec![Vault { id: "v".into(), name: "Work".into() }]);
    assert_eq!(whoami(r#"{"url":"https://my.1password.com","user_type":"SERVICE_ACCOUNT"}"#), ("my.1password.com".into(), true));
    assert_eq!(vaults("not json"), vec![]);
}

#[test]
fn ops_errors_read_as_a_state_and_words() {
    assert_eq!(op_error("[ERROR] 2026/12/06 12:00:00 account is not signed in\n"), ("locked", "account is not signed in".into()));
    let (s, m) = op_error("[ERROR] 2026/12/06 12:00:00 Unauthorized: The service account token is invalid");
    assert_eq!(s, "failing");
    assert!(m.starts_with("Unauthorized"), "{m}");
    assert_eq!(op_error("").0, "failing");
}

#[test]
fn the_tool_and_its_answers_match_the_golden() {
    let answers = serde_json::json!({
        "tool": tool_def(),
        "provided": tool_answer("provided", "VERCEL_TOKEN", "/home/u/.wisp/secrets/requests/t1/VERCEL_TOKEN"),
        "declined": tool_answer("declined", "VERCEL_TOKEN", ""),
        "gone": tool_answer("gone", "VERCEL_TOKEN", ""),
        "badName": name_ok("PATH").unwrap_err(),
    });
    wisp_testkit::assert_golden_at(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/goldens"), "tool", &answers);
}

#[test]
fn a_person_names_a_secret_and_wisp_keeps_the_rest() {
    for mine in ["LINEAR_API_KEY", "stripe-test", "a", "X1"] {
        assert!(user_name(mine), "{mine}");
    }
    for wisps in ["", "connector:linear:oauth", "machines.33dbfa", "secrets/token:1password", "A B", "é", &"A".repeat(65)] {
        assert!(!user_name(wisps), "{wisps}");
    }
}
