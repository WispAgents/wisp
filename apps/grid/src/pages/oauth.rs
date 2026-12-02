//! `/oauth/authorize` (ADR-0156): a harness asks to use one of your wisps as an MCP server; you allow it or not. As
//! the device page: what asks (in its own words, quoted: anyone can register any name), where it would act and as
//! whom, where the answer goes back to, Allow and Don't allow.

use super::layout::{AppPage, Tab, app_page};
use super::{PageCfg, PageUser, esc};
use crate::http::encode_component;

#[derive(Debug, Clone, Default)]
pub struct ConsentPage {
    /// the client's own name, as it registered
    pub client: String,
    /// where it would act: "your cloud wisp" or "the Acme team's hub"
    pub place: String,
    /// its address, to show (`acme.grid.trywisp.dev`)
    pub address: String,
    /// as whom there: the person's role in the team, or "" for their own wisp
    pub role: String,
    /// where the answer goes back to (the redirect URI's host, or its scheme for an app)
    pub back_to: String,
    /// the request, carried to the answer as it came (`client_id`, `redirect_uri`, `state`, `code_challenge`, `resource`, …)
    pub fields: Vec<(String, String)>,
    pub csrf: String,
    /// this page, to come back to after "Use another account"
    pub here: String,
}

pub fn consent_page(cfg: &PageCfg, user: &PageUser, p: &ConsentPage) -> String {
    let csrf = esc(&p.csrf);
    let hidden: String = p.fields.iter().map(|(k, v)| format!(r#"<input type="hidden" name="{}" value="{}">"#, esc(k), esc(v))).collect();
    let as_whom = if p.role.is_empty() {
        format!("as <b>{}</b>", esc(&user.handle))
    } else {
        format!("as <b>{}</b> ({})", esc(&user.handle), esc(&p.role))
    };
    let body = format!(
        r#"<h1 class="h1">Let “{client}” use {place}?</h1>
      <p class="sub">“{client}” asks to use <b>{address}</b> {as_whom} through MCP: start and follow tasks there, and read and change what you may there. Allow it only if you just connected it yourself.</p>
      <p class="sub">The answer goes back to {back}. Take it away any time on Account, under Signed-in devices.</p>
      <form method="post" action="/oauth/authorize" style="display:flex;gap:10px;margin-top:16px">
        <input type="hidden" name="csrf" value="{csrf}">{hidden}
        <button class="ghost line tall" style="flex:1;justify-content:center" name="answer" value="deny">Don’t allow</button>
        <button class="primary tall" style="flex:1" name="answer" value="allow">Allow</button>
      </form>
      <form method="post" action="/signout?return={ret}" style="margin-top:16px;text-align:center">
        <input type="hidden" name="csrf" value="{csrf}"><span class="sub">Not {handle}?</span> <button class="ghost">Use another account</button>
      </form>"#,
        client = esc(&p.client),
        place = esc(&p.place),
        address = esc(&p.address),
        back = esc(&p.back_to),
        handle = esc(&user.handle),
        ret = encode_component(&p.here),
    );
    app_page(&AppPage {
        user: Some(user),
        csrf: &p.csrf,
        narrow: true,
        tab: Tab::Neither,
        ..AppPage::new(cfg, "Connect an MCP client", &body)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_s_words_are_quoted_and_escaped_and_the_request_carried() {
        let p = ConsentPage {
            client: "<script>x</script>".into(),
            place: "the Acme team's hub".into(),
            address: "acme.grid.example".into(),
            role: "member".into(),
            back_to: "localhost".into(),
            fields: vec![("state".into(), "a\"b".into())],
            csrf: "c1".into(),
            here: "/oauth/authorize?client_id=x".into(),
        };
        let user = PageUser { handle: "ada".into(), ..PageUser::default() };
        let html = consent_page(&PageCfg::default(), &user, &p);
        assert!(html.contains("“&#60;script&#62;x&#60;/script&#62;”") && !html.contains("<script>x"), "{html}");
        assert!(html.contains(r#"name="state" value="a&#34;b""#), "{html}");
        assert!(html.contains("as <b>ada</b> (member)") && html.contains(r#"value="allow""#));
    }
}
