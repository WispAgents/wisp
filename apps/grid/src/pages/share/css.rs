//! The shared page's look: the app's own colours, type and steps (apps/native/src/theme.rs), light and dark by the
//! system. Sizes are in `rem`, so larger text makes everything around it larger. `csp` allows this style by its hash,
//! so no element may carry a `style` of its own.

pub(super) const CSS: &str = r#"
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
.sprite{position:absolute;width:0;height:0}
.i{width:.875rem;height:.875rem;flex:none;color:var(--mut);fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
.good{color:var(--fin)}.bad{color:var(--bad)}.muted{color:var(--mut)}.small{font-size:.8125rem;line-height:1.125rem;color:var(--mut)}.under{display:block}
.skip{position:absolute;left:1rem;top:-4rem;z-index:3;background:var(--bg);padding:.5rem .75rem}.skip:focus{top:.75rem}

header{display:flex;align-items:center;gap:.75rem;min-height:3.25rem;padding:.5rem 1rem;padding-left:max(1rem,env(safe-area-inset-left));padding-right:max(1rem,env(safe-area-inset-right));background:var(--bg)}
.home{flex:none;display:grid;place-items:center;min-width:2rem;min-height:2rem}.home img{display:block;width:1.75rem;height:1.75rem}
.names{flex:1;min-width:0}
h1{font-size:.9375rem;font-weight:600;line-height:1.375rem;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:1;overflow:hidden}
.by{display:flex;align-items:center;gap:.375rem;font-size:.8125rem;line-height:1.125rem;color:var(--mut)}.by b{font-weight:500;color:var(--ink)}
.by>span:last-child{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.av{flex:none;display:grid;place-items:center;width:1rem;height:1rem;border-radius:50%;overflow:hidden;background:var(--hov);color:var(--ink);font-size:.5625rem;font-weight:600;line-height:1}.av img{width:100%;height:100%;object-fit:cover;display:block}
.open,.go{flex:none;font-size:.875rem;font-weight:500;line-height:1.25rem;padding:.375rem .75rem;border-radius:.5rem;background:var(--up);white-space:nowrap}.open:hover{background:var(--hov)}
.me{flex:none;display:grid;place-items:center;width:2rem;height:2rem}.me .av{width:1.75rem;height:1.75rem;font-size:.75rem}
@media (min-width:40em) and (min-height:30em){header{position:sticky;top:0;z-index:2}}

.menu{padding:.75rem;width:min(20rem,100vw - 1.5rem);color:inherit}
@supports selector(:popover-open){.menu{position:fixed;inset:3.5rem .75rem auto auto;margin:0;max-height:calc(100dvh - 4.5rem);overflow:auto;background:var(--bg);border:1px solid var(--line);border-radius:.75rem;box-shadow:0 .5rem 1.5rem var(--shade)}}
@media (max-width:30em){@supports selector(:popover-open){.menu{inset:auto .75rem max(.75rem,env(safe-area-inset-bottom)) .75rem;width:auto}}}
.menu::backdrop{background:transparent}
.menu a,.menu nav a{display:block;padding:.5rem .75rem;border-radius:.5rem;text-decoration:none;font-size:.875rem;line-height:1.25rem}.menu a:hover{background:var(--up)}
.menu p{padding:.25rem .75rem}.menu code{display:block;user-select:all;color:var(--ink);padding-top:.125rem}.menu hr{margin:.5rem .75rem}

main{max-width:46.5rem;margin:0 auto;padding:1.5rem 1.5rem 5rem}
.turn+.turn{margin-top:2rem}.turn{content-visibility:auto;contain-intrinsic-size:auto 20rem;padding:0 .25rem;margin-inline:-.25rem}
.summary{margin-bottom:1.5rem}
.ask{display:flex;flex-direction:column;align-items:flex-end;gap:.5rem;padding-bottom:1rem}
.bubble{max-width:min(84%,36.5rem);background:var(--up);border-radius:1rem;padding:.5rem 1rem}
.typed{white-space:pre-wrap}
.long .typed{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:14;overflow:hidden}.long:has(input:checked) .typed{display:block}
.long label{display:inline-block;margin-top:.375rem;padding:.25rem 0;font-size:.875rem;color:var(--mut);cursor:pointer}.long label:hover{color:var(--ink)}
.on,.long input:checked+label .off{display:none}.long input:checked+label .on{display:inline}.long input:focus-visible+label{outline:2px solid var(--run);outline-offset:2px;border-radius:.375rem}
.part+.part,.work+.part{margin-top:1rem}.part>*+*{margin-top:.5rem}.part>*+:is(.code,.table,blockquote),.part>:is(.code,.table,blockquote)+*{margin-top:.75rem}main>.work{margin-top:1.5rem}
.end{margin-top:.75rem;font-size:.875rem;color:var(--mut)}.end.bad{color:var(--bad)}

summary{list-style:none;cursor:pointer;display:flex;align-items:center;gap:.5rem;min-height:1.75rem;width:fit-content;max-width:100%;font-size:.875rem;line-height:1.25rem;color:var(--mut)}summary::-webkit-details-marker{display:none}summary:hover{color:var(--ink)}
.chev{transition:transform .12s}details[open]>summary>.chev{transform:rotate(90deg)}
.steps,.paths{margin:.25rem 0 .75rem}.line{display:flex;align-items:center;gap:.5rem;min-height:1.75rem;color:var(--mut);font-size:.875rem;line-height:1.25rem}
.what{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}details[open]>.line .what{white-space:normal}
.i.bad{color:var(--bad)}.i.good{color:var(--fin)}
.step details>:not(summary){margin:.25rem 0 .5rem 1.375rem}.said{margin:.5rem 0;color:var(--mut);font-size:.875rem;line-height:1.375rem}.said>*+*{margin-top:.5rem}.said .code{margin-block:.5rem}
.paths li{padding:.25rem 0}

.part h3,.part h4,.part h5,.part h6,.said :is(h3,h4,h5,h6){font-weight:600;letter-spacing:-.0125em}
.h1{font-size:1.25rem;line-height:1.6875rem}.h2{font-size:1.125rem;line-height:1.5625rem}.h3{font-size:1rem;line-height:1.5rem}.h4,.h5,.h6{font-size:.9375rem;line-height:1.4375rem}
.part>*+:is(h3,h4,h5,h6){margin-top:1.25rem}
.part>:is(ul,ol):not([class]),blockquote>:is(ul,ol),li>:is(ul,ol):not([class]),.row>:is(ul,ol),.said>:is(ul,ol){padding-left:1.375rem}
.part>ul:not([class]),li>ul:not([class]),blockquote>ul,.row>ul,.said>ul{list-style:disc}ol:not([class]){list-style:decimal}li::marker{color:var(--mut)}
.part li+li{margin-top:.25rem}.part li>:is(ul,ol,p,pre)+*,.part li>:is(ul,ol,pre){margin-top:.25rem}
blockquote{color:var(--mut);padding-left:1.375rem}blockquote>*+*{margin-top:.5rem}
hr{border:0;border-top:1px solid var(--line);margin-block:1rem}
strong,.strong{font-weight:600}:not(pre)>code{background:var(--up);border-radius:.25rem;padding:.0625rem .25rem}
.code{background:var(--up);border-radius:.75rem;padding:.75rem 1rem;overflow-x:auto;white-space:pre;overflow-wrap:normal;tab-size:4}
.out{max-height:20rem;overflow:auto;color:var(--mut)}
.table{overflow-x:auto}table{border-collapse:collapse;font-size:.875rem;line-height:1.25rem}th,td{text-align:left;vertical-align:top;padding:.5rem 1.25rem .5rem 0;border-bottom:1px solid var(--line);min-width:4rem;overflow-wrap:break-word}th{font-weight:600}.r{text-align:right}

.head{font-weight:600;line-height:1.375rem}.title{font-size:.875rem;font-weight:560;line-height:1.25rem}.count{font-weight:400;color:var(--mut)}
.callout{display:flex;gap:.5rem;font-size:.875rem;line-height:1.25rem}.dot{flex:none;width:.4375rem;height:.4375rem;margin-top:.4375rem;border-radius:50%;background:var(--mut)}.dot.warn{background:var(--warn)}.dot.good{background:var(--fin)}.dot.bad{background:var(--bad)}.row{min-width:0}.row>*+*{margin-top:.5rem}
.todo-list li,.part li.todo{display:flex;gap:.5rem;font-size:.875rem;line-height:1.25rem}.todo-list li+li{margin-top:.5rem}.quiet{color:var(--mut)}li.todo{margin-left:-1.375rem}.todo>div,.todo-list div{min-width:0}
.disc{flex:none;display:grid;place-items:center;width:1rem;height:1rem;margin-top:.125rem;border-radius:50%;border:1.5px solid color-mix(in srgb,var(--mut) 60%,transparent)}.disc .i{width:.75rem;height:.75rem;color:inherit}
.disc.done{border:0;color:var(--fin);background:color-mix(in srgb,var(--fin) 18%,transparent)}.disc.failed{border:0;color:var(--bad);background:color-mix(in srgb,var(--bad) 18%,transparent)}.disc.skipped::after{content:"";width:.375rem;height:1.5px;background:var(--mut)}.disc.now{border-color:var(--run)}
.ran{display:flex;flex-wrap:wrap;align-items:center;gap:0 .5rem;font-size:.875rem}.ran .i{width:1rem;height:1rem}.cmd{color:var(--mut)}.ran .cmd{background:none;padding:0}
.fails{padding-left:1.5rem}.fails li{padding:.25rem 0}.why{white-space:pre-wrap;color:var(--mut);max-height:20rem;overflow:auto}
.files li{display:flex;gap:.5rem;align-items:baseline;min-height:1.75rem}.mark{flex:none;width:.625rem;font:.8125rem/1.25rem ui-monospace,Menlo,monospace;color:var(--mut)}.plus{color:var(--fin)}.minus{color:var(--bad)}
.file{display:flex;gap:.75rem;align-items:center;min-height:2rem}.file .path{min-width:0}.counts{flex:none;display:flex;gap:.5rem;font-size:.8125rem;font-variant-numeric:tabular-nums}
.diff{padding:.5rem 0}.diff>div{width:max-content;min-width:100%}.diff span{display:block;padding:0 1rem}.add{background:color-mix(in srgb,var(--fin) 13%,transparent)}.del{background:color-mix(in srgb,var(--bad) 13%,transparent)}
figure img{display:block;max-width:100%;height:auto;border-radius:.75rem}figure .small{margin-top:.5rem}
.away{display:flex;gap:.5rem;font-size:.875rem;line-height:1.25rem}.away .i{width:1rem;height:1rem;margin-top:.125rem}
.stats{display:flex;flex-wrap:wrap;gap:.75rem 1.5rem}.part .stats li{margin:0}.big{font-weight:600}
.chart li{display:grid;grid-template-columns:minmax(4rem,9.375rem) 1fr minmax(4rem,auto);gap:.75rem;align-items:center;min-height:1.5rem;font-size:.875rem;line-height:1.25rem}.name{color:var(--mut)}.bar{width:100%;height:.5rem;display:block}.bar rect{fill:var(--run)}
.part :is(.chart,.commits,.flow,.files) li{margin:0}
.commits li{display:flex;gap:.75rem;align-items:baseline;min-height:1.75rem;font-size:.875rem}.commits .hash{background:none;padding:0;color:var(--mut)}.msg{flex:1;min-width:0}
.flow li{min-height:1.75rem;font-size:.875rem}.flow .i{vertical-align:-.125rem;margin-inline:.125rem}
.sides{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(12rem,100%),1fr));gap:1rem 1.5rem;font-size:.875rem;line-height:1.25rem}.sides ul{margin-top:.375rem}.sides li{margin-top:.375rem}
.places li{padding:.25rem 0;font-size:.875rem}

