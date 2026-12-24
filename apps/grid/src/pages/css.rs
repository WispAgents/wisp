//! The grid's one look, the native app's (apps/native/src/theme.rs): its colours light and dark by the system, its type,
//! its corners, its steps apart. [`base!`] is what every page is drawn with; the shared task (share/css.rs) adds a
//! conversation to it, [`CSS`] here adds what all the other pages are made of: a header, one column, rows between
//! hairlines, quiet buttons with one filled a view. Sizes are in `rem`, so larger text makes everything larger.

/// The colours, the reset, the type, the header, the round picture, and a page that says one thing (`.alone`).
macro_rules! base {
    () => {
        r#"
:root{--bg:#fff;--up:#f3f3f2;--hov:#ececea;--line:#e6e6e4;--ink:#1b1b1b;--mut:#666;--warn:#8f5400;--run:#2f5bea;--fin:#147a4e;--bad:#bd3a2c;--shade:rgb(0 0 0/.08);color-scheme:light}
@media (prefers-color-scheme:dark){:root{--bg:#111;--up:#1b1b1b;--hov:#1e1e1e;--line:#262626;--ink:#ededed;--mut:#a0a0a0;--warn:#f0b35a;--run:#7d9bff;--fin:#5fc99a;--bad:#f08a80;--shade:rgb(0 0 0/.4);color-scheme:dark}}
*{box-sizing:border-box;margin:0;padding:0}
html{-webkit-text-size-adjust:100%;scroll-padding-top:5rem}
body{font:.9375rem/1.5333 -apple-system,BlinkMacSystemFont,"SF Pro Text",Inter,"Segoe UI",Roboto,sans-serif;background:var(--bg);color:var(--ink);overflow-wrap:anywhere;-webkit-font-smoothing:antialiased}
a{color:inherit;text-decoration:underline;text-decoration-color:var(--mut);text-underline-offset:.2em}a:hover{text-decoration-color:currentColor}
:focus-visible{outline:2px solid var(--run);outline-offset:2px;border-radius:.375rem}main:focus{outline:0}
ul,ol{list-style:none}button{font:inherit;color:inherit;background:none;border:0;cursor:pointer}
code,pre,.path,.cmd{font-family:ui-monospace,"SF Mono",Menlo,Consolas,monospace;font-size:.8125rem;line-height:1.25rem}
.sr{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap}

header{display:flex;align-items:center;gap:.75rem;min-height:3.25rem;padding:.5rem 1rem;padding-left:max(1rem,env(safe-area-inset-left));padding-right:max(1rem,env(safe-area-inset-right));background:var(--bg)}
.home{flex:none;display:grid;place-items:center;min-width:2rem;min-height:2rem}.home img{display:block;width:1.75rem;height:1.75rem}
.av{flex:none;display:grid;place-items:center;width:1rem;height:1rem;border-radius:50%;overflow:hidden;background:var(--hov);color:var(--ink);font-size:.5625rem;font-weight:600;line-height:1}.av img{width:100%;height:100%;object-fit:cover;display:block}
@media (min-width:40em) and (min-height:30em){header{position:sticky;top:0;z-index:2}}
main{max-width:46.5rem;margin:0 auto;padding:1.5rem 1.5rem 5rem}
.alone{max-width:22rem;margin:min(20vh,9rem) auto 0}.alone h1{display:block;font-size:1.25rem;line-height:1.6875rem;font-weight:600;letter-spacing:-.0125em}.alone p{margin-top:.25rem;color:var(--mut)}
"#
    };
}
pub(super) use base;

/// Every page but a share's.
pub(super) const CSS: &str = concat!(
    base!(),
    r#"
[hidden]{display:none!important}
b,h1,h2,h3{font-weight:600}h2{font-size:.9375rem;line-height:1.375rem}small,.small{font-size:.8125rem;line-height:1.125rem}
svg{flex:none;width:1rem;height:1rem}
p code,small code,li code{background:var(--up);border-radius:.25rem;padding:.0625rem .25rem;color:var(--ink)}
header{flex-wrap:wrap}
.brand{display:flex;align-items:center;gap:.5rem;min-height:2rem;font-weight:600;text-decoration:none}.brand img{display:block;width:1.75rem;height:1.75rem}
.chipx{margin-left:-.5rem;color:var(--mut)}
.navt{display:flex;margin-left:.5rem}.navt a,.away{display:flex;align-items:center;padding:.375rem .625rem;border-radius:.5rem;font-size:.875rem;line-height:1.25rem;color:var(--mut);text-decoration:none;white-space:nowrap}.navt a:hover,.away:hover{color:var(--ink)}.navt a[aria-current]{color:var(--ink);font-weight:500}
.away{margin-left:auto}
.me{margin-left:auto;min-width:0;display:flex;align-items:center;gap:.5rem;font-size:.8125rem;color:var(--mut)}.me a{display:flex;align-items:center;gap:.5rem;min-width:0;text-decoration:none}.me a:hover{color:var(--ink)}.who{max-width:12rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.me .av,.a-who .av,.h-tbl .av{width:1.75rem;height:1.75rem;font-size:.75rem}
main.wide{max-width:62.5rem}

.h1{font-size:1.75rem;line-height:2.1875rem;font-weight:620;letter-spacing:-.018em}
.sub,.hint{color:var(--mut)}.sub{margin-top:.25rem}.sub b{color:var(--ink);font-weight:500}.hint{margin-top:.125rem;font-size:.875rem;line-height:1.25rem}
h2.sec{margin-top:2.5rem;scroll-margin-top:5rem}.n{font-weight:400;color:var(--mut)}h2 .n{margin-left:.25rem}
.sec-row,.sechead{display:flex;align-items:center;gap:.75rem;margin-top:2.5rem}.sec-row h2.sec,.sechead h2.sec{margin:0;flex:1;min-width:0}.sechead>a{font-size:.875rem;color:var(--mut);white-space:nowrap}
.block{margin-top:2rem}.block>.sec-row{margin-top:0;min-height:2.125rem}.block>h2.sec{margin-top:0}

/* Rows: a hairline over each, the thing on the left, what to do with it on the right */
.group,.ml{margin-top:.75rem}
.r,.mrow,.ideas li{display:flex;align-items:center;gap:.75rem;min-width:0;padding:.75rem 0;border-top:1px solid var(--line)}
.ic,.w-ic{flex:none;align-self:flex-start;display:grid;place-items:center;width:1.125rem;height:1.25rem;color:var(--mut)}.ic svg,.w-ic svg{width:1.125rem;height:1.125rem}
.tx,.m-tx{flex:1;min-width:0}.r b,.mrow b,.ideas b{display:block;font-size:.875rem;font-weight:560;line-height:1.25rem}.r small,.mrow small{display:block;margin-top:.125rem;color:var(--mut)}
.mrow b,.mrow small{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.r small b,.sub b{display:inline}
.m-acts{flex:none;display:flex;align-items:center;gap:.25rem}
a.r{text-decoration:none}a.r:hover b{text-decoration:underline;text-underline-offset:.2em;text-decoration-color:var(--mut)}
.dot{flex:none;display:inline-block;width:.4375rem;height:.4375rem;margin-right:.375rem;border-radius:50%;background:color-mix(in srgb,var(--mut) 60%,transparent);vertical-align:.0625rem}.dot.running{background:var(--fin)}.dot.starting,.dot.stopping,.dot.queued{background:var(--warn);animation:blink 1.4s ease-in-out infinite}@keyframes blink{50%{opacity:.35}}
.pill{font-size:.8125rem;font-weight:400;line-height:1.125rem;color:var(--mut);white-space:nowrap}b .pill{margin-left:.375rem}.pill.on .dot{background:var(--fin)}.pill svg{width:.75rem;height:.75rem;margin-right:.25rem;vertical-align:-.0625rem}
.h-good{color:var(--fin)}.h-warn,small.h-warn{color:var(--warn)}.h-bad{color:var(--bad)}.dim{color:var(--mut)}

/* Buttons: one filled a view, the rest on the page's own grey or only words */
.primary,.ghost,.pop>summary,.go{display:inline-flex;align-items:center;justify-content:center;gap:.375rem;min-height:2.125rem;padding:.25rem .75rem;border-radius:.5rem;font-size:.875rem;font-weight:500;line-height:1.25rem;text-decoration:none;white-space:nowrap;cursor:pointer}
.primary svg,.ghost svg,.pop>summary svg{width:.875rem;height:.875rem}
.primary,.go{background:var(--ink);color:var(--bg)}.primary:hover{background:color-mix(in srgb,var(--ink) 86%,var(--bg))}.primary:disabled{opacity:.4;cursor:default}
.ghost{color:var(--mut)}.ghost:hover{color:var(--ink)}.ghost.line,.add-pop>summary{background:var(--up);color:var(--ink)}.ghost.line:hover,.add-pop>summary:hover{background:var(--hov)}
.ghost.danger{color:var(--bad)}.ghost.armed,.ghost.armed:hover,.mi.armed,.mi.armed:hover{background:var(--bad);color:var(--bg)}
.tall{min-height:2.75rem;padding-inline:1rem}
.lnk{color:var(--mut);text-decoration:underline;text-underline-offset:.2em}.lnk:hover{color:var(--ink)}.mrow .lnk{margin-block:-.875rem}
form.inline{display:inline-flex;flex:none}.acts{display:flex;flex-wrap:wrap;gap:.5rem;margin-top:1.5rem}
.copy{display:flex;align-items:center;gap:.5rem;width:100%;margin-top:.5rem;padding:.375rem .75rem;border-radius:.5rem;background:var(--up);font:.8125rem/1.25rem ui-monospace,"SF Mono",Menlo,Consolas,monospace;text-align:left}.copy:hover{background:var(--hov)}.copy span{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.copy svg{color:var(--mut)}

/* Something to type in or pick from */
.input,textarea{width:100%;min-height:2.125rem;padding:.3125rem .75rem;font:inherit;font-size:.875rem;line-height:1.25rem;color:inherit;background:var(--up);border:1px solid var(--line);border-radius:.5rem}textarea{display:block;resize:vertical}::placeholder{color:var(--mut);opacity:1}
.input:focus-visible,textarea:focus-visible{outline-offset:0;border-radius:.5rem}
.narrow .input,.route-f .input{min-height:2.75rem;font-size:max(1rem,16px);line-height:1.5rem}
.input.code{font-family:ui-monospace,"SF Mono",Menlo,Consolas,monospace;letter-spacing:.08em;text-transform:uppercase}
select.input{width:auto;flex:none;padding-right:.5rem;cursor:pointer}.input.num{flex:none;width:4.5rem}
.key-f{flex-wrap:wrap;gap:.5rem}.key-f>.input:not(.sel,.num){flex:1 1 10rem;width:auto;min-width:0}.key-f .ic{align-self:center}.key-f .tx{flex:1 1 14rem}
label.f{display:block;font-size:.875rem;color:var(--mut)}label.f .input{display:block;margin-top:.25rem;color:var(--ink)}label.f .input[type=text],label.f textarea{width:100%}
label.f.row{display:flex;flex-wrap:wrap;align-items:center;gap:.5rem}label.f.row .input{width:auto;margin:0}
.chk{display:flex;gap:.5rem;font-size:.875rem;line-height:1.25rem;cursor:pointer}input[type=checkbox]{flex:none;width:1.125rem;height:1.125rem;margin-top:.0625rem;accent-color:var(--ink);cursor:pointer}

/* Something said once, over the page: a dot in its colour and the words */
.flash{display:flex;gap:.625rem;margin:0 0 1.5rem;font-size:.875rem;line-height:1.25rem}.flash::before{content:"";flex:none;width:.4375rem;height:.4375rem;margin-top:.4375rem;border-radius:50%;background:var(--fin)}.flash.bad::before{background:var(--bad)}.flash.warn::before{background:var(--warn)}
.err{font-size:.875rem;line-height:1.25rem;color:var(--bad)}

/* A page with one thing to say or ask */
main.narrow{max-width:27rem;padding-top:min(16vh,8rem)}.narrow .h1{font-size:1.25rem;line-height:1.6875rem;font-weight:600;letter-spacing:-.0125em}.narrow .flash{margin:1rem 0 0}
.narrow p+p.sub{margin-top:.75rem}.narrow form{display:grid;gap:.75rem;margin-top:1.5rem}.narrow form.two{grid-template-columns:1fr 1fr;gap:.5rem}
.narrow form.other{display:flex;flex-wrap:wrap;align-items:center;gap:0 .25rem;margin-top:1rem;font-size:.875rem;color:var(--mut)}.other .ghost{padding-inline:.25rem;color:var(--ink);text-decoration:underline;text-decoration-color:var(--mut);text-underline-offset:.2em}
.code:not(.input){margin-top:1.5rem;padding:1rem;border-radius:1rem;background:var(--up);font:600 1.75rem/2.25rem ui-monospace,"SF Mono",Menlo,Consolas,monospace;letter-spacing:.12em;text-align:center;white-space:nowrap}
.wait-row{display:flex;gap:.625rem;margin-top:1.5rem;font-size:.875rem;line-height:1.25rem}.wait-row .dot{margin:.4375rem 0 0}
.fold{margin-top:1.5rem;font-size:.875rem}summary{cursor:pointer}.fold>summary,.ideas>summary,.danger-zone>summary{display:flex;align-items:center;gap:.5rem;width:fit-content;min-height:1.75rem;color:var(--mut);list-style:none}summary::-webkit-details-marker{display:none}summary:hover{color:var(--ink)}
.chev{width:.875rem;height:.875rem;transition:transform .12s}details[open]>summary>.chev{transform:rotate(90deg)}
.spin{width:1.5rem;height:1.5rem;margin-bottom:1rem;border-radius:50%;border:2px solid var(--line);border-top-color:var(--run);animation:turn .9s linear infinite}@keyframes turn{to{transform:rotate(360deg)}}

/* The way in */
main.in{padding-top:min(9vh,5rem)}.in .h1{font-size:1.75rem;line-height:2.1875rem;font-weight:620;letter-spacing:-.018em;text-wrap:balance}.spirit{display:block;width:3.5rem;height:3.5rem;margin:0 0 1rem -.375rem}
.join{display:grid;gap:.5rem;margin-top:1.5rem}.join .full{font-size:.875rem;line-height:1.25rem;color:var(--mut);margin-bottom:.5rem}.join .full b{color:var(--ink)}.join .err{margin-bottom:.5rem}.sub+.err{margin-top:1rem}
.btn{position:relative;display:flex;align-items:center;justify-content:center;gap:.625rem;min-height:2.875rem;padding:.5rem 1rem;border:1px solid color-mix(in srgb,var(--ink) 24%,var(--bg));border-radius:.625rem;font-size:.9375rem;font-weight:500;line-height:1.25rem;text-align:center;text-decoration:none;cursor:pointer}.btn:hover{border-color:var(--ink)}.btn svg{width:1.125rem;height:1.125rem}
.btn.first{background:var(--ink);border-color:var(--ink);color:var(--bg)}.btn.first:hover{background:color-mix(in srgb,var(--ink) 86%,var(--bg))}.last{font-size:.8125rem;font-weight:400;opacity:.75;white-space:nowrap}
.ways{display:grid;gap:.5rem}.fine{margin-top:.75rem;font-size:.8125rem;line-height:1.125rem;color:var(--mut)}.join .fine{margin-top:.25rem}
.sso{margin-top:1.25rem;font-size:.875rem}.sso>summary{width:fit-content;color:var(--mut);min-height:1.75rem;display:flex;align-items:center;gap:.5rem;list-style:none}.narrow .sso form{margin-top:.5rem}
.facts{margin-top:3.5rem}.facts h2.sec{margin:0 0 .75rem}.facts li{padding:.75rem 0;border-top:1px solid var(--line);font-size:.875rem;line-height:1.25rem}.facts b{display:block;font-weight:560}.facts p{margin-top:.125rem;color:var(--mut)}
footer{display:flex;flex-wrap:wrap;align-items:center;gap:.25rem 1rem;max-width:27rem;margin:0 auto;padding:0 1.5rem 3rem;font-size:.8125rem;line-height:1.75rem;color:var(--mut)}footer a{text-decoration:none}footer a:hover{color:var(--ink);text-decoration:underline}
.inapp{margin-top:1.5rem}.inapp>p:first-child{font-size:.9375rem;color:var(--mut)}.inapp p b{color:var(--ink);font-weight:500}.inapp>.ways{margin-top:1rem}.inapp .tip{margin-top:.75rem;font-size:.8125rem;line-height:1.125rem;color:var(--mut)}
.inapp input{width:100%;min-width:0;min-height:2.875rem;padding:.5rem .75rem;font:inherit;font-size:max(1rem,16px);color:inherit;background:var(--up);border:1px solid var(--line);border-radius:.625rem}.inapp .link{margin-top:.75rem}
.narrow .mail{gap:.5rem;font-size:.875rem;color:var(--mut)}.mail div{display:flex;gap:.5rem}.mail .btn{flex:none}.sent{display:flex;gap:.5rem;color:var(--ink)}.sent svg{margin-top:.125rem;color:var(--fin)}

/* Home */
.pop{position:relative}.pop>summary{list-style:none}.pop>summary.more{width:2.125rem;padding:0;color:var(--mut)}.more:hover,.pop[open]>.more{background:var(--up);color:var(--ink)}
.menu{position:absolute;right:0;top:calc(100% + .25rem);z-index:3;width:max-content;min-width:15rem;max-width:min(22rem,100vw - 2rem);padding:.375rem;background:var(--bg);border:1px solid var(--line);border-radius:.75rem;box-shadow:0 .5rem 1.5rem var(--shade)}
.mi{display:flex;gap:.625rem;width:100%;padding:.5rem .625rem;border-radius:.5rem;font-size:.875rem;line-height:1.25rem;text-align:left;text-decoration:none}.mi:hover{background:var(--up)}.mi>svg{margin-top:.125rem;color:var(--mut)}.mi div{min-width:0}.mi span{display:block}.mi .pill{display:inline;margin-left:.375rem}.mi small{display:block;color:var(--mut)}.mi.danger{color:var(--bad)}.mi.danger>svg{color:inherit}.mi.note{display:block;margin-top:.375rem;padding-top:.625rem;border-top:1px solid var(--line);border-radius:0;color:var(--mut)}.mi.note:hover{background:none}.mi.note small+small{margin-top:.125rem}
.add{display:none}.how{display:none;margin-top:1.5rem;scroll-margin-top:5rem}.add[open]+.how{display:block}.how-head{display:flex;align-items:center;gap:.75rem}.how-head b{flex:1}
.m-x{display:grid;place-items:center;width:2.125rem;height:2.125rem;border-radius:.5rem;color:var(--mut)}.m-x:hover{background:var(--up);color:var(--ink)}
.how>input,.links>input{position:absolute;opacity:0;pointer-events:none}
.seg{display:flex;gap:1.25rem;font-size:.875rem;line-height:1.25rem}.seg label{display:flex;padding:.375rem 0;color:var(--mut);white-space:nowrap;cursor:pointer}.seg .n{margin-left:.25rem}.seg label:hover{color:var(--ink)}.seg svg{display:none}
#addCli:checked~.seg [for=addCli],#addApp:checked~.seg [for=addApp],#lnApps:checked~.sec-row [for=lnApps],#lnShares:checked~.sec-row [for=lnShares]{color:var(--ink);font-weight:500}
#addCli:focus-visible~.seg [for=addCli],#addApp:focus-visible~.seg [for=addApp],#lnApps:focus-visible~.sec-row [for=lnApps],#lnShares:focus-visible~.sec-row [for=lnShares]{outline:2px solid var(--run);outline-offset:2px;border-radius:.375rem}
#addCli:checked~.p-app,#addApp:checked~.p-cli,#lnApps:checked~.p-shares,#lnShares:checked~.p-apps{display:none}
.steps{margin-top:.5rem}.steps li{display:flex;gap:.75rem;padding:.5rem 0;font-size:.875rem;line-height:1.25rem}.steps .n{flex:none;width:1.125rem;font-variant-numeric:tabular-nums}.steps li>div{flex:1;min-width:0}.steps b{font-weight:560}.steps p{margin-top:.125rem;color:var(--mut)}
.start{margin-top:2.5rem}.s-head{display:flex;align-items:center;gap:.5rem}.s-head b{flex:1;min-width:0}.s-steps{margin-top:.25rem}.s-steps li{display:flex;align-items:center;gap:.625rem;min-height:1.75rem;font-size:.875rem}.s-steps li.done{color:var(--mut)}
.disc{flex:none;display:grid;place-items:center;width:1rem;height:1rem;border-radius:50%;border:1.5px solid color-mix(in srgb,var(--mut) 60%,transparent)}.disc svg{width:.75rem;height:.75rem}.disc.y{border:0;color:var(--fin);background:color-mix(in srgb,var(--fin) 18%,transparent)}
.ideas{margin-top:2.5rem}.ideas ul{margin-top:.75rem}.ideas li{position:relative}.ideas li>div:not(.i-go){flex:1;min-width:0}.ideas p{margin-top:.125rem;font-size:.8125rem;line-height:1.125rem;color:var(--mut)}.i-go{flex:none;display:flex;align-items:center;gap:.75rem;font-size:.8125rem}
.t-go{display:inline-flex;align-items:center;gap:.25rem;min-height:1.75rem;font-size:.875rem;text-decoration:none;white-space:nowrap}.t-go svg{width:.875rem;height:.875rem;color:var(--mut)}.t-go::after{content:"";position:absolute;inset:0}.t-go:hover{text-decoration:underline;text-decoration-color:var(--mut);text-underline-offset:.2em}.t-on{color:var(--mut);white-space:nowrap}.t-on svg{width:.75rem;height:.75rem;margin-right:.25rem;vertical-align:-.0625rem;color:var(--fin)}

/* A dialog, and something that went wrong behind the page's back */
dialog{width:min(30rem,100vw - 2rem);max-height:calc(100dvh - 2rem);margin:auto;background:var(--bg);color:var(--ink);border:1px solid var(--line);border-radius:1rem;box-shadow:0 1rem 3rem var(--shade);overflow:auto;overscroll-behavior:contain}dialog::backdrop{background:rgb(0 0 0/.36)}
dialog>form{position:relative;padding:1.5rem}dialog .m-x{position:absolute;top:.75rem;right:.75rem}dialog h2{padding-right:2.5rem;font-size:1.25rem;line-height:1.6875rem;letter-spacing:-.0125em}
.m-sub{margin-top:.25rem;color:var(--mut);font-size:.875rem;line-height:1.25rem}.m-sub b{color:var(--ink);font-weight:500}
fieldset{border:0;min-width:0;margin-top:1.25rem}legend,.m-note>span{font-size:.875rem;font-weight:560;line-height:1.25rem}.m-opt{display:flex;gap:.75rem;padding:.625rem 0;font-size:.875rem;line-height:1.25rem;border-top:1px solid var(--line);cursor:pointer}.m-opt b{display:block;font-weight:500}.m-opt small{display:block;color:var(--mut)}legend{margin-bottom:.5rem}
.m-note{display:block;margin-top:.75rem}.m-note i{font-style:normal;font-weight:400;color:var(--mut)}.m-note textarea{margin-top:.375rem}
.m-foot{display:flex;justify-content:flex-end;gap:.5rem;margin-top:1.25rem}.m-pick .m-foot{position:sticky;bottom:0;margin:1.25rem -1.5rem -1.5rem;padding:.75rem 1.5rem 1.5rem;background:var(--bg)}
.m-done,[data-state=done] .m-pick{display:none}[data-state=done] .m-done{display:block}.m-chips{margin-top:.75rem;font-size:.875rem}.m-chips span+span::before{content:", "}
.toast{position:fixed;left:50%;bottom:1.5rem;z-index:9;transform:translateX(-50%);width:max-content;max-width:calc(100vw - 2rem);padding:.625rem 1rem;border-radius:.75rem;background:var(--ink);color:var(--bg);font-size:.875rem;line-height:1.25rem}

/* Account, and a team's pages: what they're about beside one column of what can be changed */
.acct{display:grid;grid-template-columns:11.5rem minmax(0,46.5rem);gap:3rem;align-items:start}.a-side{position:sticky;top:4.75rem;min-width:0}
.a-who{display:flex;align-items:center;gap:.625rem;min-width:0}.a-who div{min-width:0}.a-who b,.a-who small{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.a-who b{font-size:.875rem;line-height:1.25rem}.a-who small{color:var(--mut)}
.a-nav{display:grid;gap:.125rem;margin:1rem 0 0 -.625rem}.a-nav a,.h-chips a{padding:.375rem .625rem;border-radius:.5rem;font-size:.875rem;line-height:1.25rem;color:var(--mut);text-decoration:none}.a-nav a:hover,.h-chips a:hover{color:var(--ink)}.a-nav a[aria-current]{background:var(--up);color:var(--ink)}
.a-main{min-width:0}.h-chips{display:none}
.new-key b{overflow-wrap:anywhere}.new-key .key{display:block;margin-top:.5rem;padding:.5rem .75rem;border-radius:.5rem;background:var(--up);user-select:all}.new-key{align-items:flex-start}
.danger-zone{margin-top:2.5rem}.danger-zone h2.sec{margin:0}#delete{scroll-margin-top:5rem}.r.del{flex-wrap:wrap}.del .tx{flex:1 1 18rem}.del .input{flex:0 1 12rem;width:auto;min-width:0}
.route-f{display:grid;gap:1rem;padding:.75rem 0;border-top:1px solid var(--line)}.route-f label span{display:block;margin-bottom:.25rem;font-size:.875rem;font-weight:560}.route-f .primary{justify-self:start}.route-warn .ic,.route-warn b{color:var(--warn)}
.crumb{margin-bottom:.25rem;font-size:.8125rem;line-height:1.125rem;color:var(--mut)}.crumb a{text-decoration:none}.crumb a:hover{color:var(--ink)}
.h-head{display:flex;flex-wrap:wrap;align-items:center;gap:.5rem}.h-head .tx{flex:1 1 16rem}.h-head small{display:flex;flex-wrap:wrap;gap:0 .75rem;margin-top:.25rem;color:var(--mut)}
.h-stats{display:grid;grid-template-columns:repeat(auto-fit,minmax(9rem,1fr));gap:1rem 1.5rem;margin-top:1.75rem}.h-stat{display:block;min-width:0;text-decoration:none}.h-stat small{display:block;color:var(--mut)}.h-stat b{display:block;margin-top:.125rem;font-size:.875rem;font-weight:560;line-height:1.25rem}a.h-stat:hover b{text-decoration:underline;text-decoration-color:var(--mut);text-underline-offset:.2em}
.h-tbl{width:100%;border-collapse:collapse;font-size:.875rem;line-height:1.25rem}.h-tbl th,.h-tbl td{padding:.5rem 1rem .5rem 0;border-bottom:1px solid var(--line);text-align:left}.h-tbl th{font-size:.8125rem;font-weight:400;line-height:1.125rem;color:var(--mut);white-space:nowrap}.h-tbl td{height:2.875rem}.h-tbl :is(th,td):last-child{padding-right:0}.h-tbl td.end{text-align:right}.h-tbl b{font-weight:560}.h-tbl td.mono{max-width:14rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--mut)}
.h-tbl .av{display:inline-grid;margin-right:.625rem;vertical-align:middle}.h-tbl .h-has-err td{border-bottom:0}.h-tbl .h-err td{height:auto;padding:0 0 .75rem;color:var(--bad);font-size:.8125rem;line-height:1.125rem}.h-tbl .pill.bad{color:var(--bad)}.h-tbl tr:not(.h-err)>td:last-child,.h-tbl td:not(:has(>.av))>b{white-space:nowrap}.h-tbl+.r{border-top:0}.h-tbl .end .ghost{padding-inline:0}
.stp{display:flex;flex-wrap:wrap;gap:.25rem 1.25rem;margin:1rem 0 1.5rem;font-size:.875rem;line-height:1.75rem;color:var(--mut)}.stp a,.stp span{display:inline-flex;gap:.375rem;text-decoration:none;white-space:nowrap}.stp b{font-weight:400;font-variant-numeric:tabular-nums}.stp .done b{color:var(--fin)}.stp .now{color:var(--ink);font-weight:500}.stp a:hover{color:var(--ink)}
.tiles{margin-top:.75rem}.tile{display:grid;grid-template-columns:1fr auto;gap:0 1rem;align-items:center;width:100%;padding:.75rem 0;border-top:1px solid var(--line);text-align:left;font-size:.875rem;line-height:1.25rem}.tile b{font-weight:560}.tile small{grid-row:2;color:var(--mut)}.tile .pill{grid-row:1/3;grid-column:2}.tile:hover b,.tile.on b{text-decoration:underline;text-underline-offset:.2em}
.pair{display:grid;grid-template-columns:1fr 1fr;gap:2.5rem;align-items:start}.card{display:grid;gap:.75rem;min-width:0}.card h3{font-size:.875rem;line-height:1.25rem}.howto{padding-left:1.25rem;list-style:decimal;font-size:.875rem;line-height:1.25rem}.howto li+li{margin-top:.25rem}.howto li::marker{color:var(--mut)}.kept,.cp-l small{color:var(--mut)}
.cp{display:flex;align-items:center;gap:.5rem;margin-top:.25rem}.cp code{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.okline{display:flex;gap:.5rem;font-size:.875rem;line-height:1.25rem}.okline>b{color:var(--fin)}
.foot{display:flex;flex-wrap:wrap;align-items:center;justify-content:flex-end;gap:.5rem}.foot.wiz{margin-top:1.5rem}
.sso-f{margin-top:.75rem}.sso-f .r{align-items:flex-start;gap:1.5rem;padding:1rem 0}.sso-f .lab{flex:0 0 12rem}.sso-f .fld{flex:1;min-width:0;display:grid;gap:.75rem;font-size:.875rem;line-height:1.25rem}
.search{display:flex;gap:.5rem;margin-top:1.5rem}.found{margin-top:1rem}.found li{padding:.75rem 0;border-top:1px solid var(--line)}.found a{font-size:.875rem;font-weight:560;line-height:1.25rem;text-decoration:none}.found a:hover{text-decoration:underline}.found p{font-size:.875rem;line-height:1.25rem}.found small{display:block;color:var(--mut)}

.going{pointer-events:none;opacity:.55;cursor:progress}.primary.wait>svg,.ghost.wait>svg,.btn.wait>svg{display:none}.wait{pointer-events:none;opacity:.75}.wait::after{content:"";flex:none;width:.75rem;height:.75rem;border-radius:50%;border:2px solid currentColor;border-right-color:transparent;animation:turn .7s linear infinite}

@media (max-width:56em){main.wide{max-width:46.5rem}.acct{display:block}.a-who{margin-bottom:1rem}.a-side{position:static}.a-nav,.hub .a-side{display:none}.h-chips{display:flex;margin:0 -1.5rem 1rem;padding:0 .875rem;overflow-x:auto;scrollbar-width:none}.h-chips a{flex:none;display:flex;align-items:center}.h-chips a[aria-current]{color:var(--ink);font-weight:500}}
@media (max-width:40em){main{padding:1rem 1rem 4rem}main.narrow,main.in{padding-top:min(6vh,2.5rem)}footer{padding-inline:1rem}.hide-sm,.who{display:none}.h-chips{margin-inline:-1rem;padding-inline:.375rem}.input,textarea{font-size:16px}
.r.wrap,#hub .r{flex-wrap:wrap}.mrow small{white-space:normal}.mrow b{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;white-space:normal}.h-tbl td:has(>.av){position:relative;padding-left:2.375rem}.h-tbl td>.av{position:absolute;left:0;top:calc(50% - .875rem)}.r>.tx+form.inline,.r>.tx+.ghost,.r>.tx+.primary{align-self:flex-start}.ideas li{flex-wrap:wrap}.ideas li>div:not(.i-go){flex-basis:calc(100% - 2rem)}.i-go{margin-left:1.875rem}.pair{grid-template-columns:1fr;gap:2rem}.sso-f .r{display:grid;gap:.75rem}.cp code{white-space:normal}.del .input{flex:1 1 9rem}.h-stats{grid-template-columns:repeat(auto-fit,minmax(7.5rem,1fr))}.h-tbl :is(th,td){padding-right:.75rem}
.pop[open]>summary::before{content:"";position:fixed;inset:0;z-index:8;background:rgb(0 0 0/.36);cursor:default}.pop[open]>.menu{position:fixed;inset:auto .75rem max(.75rem,env(safe-area-inset-bottom)) .75rem;z-index:9;width:auto;max-width:none;max-height:80dvh;overflow:auto}
dialog{width:100vw;max-width:none;max-height:92dvh;margin:auto 0 0;border-width:1px 0 0;border-radius:1rem 1rem 0 0}.m-foot .primary{flex:1}}
@media (max-width:26em){header{gap:.25rem}.chipx{margin-left:0}.top:has(.navt) .chipx{display:none}.navt{margin-left:0}.navt a{padding-inline:.5rem}}
@media (max-width:22em){.top:has(.navt) .brand{gap:0;font-size:0}}
@media (max-width:16em){.primary,.ghost{max-width:100%;white-space:normal}.mrow,.r,.navt,.seg,.m-acts{flex-wrap:wrap}.m-acts{flex:0 1 auto;min-width:0;margin-left:1.75rem}.r .inline{max-width:100%}.h-tbl{display:block;overflow-x:auto}.h-tbl td:has(>.av){min-width:9rem}.two{display:grid;grid-template-columns:1fr}.code:not(.input){font-size:1.25rem;white-space:normal}}
@media (pointer:coarse){.primary,.ghost,.pop>summary,.copy,.input,.brand,.navt a,.away,.me a,.a-nav a,.h-chips a,.seg label,.mi,.m-x,.t-go,.stp a,.fold>summary,.ideas>summary,.danger-zone>summary,.sso>summary,.lnk{min-height:2.75rem}.navt a,.seg label,.t-go,.mi,.stp a{align-items:center}.mi>svg{margin-top:0}.pop>summary.more,.m-x{width:2.75rem}.me a{min-width:2.75rem;justify-content:flex-end}.lnk{padding-inline:.25rem}.mi.note{min-height:0}footer a{line-height:2.75rem}}
@media (prefers-reduced-motion:reduce){.dot,.chev,.spin{animation:none!important;transition:none}}
"#
);
