//! A crew member tagged in a new task's prompt (`fix it with @Bo`) joins its team (v1 sessions.js `asDelegates`, F-comp-16):
//! the lead can hand them their part. Not twice when picked on the team already, and never on a crew job (wisp.crew
//! builds that team) or a subagent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{open, rig};
use serde_json::{Value, json};
use wisp_runtime_api::commands::StartArgs;

fn crew_of(team: &Value) -> Vec<String> {
    team.as_array().map(|t| t.iter().filter_map(|m| m["crew"].as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crew_member_tagged_in_the_prompt_joins_the_new_tasks_team() {
    let r = rig().await;
    let prompt = "gate tag-a fix the login with @[Bo](crew:bo0001) and @[Cy Lee](crew:cy0001)".to_owned();
    let id =
        r.rt.create(StartArgs {
            prompt,
            cwd: Some(common::tmp()),
            team: Some(json!([{ "crew": "bo0001", "name": "Bo", "agent": "fake" }])),
            ..StartArgs::default()
        })
        .await
        .unwrap()
        .id;
    let team = r.rt.get(id.as_str()).await.unwrap().ext_of("wisp.runtime")["subagents"].clone();
    assert_eq!(crew_of(&team), ["bo0001", "cy0001"], "Bo once, Cy added: {team}");
    let cy = &team.as_array().unwrap()[1];
    assert_eq!((cy["name"].as_str(), cy["label"].as_str()), (Some("cy-lee"), Some("Cy Lee")));
    assert!(cy["use"].as_str().unwrap_or_default().contains("tagged them"), "{cy}");
    open("tag-a");

    // a crew job's team is wisp.crew's: the runtime adds no one
    let mut ext = std::collections::BTreeMap::new();
    ext.insert("wisp.crew".to_owned(), json!({ "id": "ada001", "job": "task" }));
    let job =
        r.rt.create(StartArgs {
            prompt: "gate tag-b look with @[Bo](crew:bo0001)".into(),
            cwd: Some(common::tmp()),
            ext,
            ..StartArgs::default()
        })
        .await
        .unwrap()
        .id;
    let team = r.rt.get(job.as_str()).await.unwrap().ext_of("wisp.runtime")["subagents"].clone();
    assert!(crew_of(&team).is_empty(), "{team}");
    open("tag-b");
}
