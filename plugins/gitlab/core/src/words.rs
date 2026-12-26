//! What a refusal of GitLab's means, for the user and the agent. Never a token in it.

use serde_json::Value;

use crate::hosts::Site;

/// GitLab's own words in an error's body: `message` or `error`, a string, a list or one list per field.
pub fn said(body: &[u8]) -> String {
    fn flat(v: &Value) -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().map(flat).collect::<Vec<_>>().join("; "),
            Value::Object(o) => o.iter().map(|(k, v)| format!("{k} {}", flat(v))).collect::<Vec<_>>().join("; "),
            _ => String::new(),
        }
    }
    let j: Value = serde_json::from_slice(body).unwrap_or_default();
    let words = ["message", "error_description", "error"].iter().map(|k| flat(&j[*k])).find(|s| !s.is_empty()).unwrap_or_default();
    words.chars().take(300).collect()
}

/// Neither glab nor a saved token signs in to `site`.
pub fn sign_in(site: &Site) -> String {
    let host = &site.host;
    let glab = if site.sub().is_empty() { format!("run `glab auth login --hostname {host}`, or ") } else { String::new() };
    format!("wisp isn't signed in to {host}: {glab}save an access token with the `api` scope as {} in Settings → Secrets.", site.secret())
}

/// GitLab answered `status` to something asked of `project`.
pub fn refused(site: &Site, project: &str, status: u16, body: &[u8], by_token: bool) -> String {
    let (host, words) = (&site.host, said(body));
    match status {
        401 if by_token => format!("{host} didn't take the token saved as {}: it's wrong, expired or revoked.", site.secret()),
        401 => sign_in(site),
        403 if String::from_utf8_lossy(body).contains("insufficient_scope") => {
            format!("The access to {host} is too narrow: it needs the `api` scope.")
        }
        403 => format!("{host} refused: this account may not do that in {project}."),
        404 => format!("{project} on {host}: not found, or this account can't see it."),
        429 => format!("{host} asks to slow down: too many requests."),
        500.. => format!("{host} isn't answering right now ({status})."),
        _ if words.is_empty() => format!("{host} answered {status}."),
        _ => words,
    }
}

/// Why merge request `n` doesn't merge, by its `detailed_merge_status`.
pub fn held(n: u64, status: &str, base: &str) -> Option<String> {
    let why = match status {
        "ci_must_pass" | "security_policy_pipeline_check" => "its pipeline has to pass first",
        "ci_still_running" => "its pipeline is still running",
        "not_approved" => "it needs an approval",
        "requested_changes" => "a reviewer asked for changes",
        "discussions_not_resolved" => "its threads have to be resolved first",
        "need_rebase" => return Some(format!("!{n} can't merge yet: it has to be rebased on {base} first.")),
        "conflict" => return Some(format!("!{n} can't merge: it conflicts with {base}.")),
        "draft_status" => "it's still a draft",
        "merge_request_blocked" => "another merge request has to go first",
        "status_checks_must_pass" => "its external status checks have to pass first",
        "security_policy_violations" => "a security policy holds it",
        "jira_association_missing" => "its title or description has to name a Jira issue",
        "merge_time" => "it's set to merge later",
        "commits_status" => "its source branch has no commits, or is gone",
        "title_regex" => "its title isn't in the form this project asks for",
        "locked_paths" | "locked_lfs_files" => "it changes files somebody locked",
        _ => return None,
    };
    Some(format!("!{n} can't merge yet: {why}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_errors_words_are_read_in_each_shape_gitlab_uses() {
        assert_eq!(said(br#"{"message":"405 Method Not Allowed"}"#), "405 Method Not Allowed");
        assert_eq!(
            said(br#"{"message":["Another open merge request already exists for this source branch: !5"]}"#),
            "Another open merge request already exists for this source branch: !5"
        );
        assert_eq!(said(br#"{"message":{"title":["can't be blank"]}}"#), "title can't be blank");
        assert_eq!(said(br#"{"error":"insufficient_scope","error_description":"The request requires higher privileges than provided by the access token.","scope":"api"}"#), "The request requires higher privileges than provided by the access token.");
        assert_eq!(said(b"<html>502</html>"), "");
    }

    #[test]
    fn a_refusal_says_what_to_do() {
        let site =
            crate::Hosts::parse("git.acme.com").merge_request("https://git.acme.com/a/b/-/merge_requests/1").unwrap_or_default().site;
        let say = |status, body: &str, token| refused(&site, "a/b", status, body.as_bytes(), token);
        assert!(say(401, "", true).contains("GITLAB_TOKEN_GIT_ACME_COM"));
        assert!(say(401, "", false).contains("glab auth login --hostname git.acme.com"));
        assert!(say(404, "", true).contains("a/b on git.acme.com: not found"));
        assert_eq!(say(400, r#"{"error":"title is missing"}"#, true), "title is missing");
        assert_eq!(held(5, "ci_must_pass", "main").as_deref(), Some("!5 can't merge yet: its pipeline has to pass first."));
        assert_eq!(held(5, "mergeable", "main"), None);
    }
}
