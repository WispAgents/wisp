// The app's calm look (apps/native/src/theme.rs: its colours, type sizes and corners), in one small sheet for all of wisp for
// Chrome: the popup, the prompt box and its card, and what's drawn over the page. It's a string because the last of these
// lives in a shadow root on someone else's page, where a stylesheet file can't reach (ADR-0235). What it styles is named by
// `data-ui`; nothing here is wisp's web kit, which the web app keeps.

import { ext } from './chrome.ts';
import { THEMES } from './themes.ts';

const LIGHT = '--bg:#ffffff;--up:#f3f3f2;--hov:#ececea;--line:#e6e6e4;--ink:#1b1b1b;--mut:#666666;--ask:#8f5400;--run:#2f5bea;--fin:#147a4e;--bad:#bd3a2c;--main:#1b1b1b;--on-main:#ffffff;--shade:rgba(0,0,0,.08)';
const DARK = '--bg:#111111;--up:#1b1b1b;--hov:#1e1e1e;--line:#262626;--ink:#ededed;--mut:#a0a0a0;--ask:#f0b35a;--run:#7d9bff;--fin:#5fc99a;--bad:#f08a80;--main:#ededed;--on-main:#111111;--shade:rgba(0,0,0,.4)';

export const TOKENS = `
:root, :host { ${LIGHT}; --hold: #e2e2df; }
@media (prefers-color-scheme: dark) { :root, :host { ${DARK}; --hold: #2a2a2a; } }`;

/** The same in the theme wisp wears; its own look when it wears none, or one this extension doesn't have. */
export function tokensOf(theme: unknown): string {
  const own = typeof theme === 'string' && Object.hasOwn(THEMES, theme) ? THEMES[theme] : undefined;
  if (!own) return TOKENS;
  const hold = '--hold:color-mix(in srgb, var(--hov) 90%, var(--ink))';
  return `
:root, :host { ${own[0]}; --shade:rgba(0,0,0,.08); ${hold}; }
@media (prefers-color-scheme: dark) { :root, :host { ${own[1]}; --shade:rgba(0,0,0,.4); ${hold}; } }`;
}

/** Buttons, icons and rows: what every part of the extension is made of. */
export const CONTROLS = `
* { box-sizing: border-box; margin: 0; }
[data-ui] { font: 400 14px/20px system-ui, -apple-system, "Segoe UI", sans-serif; letter-spacing: normal; }
/* by :where, so that what each one is has the last word */
:where(button[data-ui]) { appearance: none; border: 0; background: none; color: var(--ink); text-align: start; cursor: pointer; padding: 0; white-space: nowrap; user-select: none; }
:where(button[data-ui]):disabled { cursor: default; }
[data-ui]:focus { outline: none; }
[data-ui]:focus-visible { outline: 2px solid var(--mut); outline-offset: 1px; }
svg { display: block; flex: none; width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
[data-ui="btn"] { display: inline-flex; align-items: center; justify-content: center; gap: 8px; height: 32px; padding: 0 12px; border-radius: 8px; background: var(--up); font-weight: 560; }
[data-ui="btn"]:hover { background: var(--hov); }
[data-ui="btn"][data-main] { background: var(--main); color: var(--on-main); }
[data-ui="icon"] { display: grid; place-items: center; flex: none; width: 32px; height: 32px; border-radius: 8px; color: var(--mut); }
[data-ui="icon"]:hover { background: var(--hov); }
[data-ui="icon"][data-small] { width: 28px; height: 28px; }
[data-ui="icon"][aria-pressed="true"] { background: var(--hov); color: var(--ink); }
[data-ui="small"] { font-size: 13px; line-height: 18px; color: var(--mut); }
`;

