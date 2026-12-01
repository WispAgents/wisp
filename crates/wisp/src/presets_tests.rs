use std::collections::BTreeMap;

use super::*;

/// Every preset's answers at their defaults (an agent question at its default too).
fn defaults(p: &Preset) -> BTreeMap<String, String> {
    let mut v = BTreeMap::from([(PROJECT.to_owned(), quoted("my repo")), (SLUG.to_owned(), slug("my repo"))]);
    for q in &p.questions {
        let a = Preset::default_answer(q).unwrap_or_else(|| panic!("{}: {} has no default", p.name, q.id));
        v.extend(Preset::take(q, &a).unwrap_or_else(|e| panic!("{e}")));
    }
    v
}

#[test]
fn every_preset_file_parses_and_names_are_unique() {
    assert_eq!(all().len(), FILES.len(), "a preset file didn't parse: {:?}", FILES.iter().map(|t| parse(t).err()).collect::<Vec<_>>());
    let mut names: Vec<String> = all().into_iter().map(|p| p.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), FILES.len());
    assert!(names.iter().all(|n| agent_id_ok(n) && !n.contains('.')), "{names:?}");
}

#[test]
fn every_preset_renders_at_its_defaults_into_one_yaml_mapping() {
    for p in all() {
        let text = p.render(&defaults(&p)).unwrap_or_else(|e| panic!("{e}"));
        assert!(!text.contains("<<"), "{}: {text}", p.name);
        let doc = formula::documents(&text, formula::Format::Yaml).unwrap_or_else(|e| panic!("{}: {e}\n{text}", p.name));
        let map = doc.first().and_then(serde_json::Value::as_object).unwrap_or_else(|| panic!("{}: not a mapping", p.name));
        assert_eq!(map.get("wisp"), Some(&serde_json::json!(1)), "{}", p.name);
        assert!(p.next_lines(&defaults(&p)).iter().all(|l| !l.contains("<<")), "{}", p.name);
    }
}

#[test]
fn needs_name_real_questions_and_every_secret_is_referenced() {
    for p in all() {
        for id in p.agent_needs() {
            assert_eq!(p.question(id).map(|q| &q.kind), Some(&Kind::Agent), "{}: needs agent:{id}", p.name);
        }
        assert!(p.needs.iter().all(|n| n == "gh" || n.starts_with("agent:")), "{}: {:?}", p.name, p.needs);
        for s in p.secrets.keys() {
            assert!(p.template.contains(&format!("${{secret:{s}}}")), "{}: {s} isn't in its template", p.name);
        }
        for q in &p.questions {
            assert!(q.kind != Kind::Choice || !q.choices.is_empty(), "{}: {} has no choices", p.name, q.id);
        }
    }
}

/// Resource names are each preset's own, so two presets applied to one repo never declare the same address.
#[test]
fn two_presets_never_declare_the_same_resource() {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for p in all() {
        let text = p.render(&defaults(&p)).unwrap_or_default();
        let doc = formula::documents(&text, formula::Format::Yaml).unwrap_or_default();
        let Some(map) = doc.first().and_then(serde_json::Value::as_object) else { continue };
        for (kind, items) in map.iter().filter(|(k, _)| *k != "wisp") {
            for name in items.as_object().into_iter().flat_map(|o| o.keys()) {
                if let Some(other) = seen.insert(format!("{kind}.{name}"), p.name.clone()) {
                    panic!("{kind}.{name} is in both {other} and {}", p.name);
                }
                // one wisp, many repos: a repo's resources carry its slug (Slack is the one bot of the whole wisp)
                assert!(name.starts_with("my-repo-") || kind == "channels" || kind == "notifications", "{}: {kind}.{name}", p.name);
            }
        }
    }
}

#[test]
fn a_text_answer_is_quoted_so_it_cannot_break_the_yaml() {
    let p = find("issue-to-pr").unwrap_or_else(|| panic!("no issue-to-pr"));
    let q = p.question("label").cloned().unwrap_or_else(|| panic!("no label"));
    let mut v = defaults(&p);
    v.extend(Preset::take(&q, "needs: agent # \"now\"").unwrap_or_default());
    let text = p.render(&v).unwrap_or_default();
    let doc = formula::documents(&text, formula::Format::Yaml).unwrap_or_default();
    assert_eq!(doc[0]["triggers"]["my-repo-build-labelled-issues"]["label"], "needs: agent # \"now\"");
    assert!(Preset::take(&q, "  ").is_err(), "an empty text answer is refused");
}

