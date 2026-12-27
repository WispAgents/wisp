#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn only_a_hub_or_a_sandbox_with_a_gitlab_token_signs_git_in() {
    let on = |env: &[(&str, &str)]| wanted(env.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    assert!(on(&[("WISP_HUB", "1"), ("GITLAB_TOKEN", "t")]));
    assert!(on(&[("GITLAB_TOKEN_GIT_ACME_COM", "t"), ("WISP_SANDBOX", "1")]));
    assert!(!on(&[("GITLAB_TOKEN", "t")]), "a person's own computer keeps its own git sign-in");
    assert!(!on(&[("WISP_HUB", "1"), ("GH_TOKEN", "t"), ("GITLAB_TOKEN", "")]));
}

/// The real git, asking the helper as a clone does.
#[cfg(unix)]
mod with_git {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    use wisp_gitlab_core::Site;

    use super::*;

    const TOKENS: [(&str, &str); 4] = [
        ("GITLAB_TOKEN", "for-gitlab-com"),
        ("GITLAB_TOKEN_GIT_ACME_COM", "for-git-acme-com"),
        ("GITLAB_TOKEN_MY__GIT_ACME_COM_8443", "for-my-git"),
        ("GITLAB_TOKEN_GITLAB_COM", "never"),
    ];

    fn git(home: &std::path::Path, args: &[String], input: &str) -> String {
        let mut c = Command::new("git");
        c.args(args).env("HOME", home).env("GIT_CONFIG_GLOBAL", home.join(".gitconfig")).env("GIT_CONFIG_NOSYSTEM", "1");
        c.env("GIT_TERMINAL_PROMPT", "0").env("GIT_ASKPASS", "false").envs(TOKENS).current_dir(home);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    }

    #[test]
    fn git_gets_each_hosts_own_token_over_https_and_no_other_host_gets_one() {
        let home = std::env::temp_dir().join(format!("wisp-gitlab-git-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let own = ["config", "--global", "credential.helper", "!true"].map(str::to_owned);
        git(&home, &own, "");
        git(&home, &config(), "");
        git(&home, &config(), "");
        let file = std::fs::read_to_string(home.join(".gitconfig")).unwrap();
        assert_eq!((file.matches("helper = ").count(), file.matches("for-").count()), (2, 0), "once, beside another, no token: {file}");

        let fill = |protocol: &str, host: &str| {
            let out = git(&home, &["credential".to_owned(), "fill".to_owned()], &format!("protocol={protocol}\nhost={host}\n\n"));
            out.lines().find_map(|l| l.strip_prefix("password=")).map(str::to_owned)
        };
        for (host, token) in
            [("gitlab.com", "for-gitlab-com"), ("git.acme.com", "for-git-acme-com"), ("my-git.acme.com:8443", "for-my-git")]
        {
            assert_eq!(fill("https", host).as_deref(), Some(token), "{host}");
            let name = Site { host: host.into(), web: format!("https://{host}") }.secret();
            assert_eq!(TOKENS.iter().find(|(n, _)| *n == name).map(|(_, t)| *t), Some(token), "ship reads the same one: {name}");
        }
        for (protocol, host) in
            [("http", "gitlab.com"), ("https", "github.com"), ("https", "git-acme.com"), ("https", "git_acme.com"), ("https", "$(id).com")]
        {
            assert_eq!(fill(protocol, host), None, "{protocol}://{host}");
        }
        std::fs::remove_dir_all(&home).unwrap();
    }
}
