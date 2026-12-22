#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;
use crate::clock::ManualClock;

#[derive(Default)]
struct FakeGroup {
    down: AtomicBool,
    added: Mutex<Vec<String>>,
}

#[async_trait]
impl Testers for FakeGroup {
    async fn add(&self, email: &str, _now: i64) -> std::result::Result<(), String> {
        if self.down.load(Ordering::SeqCst) {
            return Err("503".into());
        }
        self.added.lock().unwrap().push(email.to_owned());
        Ok(())
    }
}

#[derive(Default)]
struct FakeMail {
    down: AtomicBool,
    sent: Mutex<Vec<(String, String, String)>>,
}

#[async_trait]
impl Mailer for FakeMail {
    async fn send(&self, to: &str, subject: &str, text: &str, _now: i64) -> std::result::Result<(), String> {
        if self.down.load(Ordering::SeqCst) {
            return Err("Resend answered 500".into());
        }
        self.sent.lock().unwrap().push((to.to_owned(), subject.to_owned(), text.to_owned()));
        Ok(())
    }
}

const LINK: &str = "https://play.google.com/apps/testing/dev.trywisp.mobile";

fn access(per_hour: i64, mail: bool) -> (EarlyAccess, Arc<FakeGroup>, Arc<FakeMail>, Arc<ManualClock>) {
    let clock = ManualClock::new(1_000);
    let (g, m) = (Arc::new(FakeGroup::default()), Arc::new(FakeMail::default()));
    let mailer = mail.then(|| m.clone() as Arc<dyn Mailer>);
    let ea = EarlyAccess::new(Arc::new(Db::memory().unwrap()), clock.clone(), LINK.into(), g.clone(), mailer, per_hour);
    (ea, g, m, clock)
}

fn state(ea: &EarlyAccess, email: &str) -> (String, i64) {
    ea.rows().unwrap().into_iter().find(|r| r.0 == email).map(|r| (r.1, r.2)).unwrap()
}

#[tokio::test]
async fn an_address_is_added_and_emailed_the_link_once_however_often_it_asks() {
    let (ea, g, m, _) = access(30, true);
    assert_eq!(ea.request("ada@x.dev").await, Access::Added);
    assert_eq!(ea.request("ada@x.dev").await, Access::Added);
    // in the group once, one email, and it holds the link and the address it's for
    assert_eq!(*g.added.lock().unwrap(), ["ada@x.dev"]);
    let sent = m.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "ada@x.dev");
    assert!(sent[0].2.contains(LINK) && sent[0].2.contains("signed in to Google Play as ada@x.dev"));
    assert_eq!(state(&ea, "ada@x.dev"), ("sent".into(), 0));
}

