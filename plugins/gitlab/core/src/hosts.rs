//! Which GitLab a remote or a link is on: gitlab.com, any host named `gitlab.…`, and the ones in the setting
//! `gitlab.hosts`. A token is saved per host under a name only that host gives, so none goes to a lookalike.

use wisp_ship_api::Remote;

pub const GITLAB_COM: &str = "gitlab.com";

/// One GitLab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    /// `gitlab.com`, `gitlab.acme.com:8443`
    pub host: String,
    /// `https://gitlab.acme.com:8443/gitlab`, no slash at the end
    pub web: String,
}

impl Site {
    fn https(host: &str) -> Self {
        Self { host: host.to_owned(), web: format!("https://{host}") }
    }

    /// `web` as the setting gives it: `git.acme.com`, `https://acme.com/gitlab`. http only when it says `http://`.
    fn parse(web: &str) -> Option<Self> {
        let (scheme, rest) = web.split_once("://").unwrap_or(("https", web));
        let scheme = scheme.to_ascii_lowercase();
        let rest = rest.trim_end_matches('/');
        let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
        let host = host.to_ascii_lowercase();
        let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':');
        if !matches!(scheme.as_str(), "https" | "http") || host.is_empty() || !host.chars().all(named) || !path_ok(path, true) {
            return None;
        }
        let sub = if path.is_empty() { String::new() } else { format!("/{path}") };
        Some(Self { web: format!("{scheme}://{host}{sub}"), host })
    }

    fn name(&self) -> &str {
        self.host.split(':').next().unwrap_or_default()
    }

    fn port(&self) -> Option<u16> {
        self.host.split_once(':').and_then(|(_, p)| p.parse().ok())
    }

    /// The path the install lives under, `""` at the root.
    pub fn sub(&self) -> &str {
        self.web.split_once("://").and_then(|(_, r)| r.split_once('/')).map_or("", |(_, p)| p)
    }

    /// The secret its token is saved as: `GITLAB_TOKEN`, or `GITLAB_TOKEN_GIT_ACME_COM` for git.acme.com. A `-` is `__`,
    /// so two hosts never share a name and each is an environment variable's, as a hub's secrets are (ADR-0290).
    pub fn secret(&self) -> String {
        self.named("__")
    }

    /// The name before ADR-0290, a `-` as it is: still read.
    pub fn old_secret(&self) -> String {
        self.named("-")
    }

    fn named(&self, dash: &str) -> String {
        if self.host == GITLAB_COM {
            return "GITLAB_TOKEN".into();
        }
        format!("GITLAB_TOKEN_{}", self.host.to_ascii_uppercase().replace('-', dash).replace(['.', ':'], "_"))
    }
}

/// `group/sub/app`, nothing that could leave the project's own path in a request.
fn path_ok(path: &str, empty: bool) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && !p.starts_with("..")
            && p != "."
            && p.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '+'))
    };
    if path.is_empty() { empty } else { path.split('/').all(part) }
}

/// A numbered thing of a project: a merge request, a job.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct At {
    pub site: Site,
    /// `group/sub/app`
    pub project: String,
    pub n: u64,
}

impl At {
    /// `/projects/<its path, encoded>`
    pub fn api(&self) -> String {
        project_api(&self.project)
    }
    /// `/projects/<path>/merge_requests/<n>`
    pub fn mr(&self) -> String {
        format!("{}/merge_requests/{}", self.api(), self.n)
    }
    /// The merge request's page.
    pub fn url(&self) -> String {
        format!("{}/{}/-/merge_requests/{}", self.site.web, self.project, self.n)
    }
}

pub fn project_api(project: &str) -> String {
    format!("/projects/{}", encode(project))
}

/// Percent-encoded for one part of a path or a query's value.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The setting `gitlab.hosts`, read: a host or an address each, `ssh.acme.com=https://git.acme.com` when git goes to
/// another name than the web's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hosts(Vec<(Option<String>, Site)>);