.alone{max-width:22rem;margin:min(20vh,9rem) auto 0}.alone h1{display:block;font-size:1.25rem;line-height:1.6875rem;letter-spacing:-.0125em}.alone p{margin-top:.25rem;color:var(--mut)}.alone .wrong{color:var(--bad);margin-top:.75rem}
.alone form{display:flex;gap:.5rem;margin-top:1.25rem}.alone input{flex:1;min-width:0;font:inherit;font-size:max(1rem,16px);color:inherit;background:var(--up);border:1px solid var(--line);border-radius:.5rem;padding:.5rem .75rem}.go{background:var(--ink);color:var(--bg);padding:.5rem 1rem}

@media (max-width:40em){.by{align-items:flex-start}.by>span:last-child{white-space:normal}main{padding:.75rem 1rem 4rem}.bubble{max-width:90%}h1{-webkit-line-clamp:2}header{flex-wrap:wrap;gap:.25rem .625rem}.names{display:contents}h1{flex:1;min-width:0}.by{order:5;flex-basis:100%}}
@media (max-width:23em){h1{order:4;flex-basis:100%}.home{margin-right:auto}}
@media (pointer:coarse){summary,.line,.long label{min-height:2.75rem}.long label{display:inline-flex;align-items:center}.step+.step .line{border:0}.open,.go{min-height:2.75rem}.me,.home{min-width:2.75rem;min-height:2.75rem}.menu a{padding-block:.75rem}}
@media (prefers-reduced-motion:reduce){.chev{transition:none}}
@media print{header{position:static}.open,.me,.skip{display:none}.turn{content-visibility:visible}}
"#;

/// The app's line icons this page uses (apps/native/src/icons.rs).
pub(super) const ICONS: &str = r#"<svg class="sprite" aria-hidden="true"><symbol id="check" viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></symbol><symbol id="x" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></symbol><symbol id="chev" viewBox="0 0 24 24"><path d="M9 6l6 6-6 6"/></symbol><symbol id="dot" viewBox="0 0 24 24"><circle cx="12" cy="12" r="2.5"/></symbol><symbol id="pic" viewBox="0 0 24 24"><path d="M4 5h16v14H4zM4 16l4.5-4.5 4 4 2.5-2.500 5 5M15.5 9h.01"/></symbol></svg>"#;