#[tokio::test]
async fn by_hand_a_request_waits_with_no_email_until_the_operator_adds_it() {
    let (ea, g, m, _) = access(30, true);
    let ea = ea.by_hand(true);
    // asked: kept, no group, no email, no link (it wouldn't open for them yet)
    assert_eq!(ea.request("ada@x.dev").await, Access::Requested);
    assert_eq!(ea.sweep().await, 0);
    assert_eq!(state(&ea, "ada@x.dev"), ("pending".into(), 0));
    assert!(g.added.lock().unwrap().is_empty() && m.sent.lock().unwrap().is_empty());
    // the operator put it on the Play list: the link goes out now, once
    assert_eq!(ea.mark_added("Ada@X.dev ").await.unwrap(), "sent");
    assert_eq!(ea.mark_added("ada@x.dev").await.unwrap(), "sent");
    assert_eq!(m.sent.lock().unwrap().len(), 1);
    assert!(g.added.lock().unwrap().is_empty());
    // asking again after that answers added: the link works for them now
    assert_eq!(ea.request("ada@x.dev").await, Access::Added);
    // someone added by hand who never asked here is emailed too; a non-address is refused
    assert_eq!(ea.mark_added("bob@x.dev").await.unwrap(), "sent");
    assert!(ea.mark_added("not an address").await.is_err());
    assert_eq!(m.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn by_hand_past_the_hours_cap_the_sweep_sends_the_added_ones_later() {
    let (ea, _, m, clock) = access(1, true);
    let ea = ea.by_hand(true);
    ea.request("a@x.dev").await;
    ea.request("b@x.dev").await;
    assert_eq!(ea.mark_added("a@x.dev").await.unwrap(), "sent");
    assert_eq!(ea.mark_added("b@x.dev").await.unwrap(), "added");
    clock.advance(HOUR_MS);
    assert_eq!(ea.sweep().await, 1);
    assert_eq!(state(&ea, "b@x.dev"), ("sent".into(), 0));
    assert_eq!(m.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_group_people_join_themselves_is_in_the_answer_and_the_email_before_the_opt_in_link() {
    const JOIN: &str = "https://groups.google.com/g/wisp-android-testers";
    let (ea, g, m, _) = access(30, true);
    let ea = ea.joined_at(Some(JOIN.into()));
    assert_eq!(ea.request("ada@x.dev").await, Access::Added);
    assert_eq!(ea.first_link(), JOIN);
    let sent = m.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let text = &sent[0].2;
    // the group first, then the opt-in link
    let (j, l) = (text.find(JOIN).unwrap(), text.find(LINK).unwrap());
    assert!(j < l && text.contains("Join group"));
    // the fake group is the one given here; from_config puts SelfJoin there, which adds nobody
    assert_eq!(*g.added.lock().unwrap(), ["ada@x.dev"]);
}

#[tokio::test]
async fn from_config_with_a_join_url_needs_no_service_account() {
    let c: EarlyAccessConfig = serde_json::from_value(json!({
        "android": { "optInUrl": LINK, "group": "wisp-android-testers@googlegroups.com",
                     "joinUrl": "https://groups.google.com/g/wisp-android-testers" }
    }))
    .unwrap();
    let ea = EarlyAccess::from_config(Some(&c), &Env::new(), Arc::new(Db::memory().unwrap()), ManualClock::new(1)).unwrap().unwrap();
    assert_eq!(ea.first_link(), "https://groups.google.com/g/wisp-android-testers");
    // no mail set up: kept and added, nothing sent
    assert_eq!(ea.request("bob@x.dev").await, Access::Added);
    let bad: EarlyAccessConfig = serde_json::from_value(json!({
        "android": { "optInUrl": LINK, "group": "g@googlegroups.com", "joinUrl": "http://groups.google.com/g/x" }
    }))
    .unwrap();
    assert!(EarlyAccess::from_config(Some(&bad), &Env::new(), Arc::new(Db::memory().unwrap()), ManualClock::new(1)).is_err());
}

#[tokio::test]
async fn a_group_that_refuses_leaves_it_requested_and_the_sweep_finishes_it() {
    let (ea, g, m, _) = access(30, true);
    g.down.store(true, Ordering::SeqCst);
    assert_eq!(ea.request("bob@x.dev").await, Access::Requested);
    assert_eq!(state(&ea, "bob@x.dev"), ("pending".into(), 1));
    assert!(m.sent.lock().unwrap().is_empty());
    g.down.store(false, Ordering::SeqCst);
    assert_eq!(ea.sweep().await, 1);
    assert_eq!(state(&ea, "bob@x.dev"), ("sent".into(), 1));
    assert_eq!(m.sent.lock().unwrap().len(), 1);
    // nothing left to do
    assert_eq!(ea.sweep().await, 0);
}

#[tokio::test]
async fn a_row_that_keeps_failing_is_left_for_the_operator() {
    let (ea, g, _, _) = access(30, true);
    g.down.store(true, Ordering::SeqCst);
    ea.request("cyd@x.dev").await;
    for _ in 0..10 {
        ea.sweep().await;
    }
    assert_eq!(state(&ea, "cyd@x.dev"), ("pending".into(), MAX_ATTEMPTS));
    assert_eq!(ea.sweep().await, 0);
}

#[tokio::test]
async fn the_hours_cap_holds_emails_back_and_the_sweep_sends_them_an_hour_on() {
    let (ea, _, m, clock) = access(1, true);
    assert_eq!(ea.request("a@x.dev").await, Access::Added);
    // in the group (the link works for it now) but not emailed: the hour's one email went
    assert_eq!(ea.request("b@x.dev").await, Access::Added);
    assert_eq!(state(&ea, "b@x.dev"), ("added".into(), 0));
    assert_eq!(ea.sweep().await, 1);
    assert_eq!(m.sent.lock().unwrap().len(), 1);
    clock.advance(HOUR_MS);
    ea.sweep().await;
    assert_eq!(state(&ea, "b@x.dev"), ("sent".into(), 0));
}

#[tokio::test]
async fn an_email_that_fails_is_retried_and_without_mail_it_stays_added() {
    let (ea, _, m, _) = access(30, true);
    m.down.store(true, Ordering::SeqCst);
    assert_eq!(ea.request("dan@x.dev").await, Access::Added);
    assert_eq!(state(&ea, "dan@x.dev"), ("added".into(), 1));
    m.down.store(false, Ordering::SeqCst);
    ea.sweep().await;
    assert_eq!(state(&ea, "dan@x.dev"), ("sent".into(), 1));

    let (ea, _, _, _) = access(30, false);
    assert_eq!(ea.request("eve@x.dev").await, Access::Added);
    assert_eq!(state(&ea, "eve@x.dev"), ("added".into(), 0));
    // no mail set up: nothing to retry
    assert_eq!(ea.sweep().await, 0);
}

// ── the real clients, against a stand-in for Google and Resend ──

/// Answers each request with the next of `answers` (status, JSON) and keeps what it was sent (request line + body).
async fn stand_in(answers: Vec<(u16, Value)>) -> (String, Arc<Mutex<Vec<(String, String, String)>>>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    tokio::spawn(async move {
        for (status, body) in answers {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            let (head, rest) = loop {
                let n = s.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break (String::from_utf8_lossy(&buf[..i]).to_string(), buf[i + 4..].to_vec());
                }
            };
            let len: usize = head
                .lines()
                .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                .unwrap_or(0);
            let mut body_in = rest;
            while body_in.len() < len {
                let n = s.read(&mut chunk).await.unwrap();
                body_in.extend_from_slice(&chunk[..n]);
            }
            let auth = head.lines().find_map(|l| l.strip_prefix("authorization: ").map(str::to_owned)).unwrap_or_default();
            let line = head.lines().next().unwrap_or_default().to_owned();
            kept.lock().unwrap().push((line, auth, String::from_utf8_lossy(&body_in).to_string()));
            let out = body.to_string();
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}",
                out.len()
            );
            s.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    (url, seen)
}

fn service_account(token_uri: &str) -> String {
    use rsa::pkcs8::EncodePrivateKey as _;
    let key = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
    let pem = key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
    json!({ "project_id": "wisp-play", "client_email": "early@wisp-play.iam.gserviceaccount.com", "private_key": pem, "token_uri": token_uri }).to_string()
}

#[tokio::test]
async fn the_testers_group_is_looked_up_once_and_a_member_already_in_is_fine() {
    let (google, seen) = stand_in(vec![
        (200, json!({ "access_token": "ya29.t", "expires_in": 3600 })),
        (200, json!({ "name": "groups/03abc" })),
        (200, json!({ "done": true })),
        (409, json!({ "error": { "message": "Member already exists." } })),
        (403, json!({ "error": { "message": "Outside members aren't allowed." } })),
    ])
    .await;
    let env: Env = HashMap::from([("GRID_EARLY_ACCESS_SERVICE_ACCOUNT".to_owned(), service_account(&format!("{google}/token")))]);
    let a = AndroidAccessConfig {
        opt_in_url: LINK.into(),
        group: "android@trywisp.dev".into(),
        api: Some(google.clone()),
        ..Default::default()
    };
    let ci = CloudIdentity::from(&a, &env, reqwest::Client::new()).unwrap();
    ci.add("ada@x.dev", 1_000).await.unwrap();
    ci.add("ada@x.dev", 2_000).await.unwrap();
    let e = ci.add("bob@x.dev", 3_000).await.unwrap_err();
    assert_eq!(e, "adding a member answered 403: Outside members aren't allowed.");
    let seen = seen.lock().unwrap().clone();
    assert!(seen[0].0.starts_with("POST /token"));
    assert!(seen[1].0.starts_with("GET /v1/groups:lookup?groupKey.id=android%40trywisp.dev"));
    assert_eq!(seen[1].1, "Bearer ya29.t");
    assert!(seen[2].0.starts_with("POST /v1/groups/03abc/memberships"));
    let body: Value = serde_json::from_str(&seen[2].2).unwrap();
    assert_eq!(body, json!({ "preferredMemberKey": { "id": "ada@x.dev" }, "roles": [{ "name": "MEMBER" }] }));
    // the token and the group's name are kept: two more adds are two posts
    assert_eq!(seen.len(), 5);
}

#[tokio::test]
async fn resend_gets_the_address_the_subject_and_the_text() {
    let (api, seen) = stand_in(vec![(200, json!({ "id": "m1" })), (422, json!({}))]).await;
    let env: Env = HashMap::from([("GRID_EARLY_ACCESS_MAIL_KEY".to_owned(), "re_key".to_owned())]);
    let m = AccessMailConfig { provider: "resend".into(), from: "wisp <hello@trywisp.dev>".into(), api: Some(api), ..Default::default() };
    let mailer = mailer_of(&m, &env, reqwest::Client::new()).unwrap();
    mailer.send("ada@x.dev", "Subject", "Text", 0).await.unwrap();
    assert_eq!(mailer.send("ada@x.dev", "S", "T", 0).await.unwrap_err(), "Resend answered 422");
    let seen = seen.lock().unwrap().clone();
    assert!(seen[0].0.starts_with("POST /emails"));
    assert_eq!(seen[0].1, "Bearer re_key");
    let body: Value = serde_json::from_str(&seen[0].2).unwrap();
    assert_eq!(body, json!({ "from": "wisp <hello@trywisp.dev>", "to": ["ada@x.dev"], "subject": "Subject", "text": "Text" }));
}

#[test]
fn the_settings_say_what_is_missing() {
    let (db, clock) = (Arc::new(Db::memory().unwrap()), ManualClock::new(0));
    let none: Env = HashMap::new();
    // nothing, or no android: no early access, no error
    assert!(EarlyAccess::from_config(None, &none, db.clone(), clock.clone()).unwrap().is_none());
    assert!(EarlyAccess::from_config(Some(&EarlyAccessConfig::default()), &none, db.clone(), clock.clone()).unwrap().is_none());
    let android = |url: &str| EarlyAccessConfig {
        android: Some(AndroidAccessConfig { opt_in_url: url.into(), group: "android@trywisp.dev".into(), ..Default::default() }),
        ..Default::default()
    };
    let msg = |c: &EarlyAccessConfig, env: &Env| EarlyAccess::from_config(Some(c), env, db.clone(), clock.clone()).unwrap_err().to_string();
    assert!(msg(&android("http://x"), &none).contains("needs optInUrl"));
    assert!(msg(&android(LINK), &none).contains("earlyAccess.android: no service account"));
    let env: Env =
        HashMap::from([("GRID_EARLY_ACCESS_SERVICE_ACCOUNT".to_owned(), service_account("https://oauth2.googleapis.com/token"))]);
    assert!(EarlyAccess::from_config(Some(&android(LINK)), &env, db.clone(), clock.clone()).unwrap().is_some());
    let mut c = android(LINK);
    c.mail = Some(AccessMailConfig { provider: "pigeon".into(), from: "wisp <hello@trywisp.dev>".into(), ..Default::default() });
    assert!(msg(&c, &env).contains("no key"));
    let mut env2 = env.clone();
    env2.insert("GRID_EARLY_ACCESS_MAIL_KEY".into(), "k".into());
    assert!(msg(&c, &env2).contains("no provider called pigeon"));
    c.mail = Some(AccessMailConfig { provider: "ses".into(), from: "wisp <hello@trywisp.dev>".into(), ..Default::default() });
    assert!(msg(&c, &env2).contains("ses needs region and accessKeyId"));
}

#[test]
fn the_ses_message_is_plain_text_and_says_it_was_sent_by_a_machine() {
    let raw = raw_message("wisp <hello@trywisp.dev>", "ada@x.dev", "Your early access", "hi", 0);
    assert!(raw.starts_with("From: wisp <hello@trywisp.dev>\r\nTo: ada@x.dev\r\nSubject: Your early access\r\n"));
    assert!(raw.contains("Message-ID: <early-access.0@trywisp.dev>\r\n"));
    assert!(raw.contains("Auto-Submitted: auto-generated\r\n"));
    assert!(raw.ends_with("\r\n\r\naGk="));
}

#[test]
fn the_iphone_takes_only_a_testflight_public_link_and_its_email_says_testflight_then_the_link() {
    let db = || Arc::new(Db::memory().unwrap());
    let with = |url: &str| -> EarlyAccessConfig { serde_json::from_value(json!({ "ios": { "testflightUrl": url } })).unwrap() };
    let ok =
        EarlyAccess::ios_from_config(Some(&with("https://testflight.apple.com/join/AbC123xy")), &Env::new(), db(), ManualClock::new(1))
            .unwrap()
            .unwrap();
    assert_eq!((ok.phone, ok.first_link()), (Phone::Ios, "https://testflight.apple.com/join/AbC123xy"));
    for bad in [
        "http://testflight.apple.com/join/AbC1",
        "https://testflight.apple.com/join/",
        "https://evil.example/join/AbC1",
        "https://testflight.apple.com/join/a b",
    ] {
        assert!(EarlyAccess::ios_from_config(Some(&with(bad)), &Env::new(), db(), ManualClock::new(1)).is_err(), "{bad}");
    }
    // no ios: none, Android's alone stays as it was
    assert!(EarlyAccess::ios_from_config(Some(&EarlyAccessConfig::default()), &Env::new(), db(), ManualClock::new(1)).unwrap().is_none());
    let (subject, text) = ios_email_text("https://testflight.apple.com/join/AbC123xy");
    assert_eq!(subject, "Your wisp app for iPhone");
    let (tf, link) = (text.find("TestFlight app").unwrap(), text.find("https://testflight.apple.com/join/AbC123xy").unwrap());
    assert!(tf < link, "TestFlight comes first");
}

#[tokio::test]
async fn the_iphone_sweep_takes_in_the_waitlist_and_emails_each_the_testflight_link_within_the_hours_cap() {
    let tf = "https://testflight.apple.com/join/AbC123xy";
    let clock = ManualClock::new(1_000);
    let db = Arc::new(Db::memory().unwrap());
    db.with(|c| {
        c.execute_batch(
            "INSERT INTO app_waitlist VALUES ('ada@x.dev', 'phone-app', 'ios', 'site', 1);
             INSERT INTO app_waitlist VALUES ('bob@x.dev', 'phone-app', 'both', 'in-app', 2);
             INSERT INTO app_waitlist VALUES ('cyd@x.dev', 'phone-app', 'android', 'site', 3);",
        )
    })
    .unwrap();
    let m = Arc::new(FakeMail::default());
    let ea =
        EarlyAccess::new(db, clock.clone(), tf.into(), Arc::new(SelfJoin), Some(m.clone() as Arc<dyn Mailer>), 1).for_phone(Phone::Ios);
    // one an hour: Ada now, Bob in the next hour; Cyd asked for Android only
    assert_eq!(ea.sweep().await, 2);
    assert_eq!(m.sent.lock().unwrap().iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["ada@x.dev"]);
    clock.advance(3_600_001);
    ea.sweep().await;
    let sent = m.sent.lock().unwrap().clone();
    assert_eq!(sent.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["ada@x.dev", "bob@x.dev"]);
    assert!(sent.iter().all(|s| s.1 == "Your wisp app for iPhone" && s.2.contains(tf)));
    // never twice
    clock.advance(3_600_001);
    assert_eq!(ea.sweep().await, 0);
    assert_eq!(m.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn the_android_sweep_takes_in_waitlist_addresses_without_a_row_and_emails_each_once() {
    let (ea, g, m, _) = access(30, true);
    // Ada's request went through; Bob's and Cyd's were cut off after the list, and Dee asked for the iPhone only
    ea.request("ada@x.dev").await;
    ea.db
        .with(|c| {
            c.execute_batch(
                "INSERT INTO app_waitlist VALUES ('ada@x.dev', 'phone-app', 'both', 'site', 1);
                 INSERT INTO app_waitlist VALUES ('bob@x.dev', 'phone-app', 'both', 'site', 2);
                 INSERT INTO app_waitlist VALUES ('cyd@x.dev', 'phone-app', 'android', 'in-app', 3);
                 INSERT INTO app_waitlist VALUES ('dee@x.dev', 'phone-app', 'ios', 'site', 4);",
            )
        })
        .unwrap();
    assert_eq!(ea.sweep().await, 2);
    assert_eq!(*g.added.lock().unwrap(), ["ada@x.dev", "bob@x.dev", "cyd@x.dev"]);
    let sent = m.sent.lock().unwrap().clone();
    assert_eq!(sent.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["ada@x.dev", "bob@x.dev", "cyd@x.dev"]);
    assert!(sent.iter().all(|s| s.1 == "Your wisp app for Android" && s.2.contains(LINK)));
    // never twice
    assert_eq!(ea.sweep().await, 0);
    assert_eq!(m.sent.lock().unwrap().len(), 3);
}