impl Hosts {
    pub fn parse(setting: &str) -> Self {
        let one = |entry: &str| {
            let (git, web) = entry.split_once('=').map_or((None, entry), |(g, w)| (Some(g.to_ascii_lowercase()), w));
            Site::parse(web).map(|s| (git, s))
        };
        Self(setting.split([',', ' ', '\n', ';']).filter(|e| !e.is_empty()).filter_map(one).collect())
    }

    /// The GitLab `remote`'s repo is on and its path there.
    pub fn of_remote(&self, remote: &Remote) -> Option<(Site, String)> {
        let listed = self.0.iter().find(|(git, s)| {
            git.as_ref().is_some_and(|g| *g == remote.host)
                || (s.name() == remote.host && (remote.port.is_none() || remote.port == s.port()))
        });
        let site = match listed {
            Some((_, s)) => s.clone(),
            None => match remote.host.as_str() {
                GITLAB_COM | "ssh.gitlab.com" | "altssh.gitlab.com" => Site::https(GITLAB_COM),
                h if h.starts_with("gitlab.") => Site::https(&remote.port.map_or_else(|| h.to_owned(), |p| format!("{h}:{p}"))),
                _ => return None,
            },
        };
        let sub = site.sub();
        let path = if sub.is_empty() { &remote.path } else { remote.path.strip_prefix(&format!("{sub}/")).unwrap_or(&remote.path) };
        (path.contains('/') && path_ok(path, false)).then(|| (site, path.to_owned()))
    }

    /// `url` as `<a GitLab>/<project>/-/<kind>/<n>`, whatever comes after the number.
    fn at(&self, url: &str, kind: &str) -> Option<At> {
        let (scheme, rest) = url.split_once("://")?;
        let (host, path) = rest.split_once('/')?;
        let (scheme, host) = (scheme.to_ascii_lowercase(), host.to_ascii_lowercase());
        let of = |s: &Site| {
            let sub = s.sub();
            if s.host != host || !s.web.starts_with(&format!("{scheme}://")) {
                return None;
            }
            if sub.is_empty() { Some(path) } else { path.strip_prefix(sub)?.strip_prefix('/') }.map(|p| (s.clone(), p))
        };
        let named = || (scheme == "https" && (host == GITLAB_COM || host.starts_with("gitlab."))).then(|| (Site::https(&host), path));
        let (site, path) = self.0.iter().find_map(|(_, s)| of(s)).or_else(named)?;
        let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':');
        // GitLab before 12 had no `/-/`
        let (project, tail) = path.split_once(&format!("/-/{kind}/")).or_else(|| path.split_once(&format!("/{kind}/")))?;
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        let ends = !tail[digits.len()..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_'));
        let n = digits.parse().ok().filter(|n| *n > 0)?;
        (site.host.chars().all(named) && project.contains('/') && path_ok(project, false) && ends).then(|| At {
            site,
            project: project.to_owned(),
            n,
        })
    }

    pub fn merge_request(&self, url: &str) -> Option<At> {
        self.at(url, "merge_requests")
    }

