//! The signed-in app's stylesheet (wisp's own tokens and rows), exactly as v1 `grid/pages.js` wrote it.

/// Inlined in every app page.
pub(super) const APP_CSS: &str = r#"
:root{--bg:#fff;--bg-2:#f3f3f2;--surface:#fff;--surface-2:#f9f9f8;--ink:#171717;--ink-2:#3d3d3d;--muted:#6e6e6e;--faint:#a3a3a3;--line:#ebebea;--line-2:#dcdcda;--accent:#2f5bea;--accent-soft:rgba(47,91,234,.08);--good:#18794e;--warn:#a35c00;--bad:#cd2b31;
--shadow-2:0 1px 2px rgba(0,0,0,.04),0 10px 30px -12px rgba(0,0,0,.14);--sans:-apple-system,BlinkMacSystemFont,'SF Pro Text','Inter','Segoe UI',system-ui,sans-serif;--mono:ui-monospace,'SF Mono','JetBrains Mono',Menlo,Consolas,monospace;color-scheme:light}
@media (prefers-color-scheme:dark){:root{--bg:#111;--bg-2:#1e1e1e;--surface:#171717;--surface-2:#1a1a1a;--ink:#ededed;--ink-2:#c7c7c7;--muted:#8f8f8f;--faint:#5e5e5e;--line:#262626;--line-2:#333;--accent:#6d8dff;--accent-soft:rgba(109,141,255,.12);--good:#4cc38a;--warn:#f0a33a;--bad:#ff6369;--shadow-2:0 1px 2px rgba(0,0,0,.3),0 10px 30px -12px rgba(0,0,0,.6);color-scheme:dark}img.mono{filter:invert(1)}}
*{box-sizing:border-box}html,body{margin:0}body{background:var(--bg);color:var(--ink);font:14px/1.5 var(--sans);-webkit-font-smoothing:antialiased}
a{color:inherit}p{margin:0}h1,h2,h3{margin:0;letter-spacing:-.01em}svg{flex:none}
.top{position:sticky;top:0;z-index:10;display:flex;align-items:center;gap:12px;height:56px;padding:0 24px;background:color-mix(in srgb,var(--bg) 88%,transparent);backdrop-filter:blur(10px);border-bottom:1px solid var(--line)}
.brand{display:flex;align-items:center;gap:8px;font-weight:650;font-size:16px;text-decoration:none;letter-spacing:-.02em}
.mark{width:24px;height:13px;flex:none;background:linear-gradient(90deg,var(--ink) 72%,var(--accent) 90%);-webkit-mask:url("data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 45 24%22%3E%3Cpath d=%22M1.1,7L1.6,6.9L1.8,7.1L2.1,7.4L2.5,7.9L2.9,8.8L3.2,9.8L3.6,11L3.9,12.4L4.3,13.8L4.7,15.4L5.1,17L5.6,18.6L5.9,19.7L6.5,20.7L7.1,21.6L7.9,22.4L9,23L10.2,23.3L11.5,23.3L12.7,22.9L13.7,22.2L14.7,21.3L15.5,20.2L16.2,19L16.8,17.9L17.3,16.6L17.9,15.3L18.4,14L19,12.7L19.5,11.5L20,10.3L20.5,9.4L20.9,8.7L21.1,8.4L20.9,8.5L19.9,8.7L18.8,8.5L18.6,8.3L18.8,8.6L19.1,9.3L19.5,10.2L19.9,11.4L20.4,12.6L20.9,14L21.4,15.3L21.9,16.7L22.4,18L23,19.1L23.7,20.4L24.6,21.5L25.6,22.4L26.8,23.1L28.2,23.5L29.6,23.5L30.9,23L32,22.3L32.8,21.4L33.5,20.3L34.1,19.1L34.5,17.9L34.9,16.4L35.2,14.9L35.5,13.4L35.6,11.8L35.7,10.4L35.7,8.9L35.6,7.6L35.3,6.3L35,5.1L34.4,4L33.6,3.1L32.6,2.6L31.6,2.4L30.7,2.6L30,3.1L29.6,3.8L29.4,4.5L29.5,5.3L29.9,6L30.3,6.7L31,7.2L31.9,7.7L33,8L34.2,8.1L35,8L35.8,7.9L36.6,7.8L37.3,7.6L37.9,7.3L38.6,7L39.2,6.6L39.8,6.2L40.3,5.8L40.8,5.4L41.3,4.9L41.7,4.4L41.8,4.2L41.9,3.8L41.8,3.5L41.6,3.3L41.3,3.1L41,3.1L40.7,3.1L40.4,3.3L40,3.8L39.6,4.2L39.2,4.5L38.8,4.9L38.3,5.2L37.8,5.5L37.3,5.8L36.7,6L36.1,6.2L35.5,6.3L34.9,6.4L34.2,6.4L33.2,6.3L32.5,6.1L31.9,5.8L31.6,5.5L31.3,5.2L31.3,4.9L31.3,4.6L31.4,4.5L31.4,4.5L31.4,4.5L31.5,4.6L31.6,4.6L31.9,4.9L32.2,5.4L32.4,6L32.5,6.8L32.5,7.7L32.4,8.8L32.2,10L32,11.3L31.6,12.6L31.2,13.9L30.7,15.1L30.2,16.4L29.8,17.2L29.4,17.8L29.1,18.2L28.8,18.4L28.7,18.4L28.8,18.4L29,18.3L29,18.3L29,18.2L28.8,18L28.4,17.5L28.1,16.6L27.7,15.7L27.3,14.6L26.9,13.4L26.5,12.1L26.1,10.7L25.6,9.4L25.2,8L24.7,6.8L24.1,5.6L23.3,4.4L22,3.3L19.9,2.7L17.8,3.3L16.6,4.4L15.8,5.5L15.1,6.7L14.6,7.9L14,9.3L13.5,10.7L13.1,12L12.6,13.4L12.2,14.7L11.8,15.8L11.5,16.7L11.1,17.6L10.8,18.2L10.5,18.5L10.4,18.6L10.4,18.7L10.5,18.7L10.6,18.7L10.5,18.8L10.3,18.6L10,18.3L9.7,17.8L9.3,17.2L8.7,15.7L8.1,14.2L7.4,12.8L6.8,11.4L6.2,10L5.6,8.8L5,7.7L4.3,6.7L3.5,5.9L2.7,5.3L1.6,5.1L0.7,5.4L0.4,5.5L0.2,5.7L0.1,6L0.1,6.3L0.2,6.6L0.5,6.9L0.8,7Z%22/%3E%3Cpath d=%22M7.5,20.9a2.3,2.3 0 1 0 4.6,0a2.3,2.3 0 1 0 -4.6,0M8,21a2.3,2.3 0 1 0 4.7,0a2.3,2.3 0 1 0 -4.7,0M8.6,21a2.4,2.4 0 1 0 4.7,0a2.4,2.4 0 1 0 -4.7,0M9.1,20.7a2.4,2.4 0 1 0 4.8,0a2.4,2.4 0 1 0 -4.8,0M15.8,6.4a3,3 0 1 0 6,0a3,3 0 1 0 -6,0M16.4,5.9a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M16.9,5.7a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M17.4,5.9a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M17.9,6.4a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M25.3,20.7a2.6,2.6 0 1 0 5.3,0a2.6,2.6 0 1 0 -5.3,0M25.9,20.9a2.6,2.6 0 1 0 5.2,0a2.6,2.6 0 1 0 -5.2,0M26.6,20.9a2.6,2.6 0 1 0 5.2,0a2.6,2.6 0 1 0 -5.2,0M27.3,20.7a2.5,2.5 0 1 0 5.1,0a2.5,2.5 0 1 0 -5.1,0M30,3.5a1.1,1.1 0 1 0 2.1,0a1.1,1.1 0 1 0 -2.1,0M29.7,3.8a1,1 0 1 0 2,0a1,1 0 1 0 -2,0%22/%3E%3Ccircle cx=%2242.4%22 cy=%222.5%22 r=%222.6%22/%3E%3C/svg%3E") center/contain no-repeat;mask:url("data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 45 24%22%3E%3Cpath d=%22M1.1,7L1.6,6.9L1.8,7.1L2.1,7.4L2.5,7.9L2.9,8.8L3.2,9.8L3.6,11L3.9,12.4L4.3,13.8L4.7,15.4L5.1,17L5.6,18.6L5.9,19.7L6.5,20.7L7.1,21.6L7.9,22.4L9,23L10.2,23.3L11.5,23.3L12.7,22.9L13.7,22.2L14.7,21.3L15.5,20.2L16.2,19L16.8,17.9L17.3,16.6L17.9,15.3L18.4,14L19,12.7L19.5,11.5L20,10.3L20.5,9.4L20.9,8.7L21.1,8.4L20.9,8.5L19.9,8.7L18.8,8.5L18.6,8.3L18.8,8.6L19.1,9.3L19.5,10.2L19.9,11.4L20.4,12.6L20.9,14L21.4,15.3L21.9,16.7L22.4,18L23,19.1L23.7,20.4L24.6,21.5L25.6,22.4L26.8,23.1L28.2,23.5L29.6,23.5L30.9,23L32,22.3L32.8,21.4L33.5,20.3L34.1,19.1L34.5,17.9L34.9,16.4L35.2,14.9L35.5,13.4L35.6,11.8L35.7,10.4L35.7,8.9L35.6,7.6L35.3,6.3L35,5.1L34.4,4L33.6,3.1L32.6,2.6L31.6,2.4L30.7,2.6L30,3.1L29.6,3.8L29.4,4.5L29.5,5.3L29.9,6L30.3,6.7L31,7.2L31.9,7.7L33,8L34.2,8.1L35,8L35.8,7.9L36.6,7.8L37.3,7.6L37.9,7.3L38.6,7L39.2,6.6L39.8,6.2L40.3,5.8L40.8,5.4L41.3,4.9L41.7,4.4L41.8,4.2L41.9,3.8L41.8,3.5L41.6,3.3L41.3,3.1L41,3.1L40.7,3.1L40.4,3.3L40,3.8L39.6,4.2L39.2,4.5L38.8,4.9L38.3,5.2L37.8,5.5L37.3,5.8L36.7,6L36.1,6.2L35.5,6.3L34.9,6.4L34.2,6.4L33.2,6.3L32.5,6.1L31.9,5.8L31.6,5.5L31.3,5.2L31.3,4.9L31.3,4.6L31.4,4.5L31.4,4.5L31.4,4.5L31.5,4.6L31.6,4.6L31.9,4.9L32.2,5.4L32.4,6L32.5,6.8L32.5,7.7L32.4,8.8L32.2,10L32,11.3L31.6,12.6L31.2,13.9L30.7,15.1L30.2,16.4L29.8,17.2L29.4,17.8L29.1,18.2L28.8,18.4L28.7,18.4L28.8,18.4L29,18.3L29,18.3L29,18.2L28.8,18L28.4,17.5L28.1,16.6L27.7,15.7L27.3,14.6L26.9,13.4L26.5,12.1L26.1,10.7L25.6,9.4L25.2,8L24.7,6.8L24.1,5.6L23.3,4.4L22,3.3L19.9,2.7L17.8,3.3L16.6,4.4L15.8,5.5L15.1,6.7L14.6,7.9L14,9.3L13.5,10.7L13.1,12L12.6,13.4L12.2,14.7L11.8,15.8L11.5,16.7L11.1,17.6L10.8,18.2L10.5,18.5L10.4,18.6L10.4,18.7L10.5,18.7L10.6,18.7L10.5,18.8L10.3,18.6L10,18.3L9.7,17.8L9.3,17.2L8.7,15.7L8.1,14.2L7.4,12.8L6.8,11.4L6.2,10L5.6,8.8L5,7.7L4.3,6.7L3.5,5.9L2.7,5.3L1.6,5.1L0.7,5.4L0.4,5.5L0.2,5.7L0.1,6L0.1,6.3L0.2,6.6L0.5,6.9L0.8,7Z%22/%3E%3Cpath d=%22M7.5,20.9a2.3,2.3 0 1 0 4.6,0a2.3,2.3 0 1 0 -4.6,0M8,21a2.3,2.3 0 1 0 4.7,0a2.3,2.3 0 1 0 -4.7,0M8.6,21a2.4,2.4 0 1 0 4.7,0a2.4,2.4 0 1 0 -4.7,0M9.1,20.7a2.4,2.4 0 1 0 4.8,0a2.4,2.4 0 1 0 -4.8,0M15.8,6.4a3,3 0 1 0 6,0a3,3 0 1 0 -6,0M16.4,5.9a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M16.9,5.7a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M17.4,5.9a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M17.9,6.4a3,3 0 1 0 6.1,0a3,3 0 1 0 -6.1,0M25.3,20.7a2.6,2.6 0 1 0 5.3,0a2.6,2.6 0 1 0 -5.3,0M25.9,20.9a2.6,2.6 0 1 0 5.2,0a2.6,2.6 0 1 0 -5.2,0M26.6,20.9a2.6,2.6 0 1 0 5.2,0a2.6,2.6 0 1 0 -5.2,0M27.3,20.7a2.5,2.5 0 1 0 5.1,0a2.5,2.5 0 1 0 -5.1,0M30,3.5a1.1,1.1 0 1 0 2.1,0a1.1,1.1 0 1 0 -2.1,0M29.7,3.8a1,1 0 1 0 2,0a1,1 0 1 0 -2,0%22/%3E%3Ccircle cx=%2242.4%22 cy=%222.5%22 r=%222.6%22/%3E%3C/svg%3E") center/contain no-repeat}
.chipx{display:inline-flex;align-items:center;font:500 12px var(--sans);padding:2px 8px;border-radius:99px;color:var(--accent);background:var(--accent-soft);letter-spacing:0}
.top .me{margin-left:auto;display:flex;align-items:center;gap:10px;font-size:13px;color:var(--muted);min-width:0}.top .me a{display:flex;align-items:center;gap:10px;text-decoration:none;min-width:0}.top .who{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:200px}
.top.wide{padding:0 max(24px,calc((100% - 1120px)/2))}
.navt{display:flex;align-self:stretch;gap:4px;margin-left:8px}.navt a{display:flex;align-items:center;position:relative;padding:0 10px;font-size:13px;font-weight:500;color:var(--muted);text-decoration:none}.navt a:hover{color:var(--ink)}.navt a[aria-current]{color:var(--ink)}.navt a[aria-current]::after{content:'';position:absolute;left:10px;right:10px;bottom:-1px;height:1px;background:var(--ink)}
.av{width:26px;height:26px;border-radius:50%;background:var(--bg-2);display:grid;place-items:center;font-weight:600;font-size:12.5px;color:var(--ink);overflow:hidden}.av img{width:100%;height:100%}
.main{max-width:760px;margin:0 auto;padding:36px 24px 72px}.main.wide{max-width:1168px;padding-top:28px}
.h1{font-size:24px;font-weight:650;letter-spacing:-.02em}.sub{margin-top:4px;color:var(--muted)}
.primary{display:inline-flex;align-items:center;justify-content:center;gap:7px;height:36px;padding:0 15px;border-radius:10px;border:0;background:var(--ink);color:var(--bg);font:550 13px var(--sans);text-decoration:none;cursor:pointer}.primary:hover{opacity:.86}.primary svg{width:15px;height:15px}
.ghost{display:inline-flex;align-items:center;gap:6px;height:32px;padding:0 11px;border-radius:9px;border:1px solid transparent;background:transparent;color:var(--ink-2);font:500 13px var(--sans);text-decoration:none;cursor:pointer}.ghost:hover{background:var(--bg-2)}.ghost.danger{color:var(--bad)}.ghost.line{border-color:var(--line-2)}.ghost svg{width:14px;height:14px}
.state{display:flex;align-items:center;gap:8px;font-weight:600}.state i{width:9px;height:9px;border-radius:50%;background:var(--faint)}
.state.running i{background:var(--good);box-shadow:0 0 0 4px color-mix(in srgb,var(--good) 18%,transparent)}.state.starting i,.state.stopping i,.state.queued i{background:var(--warn);animation:blink 1.1s infinite}
@keyframes blink{50%{opacity:.35}}
.w-ic{flex:none;width:34px;height:34px;border-radius:10px;display:grid;place-items:center;background:var(--bg-2);color:var(--muted)}.w-ic svg{width:18px;height:18px}.w-ic.cloud{background:var(--accent-soft);color:var(--accent)}
.w{display:flex;align-items:flex-start;gap:12px;padding:14px}.group>.w+.w{border-top:1px solid var(--line)}
.w-tx{flex:1;min-width:0;display:flex;flex-direction:column;gap:3px}.w-tx small{color:var(--muted);font-size:12.5px;line-height:1.45}
.pill{flex:none;font-size:11.5px;font-weight:550;padding:1px 8px;border-radius:99px;border:1px solid var(--line-2);color:var(--muted);white-space:nowrap}.pill.cloud{color:var(--accent);border-color:color-mix(in srgb,var(--accent) 35%,var(--line))}
.primary.off{opacity:.45;cursor:default}
.steps{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:14px}
.steps li{display:flex;gap:10px}.steps .n{flex:none;width:22px;height:22px;border-radius:50%;display:grid;place-items:center;background:var(--ink);color:var(--bg);font-size:11.5px;font-weight:600}
.steps li>div{flex:1;min-width:0}.steps b{font-size:13px}.steps p{margin-top:2px;color:var(--muted);font-size:12.5px;line-height:1.45}.steps a{color:var(--accent)}.steps .copy{max-width:520px}.steps code{font:11.5px var(--mono);white-space:nowrap;padding:1px 4px;border-radius:4px;background:var(--bg-2);color:var(--ink)}
.how{display:none;position:relative;grid-column:1/-1;padding:16px;border:1px solid var(--line);border-radius:12px;background:var(--surface-2)}.add[open]+.how{display:block}
.how>input{position:absolute;opacity:0;pointer-events:none}.seg{display:inline-flex;gap:2px;margin:0 0 14px;padding:2px;border-radius:9px;border:1px solid var(--line);background:var(--bg-2)}
.seg label{display:flex;align-items:center;gap:6px;height:28px;padding:0 11px;border-radius:7px;font-size:12.5px;font-weight:550;color:var(--muted);cursor:pointer;white-space:nowrap}.seg svg{width:14px;height:14px}.seg label:hover{color:var(--ink)}
#addCli:checked~.seg [for=addCli],#addApp:checked~.seg [for=addApp]{background:var(--surface);color:var(--ink);box-shadow:0 1px 2px rgba(0,0,0,.08),0 0 0 1px var(--line)}
#addCli:focus-visible~.seg [for=addCli],#addApp:focus-visible~.seg [for=addApp]{outline:2px solid var(--accent);outline-offset:1px}
#addCli:checked~.p-app,#addApp:checked~.p-cli{display:none}
h2.sec .n{font-weight:400;font-size:12.5px;color:var(--muted);margin-left:6px;font-variant-numeric:tabular-nums}.hint{margin:-6px 0 12px;color:var(--muted);font-size:12.5px}
h2.sec{margin:36px 0 12px;font-size:14px;font-weight:600;color:var(--ink);scroll-margin-top:72px}
.group{border:1px solid var(--line);border-radius:12px;background:var(--surface-2)}
.r{display:flex;align-items:center;gap:12px;padding:12px 14px}.r+.r{border-top:1px solid var(--line)}
.r .ic{width:32px;height:32px;border-radius:9px;display:grid;place-items:center;background:var(--bg-2);color:var(--muted)}.r .ic svg,.r .ic img{width:17px;height:17px}
.r .tx{flex:1;min-width:0}.r .tx b{font-weight:600;font-size:13px;overflow-wrap:anywhere}.r .tx small{display:block;color:var(--muted);font-size:12.5px;overflow:hidden;text-overflow:ellipsis}
.copy{margin-top:10px;display:flex;align-items:center;gap:6px;height:30px;padding:0 6px 0 10px;border-radius:8px;border:1px solid var(--line-2);background:var(--surface);font:11.5px var(--mono);color:var(--ink);cursor:pointer;width:100%}.copy span{flex:1;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.copy svg{width:13px;height:13px;color:var(--muted)}
.logos{display:flex;gap:6px;align-items:center}.logos img,.logos svg{width:16px;height:16px}
/* Home (docs/ux/2026-11-18-grid.md): one list of your machines, Open on the row and the rest in its ⋯; + Add; your
   links; Getting started while it's new; the rest folded. */
.hi{margin:4px 0 6px}.block{margin-top:22px}
.sec-row{display:flex;align-items:center;gap:12px;margin:24px 0 12px}.sec-row h2.sec{margin:0;flex:1;min-width:0}
.ml{border:1px solid var(--line);border-radius:12px;background:var(--surface-2)}
.mrow{display:flex;align-items:center;gap:12px;min-width:0;padding:12px 14px}.mrow+.mrow{border-top:1px solid var(--line)}
.m-tx{flex:1;min-width:0}.m-tx b{display:block;font-size:13.5px;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.m-tx small{display:block;margin-top:1px;color:var(--muted);font-size:12.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.dot{display:inline-block;width:7px;height:7px;margin-right:6px;border-radius:50%;background:var(--faint);vertical-align:1px}.dot.running{background:var(--good)}.dot.starting,.dot.stopping,.dot.queued{background:var(--warn);animation:blink 1.1s infinite}
.m-acts{flex:none;display:flex;align-items:center;gap:6px}.m-acts .primary,.m-acts .ghost{height:32px;padding:0 12px}.m-acts .primary{min-width:84px}
.lnk{padding:0;border:0;background:none;color:var(--accent);font:inherit;cursor:pointer;text-decoration:underline;text-underline-offset:2px}
.pop{position:relative}.pop>summary{list-style:none;cursor:pointer}.pop>summary::-webkit-details-marker{display:none}
.more{width:32px;height:32px;border-radius:9px;display:grid;place-items:center;color:var(--muted);font-size:17px;line-height:1;letter-spacing:1px}.more:hover,.pop[open]>.more{background:var(--bg-2);color:var(--ink)}.more:focus-visible,.pop>summary:focus-visible{outline:2px solid var(--accent);outline-offset:1px}
.menu{position:absolute;right:0;top:calc(100% + 6px);z-index:20;min-width:240px;max-width:min(320px,calc(100vw - 32px));padding:5px;border:1px solid var(--line-2);border-radius:12px;background:var(--surface);box-shadow:var(--shadow-2)}
.menu form{display:block}.mi{display:flex;align-items:flex-start;gap:10px;width:100%;padding:8px 10px;border:0;border-radius:8px;background:none;color:var(--ink);font:13px var(--sans);text-align:left;text-decoration:none;cursor:pointer}.mi:hover,.mi:focus-visible{background:var(--bg-2);outline:none}
.mi>svg{width:15px;height:15px;margin-top:2px;color:var(--muted)}.mi div{min-width:0}.mi span{display:block;white-space:nowrap}.mi small{display:block;color:var(--muted);font-size:12px;line-height:1.4}.mi.danger,.mi.danger>svg{color:var(--bad)}.mi.armed{background:var(--bad);color:#fff}.mi.armed>svg,.mi.armed small{color:#fff}
.mi.note{cursor:default;flex-direction:column;gap:2px;border-top:1px solid var(--line);border-radius:0;margin-top:4px;padding-top:9px}.mi.note:hover{background:none}
.mi .pill{display:inline-flex;margin-left:6px;vertical-align:1px}
.add-pop>summary{height:32px}.add-pop .menu{min-width:280px}
.add{display:none}.add[open]+.how{display:block}.how{margin-top:12px;scroll-margin-top:72px}.how-head{display:flex;align-items:center;margin:-4px 0 12px}.how-head b{flex:1;font-size:13.5px}.how-head .m-x{position:static}
.links>input{position:absolute;opacity:0;pointer-events:none}.links .seg{margin:0}.links .seg .n{margin-left:4px;color:var(--faint);font-weight:500}
#lnApps:checked~.sec-row [for=lnApps],#lnShares:checked~.sec-row [for=lnShares]{background:var(--surface);color:var(--ink);box-shadow:0 1px 2px rgba(0,0,0,.08),0 0 0 1px var(--line)}
#lnApps:focus-visible~.sec-row [for=lnApps],#lnShares:focus-visible~.sec-row [for=lnShares]{outline:2px solid var(--accent);outline-offset:1px}
#lnApps:checked~.p-shares,#lnShares:checked~.p-apps{display:none}
.start{margin-top:24px;padding:12px 14px;border:1px solid var(--line);border-radius:12px;background:var(--surface)}
.s-head{display:flex;align-items:center;gap:12px}.s-head b{font-size:13px;white-space:nowrap}.s-head .ghost{height:32px}.s-head .m-x{position:static;flex:none}
.bar{flex:1;min-width:40px;height:6px;border-radius:3px;background:var(--bg-2);overflow:hidden}.bar i{display:block;width:var(--p);height:100%;border-radius:3px;background:var(--accent)}
.s-next{color:var(--muted);font-size:12.5px;white-space:nowrap}
.s-steps{list-style:none;margin:10px 0 0;padding:0;display:flex;flex-wrap:wrap;gap:6px 16px;color:var(--muted);font-size:12.5px}.s-steps li{display:flex;align-items:center;gap:5px}.s-steps li::before{content:'';width:7px;height:7px;border-radius:50%;border:1.5px solid var(--line-2)}.s-steps li.done{color:var(--good)}.s-steps li.done::before{display:none}.s-steps svg{width:13px;height:13px}
.ideas{margin-top:28px}.ideas>summary{display:inline-flex;align-items:center;gap:7px;color:var(--muted);font-size:13px;font-weight:500;cursor:pointer;list-style:none}.ideas>summary::-webkit-details-marker{display:none}.ideas>summary:hover,.ideas[open]>summary{color:var(--ink)}.ideas>summary svg{width:15px;height:15px}
.ideas ul{list-style:none;margin:12px 0 0;padding:0;border:1px solid var(--line);border-radius:12px;background:var(--surface-2)}.ideas li{position:relative;display:flex;align-items:center;gap:12px;padding:12px 14px}.ideas li+li{border-top:1px solid var(--line)}
.ideas li>div:not(.i-go){flex:1;min-width:0}.ideas b{font-size:13px;font-weight:600}.ideas p{margin-top:1px;color:var(--muted);font-size:12.5px;line-height:1.45}.i-go{flex:none;display:flex;align-items:center;gap:12px}
.ghost.quiet{color:var(--muted)}.ghost.quiet:hover{color:var(--bad)}.ghost.armed,.ghost.armed:hover{color:#fff;background:var(--bad);border-color:var(--bad)}
.t-go{display:inline-flex;align-items:center;gap:5px;padding:0;border:0;background:none;color:var(--ink);font:500 12.5px var(--sans);text-decoration:none;cursor:pointer;white-space:nowrap}.t-go svg{width:13px;height:13px;color:var(--muted);transition:transform .15s}.ideas li:hover .t-go svg{transform:translateX(2px)}.t-go::after{content:'';position:absolute;inset:0;border-radius:12px}.t-go:focus-visible{outline:none}.t-go:focus-visible::after{outline:2px solid var(--accent);outline-offset:2px}
.t-on{display:inline-flex;align-items:center;gap:5px;min-width:0;color:var(--good);font-size:12.5px;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.t-on svg{width:13px;height:13px}
/* Account: who you are and the way round on the left, one column of what you can change. */
.acct{display:grid;grid-template-columns:220px minmax(0,1fr);gap:48px;align-items:start}.a-side{position:sticky;top:84px;min-width:0}.a-who{display:flex;align-items:center;gap:10px;min-width:0}.a-who .av{flex:none;width:36px;height:36px;font-size:14px}.a-who div{min-width:0}.a-who b,.a-who small{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.a-who b{font-size:13px;font-weight:600}.a-who small{color:var(--muted);font-size:12.5px}
.a-nav{margin-top:18px;display:flex;flex-direction:column;gap:2px}.a-nav a{padding:6px 10px;margin-left:-10px;border-radius:8px;font-size:13px;color:var(--muted);text-decoration:none}.a-nav a:hover{background:var(--bg-2);color:var(--ink)}
.a-main{min-width:0;max-width:720px}.a-main h2.sec:first-of-type{margin-top:24px}
.key-f .input{flex:1;height:32px;font:13px var(--sans);letter-spacing:0;text-transform:none}.key-f .ghost{flex:none}
.new-key{background:var(--accent-soft);border-radius:12px 12px 0 0}.new-key .ic{color:var(--accent)}.new-key .key{display:block;margin-top:6px;padding:6px 8px;border-radius:8px;background:var(--surface);font:12.5px var(--mono);overflow-wrap:anywhere;user-select:all}.new-key .primary{flex:none;height:32px}
.tx code{font:11.5px var(--mono);padding:1px 4px;border-radius:4px;background:var(--bg-2)}
.danger-zone{margin-top:36px}.danger-zone>summary{display:flex;align-items:baseline;gap:10px;cursor:pointer;list-style:none}.danger-zone>summary::-webkit-details-marker{display:none}.danger-zone>summary h2.sec{margin:0}.danger-zone>summary small{color:var(--muted);font-size:12.5px}.danger-zone>summary::after{content:'›';margin-left:auto;color:var(--muted);transition:transform .15s}.danger-zone[open]>summary::after{transform:rotate(90deg)}.danger-zone[open]>summary{margin-bottom:12px}.danger-zone .group{border-color:color-mix(in srgb,var(--bad) 30%,var(--line))}
.flash{margin:0 0 18px;padding:10px 14px;border-radius:10px;border:1px solid var(--line-2);background:var(--surface-2);font-size:13.5px}.flash.bad{color:var(--bad);border-color:color-mix(in srgb,var(--bad) 35%,var(--line))}.flash.warn{color:var(--warn);border-color:color-mix(in srgb,var(--warn) 35%,var(--line))}
.code{font:600 30px/1 var(--mono);letter-spacing:.14em;text-align:center;padding:22px;border:1px dashed var(--line-2);border-radius:12px;background:var(--surface-2);margin:18px 0}
.input{width:100%;height:40px;border-radius:10px;border:1px solid var(--line-2);background:var(--surface);color:var(--ink);padding:0 12px;font:15px var(--sans);letter-spacing:0}.input.code{font:15px var(--mono);letter-spacing:.08em;text-transform:uppercase}
.input:focus{outline:none;border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-soft)}
.narrow{max-width:440px}
.wait-row{margin-top:18px;display:flex;align-items:center;gap:10px;padding:12px 14px;border:1px solid var(--line);border-radius:12px;background:var(--surface-2);font-size:13px}.wait-row .dot{flex:none;margin:0}
.acts{margin-top:16px;display:flex;flex-wrap:wrap;gap:8px}.fold{margin-top:18px;color:var(--muted);font-size:13px}.fold>summary{cursor:pointer}.fold .sub{margin-top:8px}.fold code,.sub code{font:12px var(--mono);padding:1px 4px;border-radius:4px;background:var(--bg-2);color:var(--ink)}
.center{text-align:center}.orb{width:46px;height:46px;border-radius:50%;margin:10px auto 22px;background:radial-gradient(circle at 35% 35%,#c7d2fe,var(--accent) 60%,#1e3a8a);animation:pulse 1.6s ease-in-out infinite}
@keyframes pulse{0%,100%{transform:scale(.86);opacity:.75}50%{transform:scale(1);opacity:1}}
form.inline{display:inline}
.r.del .input{width:170px;height:32px;font:13px var(--sans);letter-spacing:0;text-transform:none}
.route-f{display:grid;gap:12px;padding:14px}.route-f label{display:grid;gap:6px}.route-f label span{font-size:13px;font-weight:600}.route-f .input{font:14px var(--sans);letter-spacing:0;text-transform:none}.route-f .hint{margin:0}.route-f .primary{justify-self:start}.route-warn .ic,.route-warn b{color:var(--warn)}.route-warn .tx small{white-space:normal}
@media (max-width:640px){.route-f .input{font-size:16px}}
.pill.soon{color:var(--muted);background:var(--bg-2);border-color:transparent}.pill.listed{display:inline-flex;align-items:center;gap:4px;color:var(--good);border-color:color-mix(in srgb,var(--good) 35%,var(--line))}.pill.listed svg{width:11px;height:11px}.pill.ok{color:var(--good);border-color:color-mix(in srgb,var(--good) 35%,var(--line))}
.mdlg{width:min(520px,calc(100vw - 32px));max-height:calc(100dvh - 32px);padding:0;border:1px solid var(--line-2);border-radius:18px;background:var(--surface);color:var(--ink);box-shadow:0 24px 70px -20px rgba(0,0,0,.45);overflow:auto;overscroll-behavior:contain}
.mdlg::backdrop{background:rgba(10,10,10,.42);backdrop-filter:blur(3px)}
.mdlg[open]{animation:m-in .22s cubic-bezier(.2,.9,.3,1.2)}@keyframes m-in{from{opacity:0;transform:translateY(10px) scale(.97)}}
.m-x{position:absolute;top:12px;right:12px;width:30px;height:30px;border-radius:50%;border:0;background:transparent;color:var(--muted);display:grid;place-items:center;cursor:pointer;z-index:1}.m-x:hover{background:var(--bg-2);color:var(--ink)}.m-x svg{width:14px;height:14px}
.m-hero{padding:48px 24px 20px;background:radial-gradient(120% 100% at 0% 0%,var(--accent-soft),transparent 65%),var(--surface-2);border-bottom:1px solid var(--line)}
.rack{display:grid;grid-template-columns:repeat(4,1fr);gap:8px}
.slot{position:relative;height:64px;border-radius:12px;border:1px dashed var(--line-2);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:5px;color:var(--faint);font-size:10.5px;font-weight:600;letter-spacing:.02em;transition:border-color .2s,color .2s,background-color .2s,transform .2s}
.slot svg{width:18px;height:18px}
.slot.mine{border:1px solid color-mix(in srgb,var(--accent) 45%,var(--line));background:var(--surface);color:var(--accent);box-shadow:0 6px 18px -10px var(--accent)}
.slot.mine::after{content:'';position:absolute;top:8px;right:8px;width:6px;height:6px;border-radius:50%;background:var(--good);box-shadow:0 0 0 3px color-mix(in srgb,var(--good) 20%,transparent)}
.slot:not(.mine){background-image:linear-gradient(100deg,transparent 30%,color-mix(in srgb,var(--ink) 5%,transparent) 50%,transparent 70%);background-size:250% 100%;animation:shimmer 2.8s linear infinite}
@keyframes shimmer{from{background-position:120% 0}to{background-position:-130% 0}}
.slot.on{border-style:solid;border-color:var(--accent);color:var(--accent);background-color:var(--accent-soft);transform:translateY(-2px)}
.m-body{padding:20px 24px 22px}
.m-kicker{font-size:11.5px;font-weight:600;color:var(--accent);letter-spacing:.02em}
.m-body h2{margin-top:6px;font-size:19px;font-weight:650;letter-spacing:-.02em;line-height:1.25}
.m-sub{margin-top:6px;color:var(--muted);font-size:13.5px;line-height:1.5}
.m-have{margin-top:16px;display:flex;align-items:center;gap:12px;padding:12px;border:1px solid var(--line);border-radius:12px;background:var(--surface-2)}.m-have>div{flex:1;min-width:0}.m-have b{font-size:13.5px}.m-have small{display:block;color:var(--muted);font-size:12px}
.m-opts{margin:18px 0 0;padding:0;border:0;display:flex;flex-direction:column;gap:8px;min-width:0}.m-opts legend{padding:0;margin-bottom:8px;font-size:12.5px;font-weight:600;color:var(--muted)}
.m-opt{display:block;cursor:pointer}.m-opt input{position:absolute;opacity:0;pointer-events:none}
.m-card{display:flex;align-items:center;gap:12px;padding:12px;border:1px solid var(--line-2);border-radius:12px;background:var(--surface);transition:border-color .15s,background-color .15s,box-shadow .15s}
.m-card:hover{border-color:color-mix(in srgb,var(--accent) 40%,var(--line-2))}
.m-card>div{flex:1;min-width:0}.m-card b{font-size:13.5px}.m-card small{display:block;color:var(--muted);font-size:12.5px;line-height:1.4}
.m-tick{flex:none;width:20px;height:20px;border-radius:6px;border:1.5px solid var(--line-2);display:grid;place-items:center;color:transparent;transition:background-color .15s,border-color .15s}.m-tick svg{width:13px;height:13px}
.m-opt input:checked+.m-card{border-color:var(--accent);background:var(--accent-soft);box-shadow:0 0 0 3px var(--accent-soft)}
.m-opt input:checked+.m-card .m-tick{background:var(--accent);border-color:var(--accent);color:#fff}
.m-opt input:checked+.m-card .w-ic{background:var(--surface);color:var(--accent)}
.m-opt input:focus-visible+.m-card{outline:2px solid var(--accent);outline-offset:2px}
.m-note{margin-top:14px;display:flex;flex-direction:column;gap:6px;font-size:12.5px;font-weight:600;color:var(--muted)}.m-note i{font-style:normal;font-weight:400;color:var(--faint)}
.m-note textarea{width:100%;resize:vertical;min-height:60px;padding:9px 11px;border-radius:10px;border:1px solid var(--line-2);background:var(--surface);color:var(--ink);font:13.5px/1.45 var(--sans)}.m-note textarea:focus{outline:none;border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-soft)}
.m-foot{margin-top:18px;display:flex;align-items:center;gap:8px}.m-pick .m-foot{position:sticky;bottom:0;z-index:1;margin:18px -24px -22px;padding:12px 24px 22px;background:var(--surface);border-top:1px solid var(--line)}.m-foot .primary{margin-left:auto;height:40px;padding:0 18px}.m-foot .primary:disabled{opacity:.4;cursor:default}
.m-done{display:none;text-align:center;padding:4px 0 2px}
.mdlg[data-state=done] .m-pick{display:none}.mdlg[data-state=done] .m-done{display:block}
.m-ok{width:52px;height:52px;margin:4px auto 14px;border-radius:50%;display:grid;place-items:center;background:color-mix(in srgb,var(--good) 14%,transparent);color:var(--good)}.m-ok svg{width:24px;height:24px}
.mdlg[data-state=done][data-fresh] .m-ok{animation:pop .35s cubic-bezier(.2,.9,.3,1.4)}@keyframes pop{from{transform:scale(.5);opacity:0}}
.m-chips{display:flex;flex-wrap:wrap;justify-content:center;gap:6px;margin-top:14px}.m-chips span{display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 11px;border-radius:99px;background:var(--accent-soft);color:var(--accent);font-size:12.5px;font-weight:600}.m-chips svg{width:14px;height:14px}
.m-done .m-foot{justify-content:center}.m-done .m-foot .primary{margin-left:0}
.toast{position:fixed;left:50%;bottom:24px;z-index:100;transform:translateX(-50%);max-width:calc(100vw - 32px);padding:10px 16px;border-radius:12px;background:var(--ink);color:var(--bg);font-size:13.5px;box-shadow:var(--shadow-2);animation:m-in .2s ease-out}.toast.bad{background:var(--bad);color:#fff}
@media (max-width:640px){.mdlg{width:100vw;max-width:none;max-height:92dvh;margin:auto 0 0;border-radius:20px 20px 0 0;border-bottom:0}.mdlg[open]{animation:sheet .26s cubic-bezier(.2,.9,.3,1)}@keyframes sheet{from{transform:translateY(40px);opacity:.4}}.m-body{padding:18px 18px calc(22px + env(safe-area-inset-bottom))}.m-hero{padding:46px 18px 16px}.rack{gap:6px}.slot{height:56px}.m-foot .primary{flex:1}}
@media (max-width:640px){.m-pick .m-foot{margin:18px -18px calc(-22px - env(safe-area-inset-bottom));padding:12px 18px calc(22px + env(safe-area-inset-bottom))}}
@media (prefers-reduced-motion:reduce){.slot,.mdlg[open],.m-ok{animation:none!important}}
/* The phone app's Delete your account opens /account#delete: clear of the sticky header. */
#delete{scroll-margin-top:72px}
/* Device pages' answers (Allow, Continue, Back to the app): 40px here, 48px on a phone's thumb. */
.tall{height:40px}
@media (max-width:640px){.tall,.narrow .input{height:48px}.narrow .input{font-size:16px}}
@media (max-width:899px){.acct{grid-template-columns:minmax(0,1fr);gap:18px}.a-side{position:static}.a-nav{display:none}.a-main h2.sec:first-of-type{margin-top:18px}}
@media (max-width:640px){.main,.main.wide{padding:20px 16px 56px}.top,.top.wide{padding:0 16px;gap:8px}.top .who{display:none}.navt{margin-left:0;gap:0}.navt a{padding:0 8px}.navt a[aria-current]::after{left:8px;right:8px}.hide-sm{display:none}.s-head{gap:8px}.s-head b{flex:1;min-width:0;white-space:normal;line-height:1.35}.s-head .bar{display:none}.pop[open]>summary::before{content:'';position:fixed;inset:0;z-index:19;background:rgba(0,0,0,.28);cursor:default}.mrow{padding:12px}.m-acts .primary{min-width:0}.s-steps{display:none}.ideas li{flex-wrap:wrap}.ideas li>div:not(.i-go){flex-basis:calc(100% - 46px)}.i-go{margin-left:46px}.menu{position:fixed;left:12px;right:12px;top:auto;bottom:12px;max-width:none;min-width:0;padding:6px 6px calc(6px + env(safe-area-inset-bottom))}.mi{padding:11px 10px}.r.wrap{flex-wrap:wrap}.r.wrap .tx{flex-basis:calc(100% - 44px)}.r.del{flex-wrap:wrap}.r.del .tx{flex-basis:calc(100% - 44px)}.r.del .input{flex:1;width:auto}}
@media (max-width:370px){.top .chipx{display:none}}
@media (pointer:coarse){.navt a,.t-go,.top .me a{min-height:44px}.m-acts .primary,.m-acts .ghost,.more,.add-pop>summary,.s-head .ghost,.a-main .ghost{height:44px}.more{width:44px}.copy{height:44px}}
@media (prefers-reduced-motion:reduce){.t-go svg{transition:none}.dot{animation:none!important}.state i{animation:none!important}}
.going{pointer-events:none;opacity:.55;cursor:progress}.primary.wait>svg,.ghost.wait>svg{display:none}.wait{pointer-events:none;opacity:.75}.wait::after{content:'';width:12px;height:12px;flex:none;border-radius:50%;border:2px solid currentColor;border-right-color:transparent;animation:wait-spin .7s linear infinite}@keyframes wait-spin{to{transform:rotate(360deg)}}
/* Teams (ADR-0148): a hub's people, links, keys, secrets, deploys, in Account's rows */
.acct .a-main.solo{grid-column:1/-1;max-width:720px}
a.r.link{color:inherit;text-decoration:none;cursor:pointer}a.r.link:hover{background:var(--bg-2)}a.r.link .ic:last-child{color:var(--faint)}
.key-f select.input,.key-f .input.sel{flex:none;width:auto;height:32px;padding:0 28px 0 10px;font:13px var(--sans);cursor:pointer}
.key-f .input.num{flex:none;width:64px}
.r .av.sm{width:26px;height:26px;font-size:12px}
.pill.on{color:var(--good);border-color:color-mix(in srgb,var(--good) 35%,var(--line))}.pill.on .dot{background:var(--good)}
.pill.bad{color:var(--bad);border-color:color-mix(in srgb,var(--bad) 35%,var(--line))}
.counts{font:12px var(--mono);color:var(--muted);font-weight:400}
.crumb{margin:0 0 4px;font-size:12.5px}.crumb a{color:var(--muted);text-decoration:none;cursor:pointer}.crumb a:hover{color:var(--ink)}
#hub .primary{flex:none;height:32px}
/* A hub's pages (ADR-0148): a head with its state and address, four numbers, what's left to set up, tables for people and deploys */
.h-head{display:flex;align-items:center;gap:14px;margin:0 0 4px}.h-head>.av{width:44px;height:44px;font-size:18px;flex:none}.h-head .tx{flex:1;min-width:0}.h-head .h1{margin:0}.h-head small{display:flex;align-items:center;gap:8px;margin-top:3px;color:var(--muted);font-size:13px;white-space:nowrap;overflow:hidden}.h-head small span:last-child{overflow:hidden;text-overflow:ellipsis}.h-head .ghost,.h-head .primary{flex:none;height:32px}
.h-stats{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px;margin:20px 0 0}
.h-stat{display:block;min-width:0;padding:11px 14px;border:1px solid var(--line);border-radius:10px;background:var(--surface);color:inherit;text-decoration:none}a.h-stat{cursor:pointer}a.h-stat:hover{background:var(--bg-2)}
.h-stat small{display:block;color:var(--muted);font-size:12px}.h-stat b{display:block;margin-top:4px;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.h-good{color:var(--good)}.h-warn,small.h-warn{color:var(--warn)}.h-bad{color:var(--bad)}
.sechead{display:flex;align-items:center;gap:10px;margin:28px 0 8px}.sechead h2.sec{margin:0}.sechead>a{margin-left:auto;font-size:12.5px;color:var(--muted);text-decoration:none;cursor:pointer}.sechead>a:hover{color:var(--ink)}
.acct.hub .sechead h2.sec{margin:0}.sechead+.hint{margin-top:-2px}.acct.hub .a-main>.h1+.hint{margin-top:6px}
.h-ok{width:18px;height:18px;border-radius:50%;display:grid;place-items:center}.h-ok.y{background:color-mix(in srgb,var(--good) 20%,transparent);color:var(--good)}.h-ok.y svg{width:11px;height:11px}.h-ok.n{border:1.5px dashed var(--faint)}
.h-tbl{width:100%;border-collapse:collapse;font-size:13px}.h-tbl th{padding:9px 14px;border-bottom:1px solid var(--line);color:var(--muted);font-size:12px;font-weight:500;text-align:left;white-space:nowrap}
.h-tbl td{height:44px;padding:0 14px;border-bottom:1px solid var(--line);white-space:nowrap}.h-tbl tbody tr:last-child td{border-bottom:0}.h-tbl td.end{text-align:right}.h-tbl .dim,.h-tbl td.dim{color:var(--muted)}
.h-tbl td.mono{max-width:220px;overflow:hidden;text-overflow:ellipsis;font:12px var(--mono)}.h-tbl .av.sm{display:inline-grid;place-items:center;margin-right:10px;vertical-align:middle}
.h-tbl tr.h-has-err td{border-bottom:0}.h-tbl tr.h-err td{height:auto;padding:0 14px 10px;color:var(--bad);font:12px var(--mono);white-space:normal}
.h-tbl select.input{width:auto;height:28px;padding:0 26px 0 8px;font:12.5px var(--sans);cursor:pointer}.h-tbl+.r{border-top:1px solid var(--line)}
.h-chips{display:none}.acct.hub .a-nav a[aria-current]{background:var(--bg-2);color:var(--ink);font-weight:500}
.danger-box{border-color:color-mix(in srgb,var(--bad) 30%,var(--line))}
@media (max-width:899px){.acct.hub .a-side{display:none}.h-chips{display:flex;gap:6px;margin:0 -16px 16px;padding:0 16px;overflow-x:auto;scrollbar-width:none}.h-chips::-webkit-scrollbar{display:none}.h-chips a{flex:none;padding:6px 12px;border:1px solid var(--line);border-radius:999px;color:var(--muted);font-size:12.5px;text-decoration:none;white-space:nowrap;cursor:pointer}.h-chips a[aria-current]{border-color:var(--ink);color:var(--ink)}}
@media (max-width:640px){.h-login{flex-wrap:wrap}.h-login .tx{flex:1 1 calc(100% - 44px)}.h-login .input{flex:1;min-width:0}.h-stats{grid-template-columns:repeat(2,minmax(0,1fr))}.h-head .ghost{display:none}.h-tbl th,.h-tbl td{padding-left:12px;padding-right:12px}.h-tbl tr.h-err td{padding:0 12px 10px}}
@media (max-width:640px){.key-f{flex-wrap:wrap}.key-f .input{min-width:0}#hub .r{flex-wrap:wrap}}
.stp{display:flex;gap:6px;align-items:center;flex-wrap:wrap;margin:6px 0 18px;font-size:12.5px;color:var(--muted)}
.stp a,.stp span{display:inline-flex;align-items:center;gap:6px;white-space:nowrap;color:inherit;text-decoration:none}.stp a{cursor:pointer}.stp a:hover{color:var(--ink)}
.stp b{display:inline-grid;place-items:center;width:20px;height:20px;border-radius:99px;border:1px solid var(--line-2);font-size:11px}
.stp .done b{background:var(--good);border-color:var(--good);color:var(--bg)}.stp .now{color:var(--ink)}.stp .now b{border-color:var(--ink)}.stp i{flex:none;width:18px;height:1px;background:var(--line-2)}
.tiles{display:grid;grid-template-columns:repeat(auto-fill,minmax(180px,1fr));gap:10px}
.tile{display:flex;flex-direction:column;align-items:flex-start;gap:4px;padding:14px;border-radius:12px;border:1px solid var(--line);background:var(--surface);color:var(--ink);font:inherit;text-align:left;cursor:pointer}
.tile:hover,.tile.on{border-color:var(--ink)}.tile b{font-size:14px}.tile small{color:var(--muted);font-size:12px}.tile .pill{margin-top:4px}
.two{display:grid;grid-template-columns:1.1fr 1fr;gap:14px;align-items:start}
.card{border:1px solid var(--line);border-radius:12px;background:var(--surface);padding:14px;display:flex;flex-direction:column;gap:10px;min-width:0}
.card h3{font-size:13.5px;margin:0}.card .f{display:flex;flex-direction:column;gap:4px;font-size:12.5px;color:var(--muted)}.card .input{height:34px;font:13.5px var(--sans)}.card textarea.input{height:auto;padding:8px 12px;font:12px var(--mono)}
.card .kept{color:var(--muted);font-size:12px}
.howto{margin:0 0 0 18px;padding:0;font-size:13px;color:var(--ink-2);line-height:1.5}.howto-g{margin:0;font-size:12.5px}
.cp-l small{color:var(--muted);font-size:12px}.cp{display:flex;align-items:center;gap:8px;margin-top:4px}
.cp code{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;padding:5px 8px;border-radius:7px;background:var(--surface-2);border:1px solid var(--line);font:12.5px var(--mono)}
.okline{display:flex;gap:8px;align-items:flex-start;padding:10px 12px;border-radius:10px;border:1px solid color-mix(in srgb,var(--good) 35%,var(--line));font-size:13px}.okline>b{color:var(--good)}
.foot{display:flex;align-items:center;gap:10px;flex-wrap:wrap;justify-content:flex-end}.foot.wiz{margin-top:18px}.foot form{display:inline}
.sso-f .r{align-items:flex-start;gap:14px}.sso-f .lab{flex:none;width:170px;padding-top:7px}.sso-f .lab b{display:block;font-size:13.5px}
.sso-f .lab small{display:block;color:var(--muted);font-size:12px;margin-top:2px;line-height:1.35}.sso-f .fld{flex:1;min-width:0;display:flex;flex-direction:column;gap:8px}
.sso-f .input{height:34px;font:13.5px var(--sans)}.sso-f textarea.input{height:auto;padding:8px 12px;font:13px var(--mono)}
.sso-f .f.row{display:flex;align-items:center;gap:10px;font-size:12.5px;color:var(--muted)}.sso-f select.input,.sso-f .f.row .input{width:auto;flex:none;padding:0 28px 0 10px}
.sso-f .f.row input.input{padding:0 10px}
.chk{display:flex;align-items:center;gap:8px;font-size:13.5px;cursor:pointer;padding-top:6px}.chk input{width:16px;height:16px;accent-color:var(--accent);cursor:pointer}
@media (max-width:720px){.two{grid-template-columns:1fr}.sso-f .r{flex-direction:column;gap:6px}.sso-f .lab{width:auto;padding:0}.cp code{white-space:normal;overflow-wrap:anywhere}.stp i{display:none}}
"#;

/// What a locked share adds to it.
pub(super) const SHARE_CSS: &str = r"
.sh-head{display:flex;align-items:flex-start;gap:14px}.sh-head .av{width:36px;height:36px;font-size:14px;flex:none}
.sh-lock{margin-top:18px;display:flex;gap:8px}.sh-lock .input{text-transform:none;letter-spacing:0;font:15px var(--sans)}
";