/** What the extension's own pages (popup.html, compose.html) add. */
export const PAGES = `
html { background: transparent; }
body { margin: 0; color: var(--ink); -webkit-font-smoothing: antialiased; }
[data-ui="cut"] { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
[data-strong] { font-weight: 560; }
[data-ui="rule"] { height: 1px; background: var(--line); }
[data-ui="grow"] { flex: 1; min-width: 0; }
[data-ui="at-work"] { display: inline-block; box-sizing: border-box; flex: none; width: 10px; height: 10px; color: var(--run); border: 1.6px solid; border-radius: 50%; background: linear-gradient(90deg, transparent 50%, currentColor 50%) border-box; animation: half-turn 4.8s cubic-bezier(0.65, 0, 0.35, 1) infinite; }
@keyframes half-turn { 0%, 37.5% { rotate: 0deg; } 50%, 87.5% { rotate: 180deg; } 100% { rotate: 360deg; } }
@media (prefers-reduced-motion: reduce) { [data-ui="at-work"] { animation: none; } }
[data-ui="state"] { display: grid; place-items: center; flex: none; width: 16px; height: 16px; }
[data-ui="state"] svg { width: 14px; height: 14px; }
[data-ui="state"] i { width: 8px; height: 8px; border-radius: 4px; background: currentColor; }
[data-tone="fin"] { color: var(--fin); }
[data-tone="ask"] { color: var(--ask); }
[data-tone="bad"] { color: var(--bad); }
[data-tone="mut"] { color: var(--mut); }
[data-ui="alert"] { font-size: 13px; line-height: 18px; color: var(--bad); }

/* a line you can press, or pick */
[data-ui="row"] { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 32px; padding: 0 12px; border-radius: 8px; }
button[data-ui="row"]:hover { background: var(--hov); }
[data-ui="row"] > svg { color: var(--mut); }
[data-ui="row"] + [data-ui="row"] { margin-top: 2px; }
[data-ui="row"][data-inline] > [data-ui="cut"]:first-of-type { flex: none; max-width: 100%; }
@media (max-width: 480px) { [data-ui="row"][data-inline] > [data-says] { display: none; } }
[data-ui="row"][data-two] { padding-block: 8px; }
[data-ui="row"][data-two] small { display: block; font-size: 13px; line-height: 18px; color: var(--mut); overflow: hidden; text-overflow: ellipsis; }
[data-ui="row"] > [data-tone="fin"] { color: var(--fin); }

/* the popup */
[data-ui="popup"] { width: 320px; padding: 12px; background: var(--bg); }
[data-ui="brand"] { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 4px; margin-bottom: 8px; font-weight: 560; }
[data-ui="brand"] img { width: 20px; height: 20px; }
[data-ui="popup"] > [data-ui="btn"] { width: 100%; }
[data-ui="popup"] > [data-ui="btn"] + [data-ui="row"] { margin-top: 6px; }
[data-ui="popup"] > [data-ui="rule"] { margin: 12px -12px; }
[data-ui="popup"] > [data-ui="small"], [data-ui="popup"] > [data-ui="say"], [data-ui="popup"] > [data-ui="alert"] { padding: 0 4px; margin: 8px 0; }
[data-ui="popup"] > [data-ui="alert"] { margin-bottom: 12px; }
[data-main] [data-ui="at-work"] { color: inherit; }
[data-ui="btn"] [data-key] { font-weight: 400; opacity: .65; }
[data-ui="row"] [data-key] { color: var(--mut); font-size: 13px; }
[data-ui="code"] { padding: 4px; font-size: 28px; line-height: 36px; font-weight: 620; letter-spacing: .12em; font-variant-numeric: tabular-nums; user-select: all; }
[data-ui="wait"] { display: flex; align-items: center; gap: 8px; padding: 0 4px; margin: 8px 0 16px; }
[data-ui="two"] { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
[data-ui="field"] { display: block; padding: 0 4px; }
[data-ui="address"] { display: flex; gap: 8px; margin-top: 6px; }
:where(input[data-ui]) { appearance: none; border: 0; background: none; color: var(--ink); }
input[data-ui]::placeholder, textarea::placeholder { color: var(--mut); opacity: 1; }
[data-ui="address"] input { flex: 1; min-width: 0; height: 32px; padding: 0 12px; border-radius: 8px; background: var(--up); }

/* the prompt box over the page: one surface, words above, a quiet row under them */
[data-ui="box"] { position: fixed; left: var(--x); top: var(--y); width: var(--w); padding: 8px; border: 1px solid var(--line); border-radius: 16px; background: var(--up); box-shadow: 0 6px 24px var(--shade), 0 1px 3px var(--shade); }
[data-ui="box"][data-gone] { visibility: hidden; }
/* the app's hover grey is all but the raised one in dark: its next grey shows */
@media (prefers-color-scheme: dark) { [data-ui="box"], [data-ui="card"] { --hov: var(--line); } }
[data-ui="line"] { display: flex; align-items: center; gap: 4px; min-width: 0; height: 28px; }
[data-ui="line"][data-bar] { height: 32px; }
[data-ui="line"] > [data-ui="small"] { padding: 0 8px; }
[data-ui="pick"] { display: flex; align-items: center; gap: 8px; min-width: 0; height: 100%; padding: 0 8px; border-radius: 8px; color: var(--mut); }
[data-ui="pick"] > svg { color: var(--mut); }
button[data-ui="pick"]:hover, button[data-ui="pick"][aria-expanded="true"] { background: var(--hov); }
[data-ui="line"] > span[data-ui="pick"], [data-ui="line"] > [data-why] { flex: none; }
@media (max-width: 480px) { [data-ui="line"] > [data-why] { display: none; } }
[data-ui="mark"] { display: grid; flex: none; place-items: center; width: 16px; height: 16px; color: var(--ink); }
[data-ui="mark"] svg { stroke: none; }
[data-ui="mark"][data-plain] { color: var(--mut); }
[data-ui="mark"][data-plain] svg { stroke: currentColor; }
[data-ui="mark"][data-agent="claude"] { color: #d97757; }
[data-ui="bone"] { display: block; width: 72px; height: 10px; border-radius: 5px; background: var(--hold); }
[data-ui="words"] { display: block; width: 100%; min-height: 54px; max-height: 200px; padding: 6px 8px 2px; border: 0; background: none; color: var(--ink); resize: none; font-size: 15px; line-height: 23px; overflow-y: auto; }
textarea[data-ui="words"]:focus-visible { outline: none; }
[data-ui="shots"] { display: flex; flex-wrap: wrap; gap: 6px; max-height: 132px; overflow-y: auto; padding: 2px 8px 8px; }
[data-ui="shot"] { display: flex; align-items: center; gap: 8px; height: 40px; padding-left: 4px; padding-right: 6px; border-radius: 8px; background: var(--hov); max-width: 100%; }
[data-ui="thumb"] { flex: none; width: var(--w); height: 32px; border-radius: 6px; background: var(--hold); overflow: hidden; }
[data-ui="thumb"] img { display: block; width: 100%; height: 100%; object-fit: cover; object-position: left top; }
/* more of it than shows: it fades out, never stops in the middle of a word */
[data-ui="thumb"][data-cut] { background: none; }
[data-ui="thumb"][data-cut] img { mask-image: linear-gradient(to right, #000 55%, transparent); }
[data-ui="shot"] > svg { margin: 0 4px 0 8px; color: var(--mut); }
[data-ui="shot"] [data-ui="cut"] { max-width: 180px; font-size: 13px; line-height: 18px; }
[data-ui="shot"] [data-ui="icon"] { width: 24px; height: 24px; }
[data-ui="shot"] [data-ui="icon"] svg { width: 12px; height: 12px; }
[data-ui="shot"] b { font-weight: 560; color: var(--mut); font-size: 13px; line-height: 18px; }
[data-ui="wrong"] { display: flex; align-items: center; gap: 8px; padding: 0 0 6px 8px; }
[data-ui="wrong"] [data-ui="btn"] { background: var(--hold); }
[data-ui="wrong"] [data-ui="alert"] { flex: 1; min-width: 0; overflow-wrap: anywhere; }
[data-ui="send"] { display: grid; place-items: center; flex: none; width: 32px; height: 32px; border-radius: 16px; background: var(--main); color: var(--on-main); margin-inline-start: auto; }
[data-ui="send"][data-off] { background: var(--hold); color: var(--mut); }
[data-ui="send"] [data-ui="at-work"] { color: inherit; }

/* the lists that open from it */
[data-ui="menu"] { position: fixed; left: var(--x); top: var(--y); width: var(--w); height: var(--h); display: flex; flex-direction: column; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); box-shadow: 0 12px 36px var(--shade), 0 1px 3px var(--shade); overflow: hidden; }
[data-ui="menu"] > * { flex: none; }
[data-ui="find"] { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 16px; color: var(--mut); }
[data-ui="find"] input { flex: 1; min-width: 0; }
input[data-ui]:focus-visible { outline: none; }
[data-ui="address"] input[data-ui]:focus-visible { outline: 2px solid var(--mut); }
[data-ui="menu"] > [data-ui="list"], [data-ui="menu"] > [data-ui="both"] { flex: 1 1 auto; min-height: 0; }
[data-ui="list"] { max-height: 360px; padding: 6px; overflow-y: auto; }
[data-ui="both"] { display: flex; height: 300px; }
[data-ui="both"] > [data-ui="list"] { max-height: none; }
[data-ui="both"] > [data-ui="list"]:first-child { flex: none; width: 210px; border-inline-end: 1px solid var(--line); }
[data-ui="both"] > [data-ui="list"]:last-child { flex: 1; min-width: 0; }
[data-ui="list"][data-tall] { height: 300px; }
[data-ui="row"][data-agent] { min-height: 36px; padding-block: 4px; font-weight: 560; }
[data-ui="row"][data-agent][data-on] { background: var(--up); }
[data-ui="row"][data-agent] small { display: block; font-size: 13px; line-height: 18px; font-weight: 400; color: var(--mut); }
[data-ui="row"][data-agent] [data-ui="mark"], [data-ui="row"][data-agent] [data-ui="mark"] svg { width: 20px; height: 20px; }
[data-ui="think"] { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; padding: 8px 12px; }
[data-ui="think"] > [data-ui="small"] { font-weight: 500; }
[data-ui="levels"] { display: flex; flex-wrap: wrap; gap: 2px; padding: 2px; border-radius: 8px; background: var(--up); }
[data-ui="level"] { height: 24px; padding: 0 8px; border-radius: 8px; color: var(--mut); font-size: 13px; line-height: 18px; font-weight: 500; }
button[data-ui="level"] { color: var(--mut); }
button[data-ui="level"][aria-checked="true"] { background: var(--bg); color: var(--ink); }
[data-ui="none"] { padding: 8px 12px; color: var(--mut); }
[data-ui="none"] [data-ui="btn"] { margin-top: 12px; color: var(--ink); }
[data-ui="row"][data-foot] { min-height: 40px; padding: 0 16px; border-radius: 0; color: var(--mut); }
@media (max-width: 480px) { [data-ui="both"] > [data-ui="list"]:first-child { width: 150px; } [data-ui="think"] { flex-direction: column; align-items: stretch; gap: 8px; } }

/* the card in the page's corner, once it's sent */
[data-ui="card"] { height: 100vh; padding: 8px 8px 12px 16px; background: var(--up); }
[data-ui="card"] > div { display: flex; align-items: center; gap: 8px; }
[data-ui="card"] [data-ui="top"] { height: 32px; }
[data-ui="card"] [data-ui="doing"] { height: 20px; padding-inline: 24px 8px; }
[data-word] { flex: none; }
[data-word="ask"] { color: var(--ask); }
[data-word="bad"] { color: var(--bad); }
[data-ui="card"] [data-ui="by"] { height: 24px; padding-inline: 24px 8px; color: var(--mut); }
[data-ui="card"] [data-ui="by"] > svg { margin-inline-start: 8px; }
[data-ui="card"] [data-ui="do"] { margin-top: 12px; padding-inline-start: 24px; }
[data-ui="toggle"] { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 8px; border-radius: 8px; }
button[data-ui="toggle"] { color: var(--mut); }
[data-ui="toggle"]:hover { background: var(--hov); }
button[data-ui="toggle"][aria-checked="true"] { color: var(--ink); }
[data-ui="tick"] { display: grid; place-items: center; width: 16px; height: 16px; border: 1.5px solid currentColor; border-radius: 5px; }
[data-ui="tick"] svg { width: 10px; height: 10px; stroke-width: 3; }
[data-ui="toggle"][aria-checked="false"] [data-ui="tick"] svg { visibility: hidden; }
`;

/** Gives a page or a shadow root its look, in the theme wisp had when it last said, and in each one it says after. */
export function wear(root: Document | ShadowRoot, ...sheets: readonly string[]): void {
  const colours = new CSSStyleSheet();
  colours.replaceSync(TOKENS);
  root.adoptedStyleSheets = [
    colours,
    ...sheets.map((css) => {
      const s = new CSSStyleSheet();
      s.replaceSync(css);
      return s;
    }),
  ];
  const { storage } = ext();
  void storage.local.get('theme').then((v) => colours.replaceSync(tokensOf(v['theme'])));
  storage.onChanged.addListener((c, area) => {
    if (area === 'local' && c['theme']) colours.replaceSync(tokensOf(c['theme'].newValue));
  });
}