    pub fn job(&self, url: &str) -> Option<At> {
        self.at(url, "jobs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(hosts: &str, remote: &str) -> Option<(String, String)> {
        Hosts::parse(hosts).of_remote(&Remote::parse(remote)?).map(|(s, p)| (s.web, p))
    }
    fn at(web: &str, path: &str) -> (String, String) {
        (web.into(), path.into())
    }

    #[test]
    fn gitlab_com_and_hosts_named_gitlab_need_no_setting() {
        assert_eq!(on("", "git@gitlab.com:group/sub/app.git"), Some(at("https://gitlab.com", "group/sub/app")));
        assert_eq!(on("", "ssh://git@altssh.gitlab.com:443/group/app.git"), Some(at("https://gitlab.com", "group/app")));
        assert_eq!(on("", "ssh://git@gitlab.acme.com:2222/group/app.git"), Some(at("https://gitlab.acme.com", "group/app")));
        assert_eq!(on("", "https://gitlab.acme.com:8443/group/app"), Some(at("https://gitlab.acme.com:8443", "group/app")));
        for other in [
            "git@github.com:a/b.git",
            "git@git.acme.com:a/b.git",
            "git@mygitlab.com:a/b.git",
            "https://gitlab.com/app",
            "https://gitlab.com/a/../b",
        ] {
            assert_eq!(on("", other), None, "{other}");
        }
    }

    #[test]
    fn the_setting_names_any_other_host_its_port_subpath_and_ssh_name() {
        let hosts = "git.acme.com, https://acme.com:8443/gitlab/ ssh.corp.net=http://code.corp.net";
        assert_eq!(on(hosts, "git@git.acme.com:a/b.git"), Some(at("https://git.acme.com", "a/b")));
        assert_eq!(on(hosts, "https://acme.com:8443/gitlab/a/b.git"), Some(at("https://acme.com:8443/gitlab", "a/b")));
        assert_eq!(
            on(hosts, "git@acme.com:a/b.git"),
            Some(at("https://acme.com:8443/gitlab", "a/b")),
            "ssh has no subpath and its own port"
        );
        assert_eq!(on(hosts, "git@ssh.corp.net:a/b.git"), Some(at("http://code.corp.net", "a/b")));
        assert_eq!(on(hosts, "https://git.acme.com:9000/a/b"), None, "another port is another server");
        assert_eq!(Hosts::parse("ftp://x.com, https://, a b?c"), Hosts::parse("a"), "what isn't an address is left out");
    }

    #[test]
    fn a_link_is_read_whatever_its_tail_and_only_on_a_known_gitlab() {
        let h = Hosts::parse("https://acme.com/gitlab");
        let mr = |u: &str| h.merge_request(u).map(|a| (a.url(), a.mr()));
        let five = Some(("https://gitlab.com/g/s/app/-/merge_requests/5".to_owned(), "/projects/g%2Fs%2Fapp/merge_requests/5".to_owned()));
        for u in [
            "https://gitlab.com/g/s/app/-/merge_requests/5",
            "https://GitLab.com/g/s/app/-/merge_requests/5/diffs?x=1#note_9",
            "https://gitlab.com/g/s/app/merge_requests/5.",
        ] {
            assert_eq!(mr(u), five, "{u}");
        }
        assert_eq!(
            mr("https://acme.com/gitlab/g/app/-/merge_requests/7").map(|m| m.0).as_deref(),
            Some("https://acme.com/gitlab/g/app/-/merge_requests/7")
        );
        for u in [
            "http://gitlab.com/g/app/-/merge_requests/5",
            "https://gitlab.com/g/app/-/merge_requests/0",
            "https://gitlab.com/g/app/-/merge_requests/5a",
            "https://gitlab.com/g/app/-/issues/5",
            "https://gitlab.com/g/../app/-/merge_requests/5",
            "https://user@gitlab.com/g/app/-/merge_requests/5",
            "https://gitlab.com@evil.com/g/app/-/merge_requests/5",
            "https://acme.com/other/g/app/-/merge_requests/7",
            "https://github.com/a/b/pull/5",
        ] {
            assert_eq!(mr(u), None, "{u}");
        }
        assert_eq!(h.job("https://gitlab.com/g/app/-/jobs/22#L4").map(|j| (j.api(), j.n)), Some(("/projects/g%2Fapp".into(), 22)));
    }

    #[test]
    fn a_token_is_kept_under_its_hosts_own_name() {
        let name = |s: &str| Site::parse(s).unwrap_or_default().secret();
        assert_eq!(name("gitlab.com"), "GITLAB_TOKEN");
        assert_eq!(name("https://gitlab.acme.com:8443/x"), "GITLAB_TOKEN_GITLAB_ACME_COM_8443");
        assert_ne!(name("gitlab.acme.com"), name("gitlab-acme.com"));
    }
}