#[test]
fn a_choice_takes_its_number_or_value_and_fills_its_sets() {
    let p = find("pr-review").unwrap_or_else(|| panic!("no pr-review"));
    let q = p.question("which").cloned().unwrap_or_else(|| panic!("no which"));
    let by_no = Preset::take(&q, "2").unwrap_or_default();
    assert_eq!(by_no, Preset::take(&q, "pr.opened").unwrap_or_default());
    assert!(by_no.contains(&("match".to_owned(), "{}".to_owned())), "{by_no:?}");
    assert!(Preset::take(&q, "3").is_err() && Preset::take(&q, "0").is_err() && Preset::take(&q, "nope").is_err());
}

#[test]
fn an_agent_answer_is_an_id_never_yaml() {
    let p = find("pr-review").unwrap_or_else(|| panic!("no pr-review"));
    let q = p.question("agent").cloned().unwrap_or_else(|| panic!("no agent"));
    assert!(Preset::take(&q, "opencode").is_ok());
    assert!(Preset::take(&q, "codex, mode: auto").is_err());
}

#[test]
fn a_placeholder_nothing_fills_is_an_error_never_left_in() {
    let p = find("ci-fixer").unwrap_or_else(|| panic!("no ci-fixer"));
    let mut v = defaults(&p);
    v.remove("rate");
    assert!(p.render(&v).unwrap_err().contains("<<rate>>"));
}

#[test]
fn key_value_words_are_answers_and_the_rest_stay_words() {
    let w = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let (sets, rest) = split_sets(&w(&["issue-to-pr", "label=bug fix", "agent=codex", "=x"]));
    assert_eq!(sets.get("label").map(String::as_str), Some("bug fix"));
    assert_eq!(sets.get("agent").map(String::as_str), Some("codex"));
    assert_eq!(rest, w(&["issue-to-pr", "=x"]));
}

#[test]
fn a_slug_is_a_resource_name_prefix_whatever_the_project_is_called() {
    assert_eq!(slug("My Repo"), "my-repo");
    assert_eq!(slug("api_v2.service"), "api-v2-service");
    assert_eq!(slug("--x--"), "x");
    assert_eq!(slug("日本"), "repo");
}

/// Any pick renders, not only the defaults: a choice that fills `<<then>>` and a sibling that doesn't failed at the end
/// of the wizard, after the sign-ins.
#[test]
fn every_choice_of_every_question_renders_into_yaml() {
    for p in all() {
        for q in p.questions.iter().filter(|q| q.kind == Kind::Choice) {
            for n in 1..=q.choices.len() {
                let mut v = defaults(&p);
                v.extend(Preset::take(q, &n.to_string()).unwrap_or_default());
                let text = p.render(&v).unwrap_or_else(|e| panic!("{} {}={n}: {e}", p.name, q.id));
                formula::documents(&text, formula::Format::Yaml).unwrap_or_else(|e| panic!("{} {}={n}: {e}\n{text}", p.name, q.id));
            }
        }
    }
}

/// A webhook step makes the URL of a trigger its own template declares, as a webhook, signed by a secret it asks for.
#[test]
fn a_hook_step_names_a_signed_webhook_trigger_of_its_own_template() {
    let mut n = 0;
    for p in all() {
        let v = defaults(&p);
        let doc = formula::documents(&p.render(&v).unwrap_or_default(), formula::Format::Yaml).unwrap_or_default();
        for s in p.before.iter().filter(|s| !s.hook.is_empty()) {
            let name = p.fill(&s.hook, &v);
            let t = &doc[0]["triggers"][name.as_str()];
            assert_eq!(t["on"], "webhook", "{}: {name}", p.name);
            assert!(!t["header"].as_str().unwrap_or_default().is_empty(), "{}: {name} is signed", p.name);
            assert!(s.say.contains("{url}"), "{}: the step shows its URL", p.name);
            assert_eq!(p.settings.get("automations.webhookTriggers"), Some(&serde_json::json!(true)), "{}", p.name);
            n += 1;
        }
    }
    assert_eq!(n, 2, "linear-issues and sentry-alerts");
}
