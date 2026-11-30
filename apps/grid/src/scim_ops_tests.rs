//! SCIM requests as Okta and Microsoft Entra send them.
#![allow(clippy::unwrap_used)]

use serde_json::json;

use super::*;

#[test]
fn filters_are_attribute_eq_value_in_any_case() {
    assert_eq!(filter("userName eq \"ada@acme.com\"").unwrap(), Some(Filter { attr: "userName".into(), value: "ada@acme.com".into() }));
    assert_eq!(filter("username EQ \"a\"").unwrap().unwrap().attr, "userName");
    assert_eq!(filter("externalId eq \"0a1b\"").unwrap().unwrap().attr, "externalId");
    assert_eq!(filter("displayName eq \"wisp-admins\"").unwrap().unwrap().value, "wisp-admins");
    assert_eq!(filter("").unwrap(), None);
    assert!(filter("userName sw \"a\"").is_err());
    assert!(filter("title eq \"x\"").is_err());
    assert!(filter("userName eq a").is_err(), "a value is quoted");
}

#[test]
fn a_users_fields_from_a_full_user() {
    let u = UserFields::of(
        json!({
            "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
            "userName": "Ada@Acme.com", "externalId": "00u1", "name": { "formatted": "Ada L" },
            "emails": [{ "value": "ada@home.org", "type": "home" }, { "value": "Ada@Acme.com", "type": "work", "primary": true }],
            "active": true
        })
        .as_object()
        .unwrap(),
    );
    assert_eq!(u.user_name.as_deref(), Some("Ada@Acme.com"));
    assert_eq!(u.email.as_deref(), Some("ada@acme.com"), "the primary address, lower-cased");
    assert_eq!(u.display_name.as_deref(), Some("Ada L"));
    assert_eq!(u.active, Some(true));
}

#[test]
fn entra_and_okta_deactivations_both_read_as_inactive() {
    // Entra: a path, the value a string, the op capitalised
    let entra = ops(&json!({ "schemas": ["urn:ietf:params:scim:api:messages:2.0:PatchOp"], "Operations": [{ "op": "Replace", "path": "active", "value": "False" }] })).unwrap();
    assert_eq!(UserFields::patch(&entra).active, Some(false));
    // Okta: no path, an object of fields
    let okta = ops(&json!({ "Operations": [{ "op": "replace", "value": { "active": false } }] })).unwrap();
    assert_eq!(UserFields::patch(&okta).active, Some(false));
    // Entra renaming someone's address
    let mail =
        ops(&json!({ "Operations": [{ "op": "Replace", "path": "emails[type eq \"work\"].value", "value": "New@Acme.com" }] })).unwrap();
    assert_eq!(UserFields::patch(&mail).email.as_deref(), Some("new@acme.com"));
    assert!(ops(&json!({ "Operations": [{ "op": "move" }] })).is_err());
    assert!(ops(&json!({})).is_err());
}

#[test]
fn group_patches_add_remove_and_set_members() {
    let add = ops(&json!({ "Operations": [{ "op": "add", "path": "members", "value": [{ "value": "u1" }, { "value": "u2" }] }] })).unwrap();
    assert_eq!(GroupChange::of(&add).add, ["u1", "u2"]);
    // Entra removes one by path
    let rm = ops(&json!({ "Operations": [{ "op": "Remove", "path": "members[value eq \"u2\"]" }] })).unwrap();
    assert_eq!(GroupChange::of(&rm).remove, ["u2"]);
    // Okta removes with a value list
    let rm2 = ops(&json!({ "Operations": [{ "op": "remove", "path": "members", "value": [{ "value": "u1" }] }] })).unwrap();
    assert_eq!(GroupChange::of(&rm2).remove, ["u1"]);
    // remove all, replace all, rename
    let all = ops(&json!({ "Operations": [{ "op": "remove", "path": "members" }] })).unwrap();
    assert_eq!(GroupChange::of(&all).set, Some(vec![]));
    let set =
        ops(&json!({ "Operations": [{ "op": "replace", "value": { "displayName": "eng", "members": [{ "value": "u3" }] } }] })).unwrap();
    let g = GroupChange::of(&set);
    assert_eq!((g.display_name.as_deref(), g.set), (Some("eng"), Some(vec!["u3".to_owned()])));
}
