#!/usr/bin/env node
// Builds trywisp.dev into docs/: the home page, Get the app, wisp Cloud, a page per harness under agents/, the comparisons (docs/compare),
// changelog and privacy from their markdown, a 404, the old guides' addresses (each sends its readers to
// the docs, which hold the guides now: ADR-0039), sitemap.xml, robots.txt and llms.txt. Every page is generated here:
// never edit the HTML in docs/. The look is docs/site.css, inlined into each page. The docs themselves are apps/docs.
// The Pages workflow runs it before upload.
//
//   node scripts/site.mjs [outDir]     default: docs/

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { COMPARE, MOVED_GUIDES } from './guides.mjs';
import { fieldData, fieldVersion, homeBody, homeHead } from './site-home.mjs';
import { CREW, spiritSvg } from '../docs/assets/field/spirits.js';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DOCS = path.join(ROOT, 'docs');
const SITE = 'https://trywisp.dev';
const REPO = 'https://github.com/WispAgents/wisp';
const VERSION = JSON.parse(fs.readFileSync(path.join(ROOT, 'npm/wisp-agents/package.json'), 'utf8')).version;
// Markdown with \n line ends, whatever the checkout has (Windows checks out CRLF).
const readText = (f) => fs.readFileSync(f, 'utf8').replace(/\r\n?/g, '\n');

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const slug = (s) => s.toLowerCase().replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/<[^>]+>/g, '').replace(/[`*[\]]/g, '').replace(/[^\w\s.-]/g, '').trim().replace(/[\s.]+/g, '-');

// ---------- markdown (the subset integrations.md and CHANGELOG.md use) ----------

// base: where relative links in the file point (its folder on GitHub).
function inline(text, base) {
  const codes = [];
  let s = text.replace(/`([^`]+)`/g, (_, c) => `\u0000${codes.push(`<code>${esc(c)}</code>`) - 1}\u0000`);
  s = esc(s)
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, t, href) => `<a href="${esc(link(href.replace(/&amp;/g, '&'), base))}">${t}</a>`)
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^\w*])\*(?!\s)([^*]+?)\*(?![\w*])/g, '$1<em>$2</em>');
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => codes[i]);
}

function link(href, base) {
  if (/^(https?:|mailto:|#)/.test(href)) return href;
  const url = new URL(href, base).href;
  // Pages this site renders itself.
  if (url.startsWith(`${REPO}/blob/main/docs/integrations.md`)) return url.replace(/^.*integrations\.md/, '/integrations.html');
  if (url.startsWith(`${REPO}/blob/main/docs/privacy.md`)) return url.replace(/^.*privacy\.md/, '/privacy.html');
  if (url.startsWith(`${REPO}/blob/main/CHANGELOG.md`)) return url.replace(/^.*CHANGELOG\.md/, '/changelog.html');
  return url;
}

export function markdown(src, base = `${REPO}/blob/main/`) {
  const lines = src.replace(/\r/g, '').split('\n').filter((l) => !/^\[[^\]]+\]:\s+\S/.test(l));
  const out = [];
  const indent = (l) => l.match(/^ */)[0].length;
  const item = /^(\s*)([-*]|\d+\.)\s+(.*)$/;
  const startsBlock = (l) => /^(```|#{1,6}\s|\||>)/.test(l) || item.test(l);

  function list(i, depth) {
    const ordered = /^\s*\d+\./.test(lines[i]);
    const items = [];
    while (i < lines.length) {
      const l = lines[i];
      const m = l.match(item);
      if (m && indent(l) === depth) {
        items.push({ text: m[3], sub: '' });
        i++;
      } else if (m && indent(l) > depth && items.length) {
        const [html, next] = list(i, indent(l));
        items.at(-1).sub += html;
        i = next;
      } else if (l.trim() && indent(l) > depth && items.length) {
        items.at(-1).text += ` ${l.trim()}`; // a wrapped line of the item above
        i++;
      } else break;
    }
    const tag = ordered ? 'ol' : 'ul';
    return [`<${tag}>${items.map((x) => `<li>${inline(x.text, base)}${x.sub}</li>`).join('')}</${tag}>`, i];
  }

  for (let i = 0; i < lines.length; ) {
    const l = lines[i];
    if (!l.trim()) { i++; continue; }
    let m;
    if ((m = l.match(/^```(\w*)/))) {
      const body = [];
      for (i++; i < lines.length && !/^```/.test(lines[i]); i++) body.push(lines[i]);
      i++;
      out.push(`<pre${m[1] ? ` data-lang="${m[1]}"` : ''}><code>${esc(body.join('\n'))}</code></pre>`);
    } else if ((m = l.match(/^(#{1,6})\s+(.*)$/))) {
      const n = m[1].length;
      out.push(`<h${n} id="${slug(m[2])}">${inline(m[2], base)}</h${n}>`);
      i++;
    } else if (l.startsWith('|')) {
      const rows = [];
      for (; i < lines.length && lines[i].startsWith('|'); i++) rows.push(lines[i]);
      const cells = (r) => r.replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((c) => inline(c.trim().replace(/\\\|/g, '|'), base));
      const [head, , ...body] = rows;
      out.push(`<div class="table"><table><thead><tr>${cells(head).map((c) => `<th>${c}</th>`).join('')}</tr></thead><tbody>${body.map((r) => `<tr>${cells(r).map((c) => `<td>${c}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`);
    } else if ((m = l.match(/^!\[([^\]]+)\]\((\/assets\/[^)\s]+\.svg)\)$/))) {
      const [, w, h] = fs.readFileSync(path.join(DOCS, m[2]), 'utf8').match(/ width="(\d+)" height="(\d+)"/);
      out.push(`<p><img class="chart" src="${m[2]}" alt="${esc(m[1])}" width="${w}" height="${h}" loading="lazy" /></p>`);
      i++;
    } else if (l.startsWith('>')) {
      const body = [];
      for (; i < lines.length && lines[i].startsWith('>'); i++) body.push(lines[i].replace(/^>\s?/, ''));
      out.push(`<blockquote>${markdown(body.join('\n'), base)}</blockquote>`);
    } else if (item.test(l)) {
      const [html, next] = list(i, indent(l));
      out.push(html);
      i = next;
    } else {
      const body = [];
      for (; i < lines.length && lines[i].trim() && (!body.length || !startsBlock(lines[i])); i++) body.push(lines[i].trim());
      out.push(`<p>${inline(body.join(' '), base)}</p>`);
    }
  }
  return out.join('\n');
}

// ---------- the harnesses ----------
// What wisp passes each CLI (plugins/<id>/host). Keep in step when a runner changes.

const MODES = { plan: 'Plan (read-only)', edits: 'Edits', auto: 'Full auto' };

export const AGENTS = [
  {
    id: 'claude', slug: 'claude-code', name: 'Claude Code', vendor: 'Anthropic', bin: 'claude', logo: 'claudecode-color.svg',
    docs: 'https://claude.com/claude-code',
    lede: 'Hand Claude Code a task and close the tab. Wisp Agents runs it headless in its own git worktree, routes its questions and permission prompts to you, and hands back a one-screen report with the real diff and the test run.',
    run: 'claude -p --output-format stream-json \\\n  --permission-mode acceptEdits \\\n  --append-system-prompt "<wisp protocol>" \\\n  --mcp-config \'{"mcpServers":{"wisp":…}}\' --verbose',
    modes: { plan: '--permission-mode plan', edits: '--permission-mode acceptEdits', auto: '--permission-mode bypassPermissions' },
    ask: 'An MCP tool, <code>mcp__wisp__ask_user</code>, added with <code>--mcp-config</code>. The run pauses, you get a notification, and your answer goes straight back into the same session.',
    approve: 'In Edits mode, Claude Code’s permission prompts go to Wisp Agents’ <code>approve</code> tool (<code>--permission-prompt-tool</code>). The card asks <em>Allow Claude Code to run <code>npm publish</code>?</em> with <b>Allow</b>, <b>Always allow in this task</b> and <b>Deny</b>.',
    btw: 'answered on a copy of the conversation (<code>--resume &lt;id&gt; --fork-session</code>), so it knows what the run did and why',
    resume: 'claude --resume <id>',
    models: 'Opus, Sonnet or Haiku (or whatever Claude Code is set to), plus a thinking level passed as <code>--effort</code>.',
    extras: [
      'Several folders in one task: the others are passed as <code>--add-dir</code>.',
      'Claude in Chrome: when it is on by default in your Claude settings, Wisp Agents adds <code>--chrome</code>, which headless runs need.',
      'Delegate: a Claude Code lead can hand work to Codex, opencode or another Claude, here or on your other machines, through Wisp Agents’ <code>delegate</code> tool.',
    ],
  },
  {
    id: 'codex', slug: 'codex', name: 'Codex', vendor: 'OpenAI', bin: 'codex', logo: 'codex-color.svg',
    docs: 'https://github.com/openai/codex',
    lede: 'Run OpenAI’s Codex CLI on real tasks without watching it. Wisp Agents starts <code>codex exec</code> in a fresh worktree, keeps the sandbox you pick, and turns the JSON event stream into a readable report: what changed, what ran, what passed.',
    run: 'codex exec --json --skip-git-repo-check \\\n  -c sandbox_mode="workspace-write" \\\n  -c mcp_servers.wisp.command=…',
    modes: { plan: '-c sandbox_mode="read-only"', edits: '-c sandbox_mode="workspace-write"', auto: '--dangerously-bypass-approvals-and-sandbox' },
    ask: 'An MCP tool, <code>mcp__wisp__ask_user</code>, configured for the run. Codex pauses on it, and your answer comes back as the tool result.',
    approve: 'Codex has no “accept edits only” mode, so Edits uses the <code>workspace-write</code> sandbox: it edits the project and runs sandboxed commands. Anything the sandbox refuses shows up on the card with <b>Allow &amp; retry</b>.',
    btw: 'answered on a fork of the thread (<code>codex exec fork &lt;id&gt;</code>), so it knows what the run did and why',
    resume: 'codex resume <id>',
    models: 'Any model your Codex CLI can use, plus a reasoning level passed as <code>-c model_reasoning_effort</code>.',
    extras: [
      'Several folders in one task: <code>--add-dir</code> on the first turn, writable roots in the sandbox config after that.',
      'Pasted screenshots go in as images.',
      'Compare: run the same task on Codex and Claude Code side by side and keep the better branch.',
    ],
  },
  {
    id: 'cursor', slug: 'cursor', name: 'Cursor CLI', vendor: 'Cursor', bin: 'cursor-agent', logo: 'cursor.svg', mono: true,
    docs: 'https://cursor.com/cli',
    lede: 'Use the Cursor agent outside the editor. Wisp Agents drives <code>cursor-agent</code> in print mode on its own branch, reads its stream of tool calls, and gives you a report you can ship from, with any model your Cursor plan includes.',
    run: 'cursor-agent -p --output-format stream-json --trust \\\n  [--mode plan | --force] [--model <id>]',
    modes: { plan: '--mode plan', edits: '(its own permissions)', auto: '--force' },
    ask: 'Cursor CLI can’t load extra MCP servers per run, so Wisp Agents asks it to end the turn with a question block. The card shows the options; your pick resumes the session.',
    approve: 'Without <code>--force</code>, calls Cursor’s permissions refuse come back on the card with <b>Allow &amp; retry</b>.',
    btw: 'answered from Wisp Agents’ record of the task (requests, reports, actions and files changed), since Cursor CLI can’t fork a chat',
    resume: 'cursor-agent --resume <id>',
    models: 'The list from <code>cursor-agent --list-models</code>, so new models show up without a Wisp Agents update.',
    extras: [
      'Prompts go in on stdin, so long tasks and pasted logs aren’t cut by the shell.',
      'Subagent calls show on the card as <em>Delegating</em>.',
    ],
  },
  {
    id: 'opencode', slug: 'opencode', name: 'opencode', vendor: 'SST', bin: 'opencode', logo: 'opencode.svg', mono: true,
    docs: 'https://opencode.ai',
    lede: 'Point opencode at any provider and let it work in the background. Wisp Agents runs <code>opencode run</code> with the model and variant you pick, gives it a way to ask you questions, and turns the session into a short report.',
    run: 'opencode run --format json --print-logs --log-level ERROR \\\n  [--agent plan | --auto] [--model provider/model --variant <effort>]',
    modes: { plan: '--agent plan', edits: '(its own permissions)', auto: '--auto' },
    ask: 'An MCP tool, <code>wisp_ask_user</code>, added through opencode’s inline config, with a long MCP timeout so it can wait for you.',
    approve: 'Calls opencode refuses come back on the card with <b>Allow &amp; retry</b>, which re-runs the turn with just that call allowed.',
    btw: 'answered on a fork of the session (<code>--session &lt;id&gt; --fork</code>), so it knows what the run did and why',
    resume: 'opencode --session <id>',
    models: 'Every <code>provider/model</code> from <code>opencode models</code>, with each model’s variants as the thinking level.',
    extras: [
      'Attachments go in with <code>--file</code>.',
      'When a free model is rate-limited and opencode keeps retrying in silence, Wisp Agents stops waiting and says so on the card.',
      'If opencode isn’t on your PATH, Wisp Agents can install its own copy from the launcher.',
    ],
  },
  {
    id: 'antigravity', slug: 'antigravity', name: 'Antigravity CLI', vendor: 'Google', bin: 'agy', logo: 'antigravity-color.svg',
    docs: 'https://antigravity.google/docs/cli/headless/',
    lede: 'Run Google’s Antigravity agent headless on long tasks. Wisp Agents drives <code>agy</code> over stream-json with a long print timeout, so it isn’t cut off at five minutes, and turns its steps into a report.',
    run: 'agy --input-format stream-json --output-format stream-json \\\n  --print-timeout <long> --mode accept-edits',
    modes: { plan: '--mode plan', edits: '--mode accept-edits', auto: '--dangerously-skip-permissions' },
    ask: 'Wisp Agents asks it to end the turn with a question block. The card shows the options; your pick resumes the conversation.',
    approve: 'In headless mode shell commands are governed by Antigravity’s permissions; refused ones come back on the card with <b>Allow &amp; retry</b>.',
    btw: 'answered from Wisp Agents’ record of the task (requests, reports, actions and files changed)',
    resume: 'agy --conversation <id>',
    models: 'The list from <code>agy models</code>, plus a thinking level passed as <code>--effort</code>.',
    extras: [
      'Attachment folders are added with <code>--add-dir</code>.',
      'Browser steps and delegation to its own subagents show on the card as they happen.',
    ],
  },
  {
    id: 'grok', slug: 'grok', name: 'Grok Build', vendor: 'xAI', bin: 'grok', logo: 'grok.svg', mono: true,
    docs: 'https://x.ai/cli',
    lede: 'Put xAI’s Grok Build CLI to work in the background. Wisp Agents runs <code>grok</code> with your permission mode, gives it Wisp Agents’ tools through a throwaway agent file, and hands you the report when it’s done.',
    run: 'grok --prompt-file <task> --output-format streaming-messages-json \\\n  --permission-mode acceptEdits --rules "<wisp protocol>" \\\n  --agent <file with wisp’s MCP server> --no-auto-update',
    modes: { plan: '--permission-mode plan', edits: '--permission-mode acceptEdits', auto: '--permission-mode bypassPermissions' },
    ask: 'An MCP tool, reached as <code>wisp__ask_user</code>. Each turn writes an agent file that keeps Grok’s stock prompt and only adds Wisp Agents’ server.',
    approve: 'Calls its permission mode refuses come back on the card with <b>Allow &amp; retry</b>.',
    btw: 'answered from Wisp Agents’ record of the task (requests, reports, actions and files changed)',
    resume: 'grok --resume <id>',
    models: 'The list from <code>grok models</code>, with each model’s reasoning levels as <code>--reasoning-effort</code>.',
    extras: [
      'Grok’s own question tool is turned off so questions come to you through Wisp Agents.',
      'Auto-updates are off during a run, so a task never stalls on one.',
    ],
  },
  {
    id: 'copilot', slug: 'copilot', name: 'Copilot CLI', vendor: 'GitHub', bin: 'copilot', logo: 'githubcopilot.svg', mono: true,
    docs: 'https://docs.github.com/copilot/how-tos/copilot-cli',
    lede: 'Put the GitHub Copilot CLI to work in the background, with any model your Copilot plan includes. Wisp Agents hands <code>copilot</code> the task on stdin, adds Wisp Agents’ tools for the run, and turns its JSON event stream into a report you can ship from.',
    run: 'copilot --output-format json --allow-tool=write \\\n  --session-id <uuid> --no-ask-user \\\n  --additional-mcp-config \'{"mcpServers":{"wisp":…}}\' < task',
    modes: { plan: '--mode plan', edits: '--allow-tool=write', auto: '--allow-all' },
    ask: 'An MCP tool, reached as <code>wisp-ask_user</code>, added with <code>--additional-mcp-config</code> and allowed with <code>--allow-tool=wisp</code>. Copilot’s own question tool is off (<code>--no-ask-user</code>), so its questions come to you.',
    approve: 'Copilot can’t hand a permission prompt to Wisp Agents, so in Edits mode the commands its permissions refuse come back on the card with <b>Allow &amp; retry</b>, which re-runs the turn with exactly those commands allowed (<code>--allow-tool=shell(npm publish)</code>).',
    btw: 'answered from Wisp Agents’ record of the task (requests, reports, actions and files changed)',
    resume: 'copilot --resume=<id>',
    models: 'The models <code>copilot help config</code> lists (Claude, GPT, Gemini, Grok…), plus a thinking level passed as <code>--reasoning-effort</code>.',
    extras: [
      'The task goes in on stdin, so long prompts and pasted logs aren’t cut by the shell.',
      'Several folders in one task: the others are passed as <code>--add-dir</code>. Pasted screenshots go in with <code>--attachment</code>.',
      'Delegate: a Copilot lead hands work through Wisp Agents’ <code>delegate</code> tool, with its own <code>task</code> subagents turned off.',
    ],
  },
];

// Any agent that speaks the Agent Client Protocol (plugins/acp, ADR-0158): not one CLI wisp ships a runner for, so it
// gets its own page and a pill after the built-ins, never an AGENTS entry (no fixed flags, modes or resume command).
const ACP = {
  slug: 'acp', name: 'Any ACP agent', logo: 'acp.svg', mono: true,
  // a few of ACP's registry (cdn.agentclientprotocol.com/registry/v1/latest/registry.json, 47 agents on 2026-12-13)
  examples: ['Gemini CLI', 'goose', 'Kiro CLI', 'Qwen Code', 'Mistral Vibe', 'Cline', 'Factory Droid', 'Junie', 'Amp', 'Kimi Code', 'Auggie CLI', 'GitLab Duo'],
};
const ACP_PILL = () => `<li><a href="/agents/${ACP.slug}.html">${LOGO(ACP)}${esc(ACP.name)}</a></li>`;

// ---------- page shell ----------

const CSS = minifyCss(readText(path.join(DOCS, 'site.css')));
const HOME_CSS = minifyCss(readText(path.join(DOCS, 'field.css')));
function minifyCss(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\s+/g, ' ').replace(/\s*([{};,>])\s*/g, '$1').replace(/:\s+/g, ':').replace(/;}/g, '}').trim();
}

const GH_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>';
const COPY_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/></svg>';
const DL_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11M7 10.5l5 5 5-5M5 20h14"/></svg>';
const PHONE_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="6.5" y="2.5" width="11" height="19" rx="2.5"/><path d="M11 18.5h2"/></svg>';
const MARK = '<img src="/assets/favicon-48.png" alt="" width="26" height="26" />';
/** Platform icons for the home download CTA and Get the app dock: single-colour, drawn in currentColor so they follow the theme. */
const OS_ICON = {
  mac: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M12.15 6.9c-.95 0-2.42-1.08-3.96-1.04-2.04.03-3.91 1.18-4.96 3.01-2.12 3.68-.55 9.1 1.52 12.09 1.01 1.45 2.2 3.09 3.79 3.04 1.52-.07 2.09-.99 3.94-.99 1.83 0 2.35.99 3.96.95 1.64-.03 2.68-1.48 3.68-2.95 1.16-1.69 1.64-3.33 1.66-3.42-.04-.01-3.18-1.22-3.22-4.86-.03-3.04 2.48-4.49 2.6-4.56-1.43-2.09-3.62-2.32-4.39-2.38-2-.16-3.68 1.09-4.62 1.09zm3.38-3.07c.84-1.01 1.4-2.43 1.25-3.83-1.21.05-2.66.8-3.53 1.82-.78.9-1.45 2.34-1.27 3.71 1.34.1 2.71-.69 3.55-1.7"/></svg>',
  windows: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M3 5.5 10.5 4.5v7H3zM11.5 4.4 21 3v8.5h-9.5zM3 12.5h7.5v7L3 18.5zM11.5 12.5H21V21l-9.5-1.4z"/></svg>',
  linux: '<svg viewBox="0 0 24 24" aria-hidden="true"><ellipse cx="12" cy="13.5" rx="6.5" ry="8" fill="currentColor"/><ellipse cx="12" cy="15.5" rx="4" ry="5.2" fill="var(--card)"/><circle cx="10" cy="8.5" r="1.1" fill="var(--card)"/><circle cx="14" cy="8.5" r="1.1" fill="var(--card)"/><path d="M10.4 10.5h3.2L12 12.3z" fill="#f1b52b"/><ellipse cx="8.5" cy="21.5" rx="2.6" ry="1.1" fill="#f1b52b"/><ellipse cx="15.5" cy="21.5" rx="2.6" ry="1.1" fill="#f1b52b"/></svg>',
  android: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M5 10.5a7 7 0 0 1 14 0z"/><path stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M7.3 4.2l1.4 2.3M16.7 4.2l-1.4 2.3"/><circle cx="9.3" cy="8.2" r=".9" fill="var(--card)"/><circle cx="14.7" cy="8.2" r=".9" fill="var(--card)"/><rect x="5" y="11.5" width="14" height="8" rx="1.6" fill="currentColor"/><rect x="8" y="18" width="2.4" height="4" rx="1.2" fill="currentColor"/><rect x="13.6" y="18" width="2.4" height="4" rx="1.2" fill="currentColor"/></svg>',
  iphone: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="6.5" y="2.5" width="11" height="19" rx="2.8"/><path d="M10.5 5h3"/></svg>',
  chrome: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9.5"/><circle cx="12" cy="12" r="3.6"/><path d="M12 8.4h8.6M8.9 13.8 4.6 6.3M15.1 13.8l-4.3 7.6"/></svg>',
  terminal: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="4" width="19" height="16" rx="2.5"/><path d="m7 10 3 2.5L7 15M12.5 15H17"/></svg>',
};

const DOCS_URL = '/docs/';
const DL = 'https://github.com/WispAgents/wisp/releases/latest/download';
const CHROME_STORE = 'https://chromewebstore.google.com/detail/wisp-for-chrome/pnminmohebafbidjhichmlomijbphckd';
const GRID = 'https://grid.trywisp.dev';
// Book a demo: a Cal.com event (cal.com/<user>/<event>). Cal.com emails the owner each booking with its time and
// puts it on their calendar. Every header, the home page's section and the footer open its booking page in a new tab
// (embedded, Cal.com draws a white frame around its picker that no style of ours reaches).
const DEMO_CAL = 'mokhles-tz3cni/30min';
const DEMO_URL = `https://cal.com/${DEMO_CAL}`;

// Usage counts (docs/privacy.md, "This site"): PostHog, loaded on the reader's first scroll, tap or key, or 4 s after the
// page loaded, so its script never competes with the first paint or the first input (it was all of the home page's
// blocking time on a slow phone). The waitlist form sends nothing to it.
const ANALYTICS = `<script>
(function () { var done = false, evs = ['scroll', 'pointerdown', 'keydown', 'touchstart'];
function go() { if (done) return; done = true; evs.forEach(function (e) { removeEventListener(e, go); });
!function(t,e){var o,n,p,r;e.__SV||(window.posthog&&window.posthog.__loaded)||(window.posthog=e,e._i=[],e.init=function(i,s,a){function g(t,e){var o=e.split(".");2==o.length&&(t=t[o[0]],e=o[1]),t[e]=function(){t.push([e].concat(Array.prototype.slice.call(arguments,0)))}}p||((p=t.createElement("script")).type="text/javascript",p.crossOrigin="anonymous",p.async=!0,p.src=s.api_host.replace(".i.posthog.com","-assets.i.posthog.com")+"/static/array.js",p.onerror=function(){p=null},(r=t.getElementsByTagName("script")[0]).parentNode.insertBefore(p,r));var u=e;for(void 0!==a?u=e[a]=[]:a="posthog",u.people=u.people||[],o="init capture register register_once identify reset opt_in_capturing opt_out_capturing".split(" "),n=0;n<o.length;n++)g(u,o[n]);e._i.push([i,s,a])},e.__SV=1)}(document,window.posthog||[]);
posthog.init('phc_wowwZkbP8e4zYuwT67JtX6oxdPwkMWL5kKnrUmYYXhcD', { api_host: 'https://us.i.posthog.com', defaults: '2026-05-30', person_profiles: 'identified_only' });
posthog.register({ device: document.documentElement.dataset.device || 'desktop' });
}
evs.forEach(function (e) { addEventListener(e, go, { once: true, passive: true }); });
addEventListener('load', function () { setTimeout(go, 4000); }); })();
</script>`;

// The page's few behaviours, in one small script at the end: copy buttons, the Desktop app · Phone app · TUI · CLI switch (one choice for
// the whole site, kept), and the phone apps' early access form.
const PAGE_JS = `<script>
(function () {
  var d = document, root = d.documentElement, WAY_KEY = 'starlight-synced-tabs__way';
  var LABEL = { desktop: 'Desktop app', phone: 'Phone app', tui: 'TUI', cli: 'CLI' };
  function track(e, p) { try { window.posthog && posthog.capture && posthog.capture(e, p); } catch (x) {} }
  // where on the page a click was: its block's data-where (hero, close), else its section's id
  function where(el) { var w = el.closest('[data-where]'), s = el.closest('section[id]'); return w ? w.getAttribute('data-where') : s ? s.id : 'page'; }
  // a phone can't install the desktop app: Send hands this page to the share sheet (Mail, Messages, AirDrop…) to open on a computer.
  // In-app browsers (X, Instagram, LinkedIn on Android) have no share sheet, or refuse it: there Send opens our own
  // sheet (email, text, WhatsApp, Telegram, copy) rather than silently copying the link.
  var SEND = { title: 'Wisp Agents', text: 'Download Wisp Agents on my computer:', url: 'https://trywisp.dev/?utm_source=send' };
  var sheet;
  function sendSheet(b) {
    if (!sheet) {
      var u = encodeURIComponent(SEND.url), t = encodeURIComponent(SEND.text), both = encodeURIComponent(SEND.text + ' ' + SEND.url);
      // mailto:/sms: open in place (the OS hands them to the mail or SMS app; a new tab would stay blank, and
      // in-app browsers may drop it); the WhatsApp and Telegram web links open in a new tab, so this page stays
      var ways = [
        ['email', 'Email', 'mailto:?subject=' + encodeURIComponent(SEND.title) + '&body=' + both],
        ['text', 'Messages', 'sms:?&body=' + both],
        ['whatsapp', 'WhatsApp', 'https://wa.me/?text=' + both, 1],
        ['telegram', 'Telegram', 'https://t.me/share/url?url=' + u + '&text=' + t, 1]
      ];
      sheet = d.createElement('dialog');
      sheet.className = 'send-sheet';
      sheet.setAttribute('aria-labelledby', 'send-title');
      sheet.innerHTML = '<h2 id="send-title">Send it to your computer</h2><p class="muted small">Open the link on your computer to download Wisp Agents.</p>'
        + '<div class="send-ways">' + ways.map(function (w) { return '<a class="btn ghost" data-send-way="' + w[0] + '" href="' + w[2] + '"' + (w[3] ? ' target="_blank" rel="noopener"' : '') + '>' + w[1] + '</a>'; }).join('') + '</div>'
        + '<div class="install send-link"><code>trywisp.dev</code><button class="btn primary" type="button" data-send-copy>Copy link</button></div>'
        + '<button class="btn ghost send-close" type="button" data-send-close autofocus>Close</button>';
      sheet.addEventListener('click', function (ev) {
        if (ev.target === sheet || ev.target.closest('[data-send-close]')) { sheet.close(); return; }
        var w = ev.target.closest('[data-send-way]');
        if (w) { track('site send', { how: w.getAttribute('data-send-way'), done: true, where: sheet.dataset.where }); setTimeout(function () { sheet.close(); }, 300); return; }
        var c = ev.target.closest('[data-send-copy]');
        if (c && navigator.clipboard) navigator.clipboard.writeText(SEND.url).then(function () { c.textContent = 'Copied'; setTimeout(function () { c.textContent = 'Copy link'; }, 1600); track('site send', { how: 'copy', done: true, where: sheet.dataset.where }); });
      });
      d.body.appendChild(sheet);
    }
    sheet.dataset.where = where(b);
    if (sheet.showModal) sheet.showModal(); else sheet.setAttribute('open', '');
    track('site send', { how: 'sheet', done: false, where: where(b) });
  }
  function send(b) {
    if (!navigator.share) { sendSheet(b); return; }
    navigator.share(SEND).then(function () { track('site send', { how: 'share', done: true, where: where(b) }); }, function (e) {
      // AbortError: the reader closed the share sheet. Anything else: the browser refused it, so show ours
      if (e && e.name === 'AbortError') track('site send', { how: 'share', done: false, where: where(b) }); else sendSheet(b);
    });
  }
  d.addEventListener('click', function (ev) {
    var c = ev.target.closest('[data-copy]');
    if (c) { navigator.clipboard && navigator.clipboard.writeText(c.getAttribute('data-copy')).then(function () { var was = c.getAttribute('aria-label'); c.setAttribute('data-done', ''); c.setAttribute('aria-label', 'Copied'); setTimeout(function () { c.removeAttribute('data-done'); c.setAttribute('aria-label', was); }, 1600); }); track('site copy', { what: c.getAttribute('data-copy'), where: where(c) }); return; }
    var sb = ev.target.closest('[data-send]');
    if (sb) { send(sb); return; }
    var cta = ev.target.closest('a[data-cta]');
    if (cta) track('site cta', { cta: cta.getAttribute('data-cta'), where: where(cta) });
    var w = ev.target.closest('[data-way-pick]');
    if (w) { setWay(w.getAttribute('data-way-pick')); try { localStorage.setItem(WAY_KEY, LABEL[root.dataset.way]); } catch (x) {} return; }
    var a = ev.target.closest('a[data-dl]');
    if (a) track('site download', { what: a.getAttribute('data-dl'), where: where(a) });
  });
  function setWay(k) {
    root.dataset.way = k;
    d.querySelectorAll('[data-way-pick]').forEach(function (b) { var on = b.getAttribute('data-way-pick') === k; b.setAttribute('aria-selected', on); b.tabIndex = on ? 0 : -1; });
  }
  d.addEventListener('keydown', function (ev) {
    var b = ev.target.closest && ev.target.closest('[data-way-pick]');
    if (!b || (ev.key !== 'ArrowRight' && ev.key !== 'ArrowLeft')) return;
    var all = [].slice.call(b.parentNode.querySelectorAll('[data-way-pick]')), i = all.indexOf(b);
    var n = all[(i + (ev.key === 'ArrowRight' ? 1 : all.length - 1)) % all.length]; n.click(); n.focus(); ev.preventDefault();
  });
  // the head's script already chose (the reader's pick, else Desktop app, Phone app on a phone): the tabs' state follows
  setWay(root.dataset.way || 'desktop');

  // how far down readers get: each section with an id, once, when most of its top is in view
  if (window.IntersectionObserver) {
    var seen = new IntersectionObserver(function (es) {
      es.forEach(function (e) { if (e.isIntersecting) { seen.unobserve(e.target); track('site section', { id: e.target.id }); } });
    }, { threshold: 0.25 });
    d.querySelectorAll('main section[id]').forEach(function (s) { seen.observe(s); });
  }

  // the phone app waitlist: the email goes to wisp Cloud's list only (docs/privacy.md)
  var EMAIL = /^[^@\\s<>"']{1,64}@[^@\\s<>"']+\\.[^@\\s<>"']{2,}$/;
  d.querySelectorAll('form[data-waitlist]').forEach(function (f) {
    var input = f.querySelector('input[type=email]'), msg = f.querySelector('.msg'), btn = f.querySelector('button');
    function say(t, err) { msg.textContent = t; msg.classList.toggle('err', !!err); }
    // the button says what the picked phone gets: the iPhone app (TestFlight) or the Android app (Google Play)
    var cta = f.querySelector('[data-cta]'), CTA = { ios: 'Get the iPhone app', android: 'Get the Android app', both: 'Get both' };
    f.querySelectorAll('input[name=platform]').forEach(function (r) { r.addEventListener('change', function () { if (r.checked) cta.textContent = CTA[r.value]; }); });
    input.addEventListener('input', function () { input.removeAttribute('aria-invalid'); say(''); });
    f.addEventListener('submit', function (ev) {
      ev.preventDefault();
      var email = input.value.trim();
      if (!EMAIL.test(email) || email.length > 254) { input.setAttribute('aria-invalid', 'true'); say('That doesn’t look like an email address.', true); input.focus(); return; }
      var pick = f.querySelector('input[name=platform]:checked'), platform = pick ? pick.value : 'both';
      btn.disabled = true; say('Adding you…');
      var body = new URLSearchParams({ email: email, kind: 'phone-app', platform: platform, source: 'site' });
      fetch(f.action, { method: 'POST', body: body }).then(function (r) {
        return r.json().catch(function () { return {}; }).then(function (j) { return { ok: r.ok, status: r.status, j: j }; });
      }).then(function (r) {
        btn.disabled = false;
        if (r.ok) {
          var t = d.createElement('div'); t.className = 'thanks ph-no-capture'; t.setAttribute('role', 'status'); t.tabIndex = -1;
          var parts = [], links = [];
          // each phone: in (the grid answered added, with its store's link) or requested (the link comes by email)
          function phone(j, name, store, verb, later) {
            var added = j && j.access === 'added', link = added && typeof j.link === 'string' && j.link.indexOf(store) === 0 ? j.link : '';
            if (link) links.push(link);
            parts.push(added
              ? '<b>Your ' + name + ' app is on its way.</b> We emailed the link to <span data-to></span>.' + (link ? ' On your phone: <a data-go rel="noopener" target="_blank">' + verb + '</a>.' : '')
              : '<b>' + name + ' app requested.</b> ' + later);
          }
          if (platform !== 'android') phone(r.j && r.j.ios, 'iPhone', 'https://testflight.apple.com/', 'open it in TestFlight', 'We’ll email <span data-to></span> the TestFlight link as soon as it’s ready.');
          if (platform !== 'ios') phone(r.j, 'Android', 'https://play.google.com/', 'open it in Google Play', 'We’ll add <span data-to></span> and email the link, usually within the hour.');
          t.innerHTML = parts.join('<br>');
          t.querySelectorAll('[data-go]').forEach(function (a, i) { a.href = links[i]; });
          t.querySelectorAll('[data-to]').forEach(function (s) { s.textContent = email; });
          f.replaceWith(t); t.focus();
          track('site waitlist', { platform: platform, where: where(f) });
        } else if (r.status === 429) say('Too many tries from here. Wait a minute, then try again.', true);
        else say((r.j && r.j.error) || 'That didn’t work. Try again in a moment.', true);
      }, function () { btn.disabled = false; say('Couldn’t reach the list. Try again, or email hello@trywisp.dev.', true); });
    });
  });
})();
</script>`;

// Before paint (no flash, no shift): which how-to tab every block shows, and the reader's desktop OS for the home
// page's one-click download button. The tab pick is shared with the docs' synced tabs (same key, same labels); else
// Phone app on a phone (touch and narrow, or a mobile browser), else Desktop app. data-device is the phone itself,
// whatever tab was picked: the hero offers a phone what it can do there (send the link to a computer, or Cloud).
const WAY_HEAD = `<script>try{var r=document.documentElement,l=localStorage.getItem('starlight-synced-tabs__way'),k={'Desktop app':'desktop','Phone app':'phone','TUI':'tui','CLI':'cli'}[l],n=navigator,u=n.userAgent,pl=(n.userAgentData&&n.userAgentData.platform)||n.platform||'',m=n.userAgentData&&n.userAgentData.mobile,p=m||matchMedia('(max-width: 700px) and (pointer: coarse)').matches||/iPhone|iPod|Android.+Mobile/.test(u);r.dataset.device=p?'phone':'desktop';r.dataset.phone=/Android/.test(u)?'android':'iphone';r.dataset.host=/Win/.test(pl)?'windows':(/Linux|CrOS|X11/.test(pl)&&!/Android/.test(u))?'linux':'mac';r.dataset.way=k||(p?'phone':'desktop')}catch(e){}</script>`;

const NAV = [
  ['Docs', DOCS_URL, ''],
  ['Guides', '/docs/guides/', 'opt'],
  ['Agents', '/agents/', 'opt'],
  ['Cloud', '/cloud.html', ''],
  ['Changelog', '/changelog.html', 'opt'],
];

/** The type, asked for before the page's own CSS needs it (the home page asks for it itself). It's
 * `fallback` there: a tenth of a second to arrive, then Arial, sized to take the same room. */
const FONT = '<link rel="preload" href="/assets/field/archivo.woff2" as="font" type="font/woff2" crossorigin />\n';

function page({ path: p, title, description, crumbs = [], body, schema = [], noindex = false, image = '/assets/og.png', imageAlt = 'Wisp Agents: the control room for your coding agents', head = '', type = 'website', main = 'pg', css = '', bodyClass = '' }) {
  const url = `${SITE}${p.replace(/index\.html$/, '')}`;
  const trail = [['Wisp Agents', '/'], ...crumbs];
  const breadcrumb = {
    '@type': 'BreadcrumbList',
    itemListElement: trail.map(([name, at], i) => ({ '@type': 'ListItem', position: i + 1, name, item: `${SITE}${at}` })),
  };
  // a page under another says which; the search engines' breadcrumbs are in every page's data
  const up = crumbs.at(-2);
  const graph = noindex ? [] : [...(crumbs.length ? [breadcrumb] : []), ...schema];
  return `<!doctype html>
<html lang="en" data-way="desktop" data-host="mac">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
${WAY_HEAD}
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}" />
${noindex ? '<meta name="robots" content="noindex" />' : `<link rel="canonical" href="${url}" />
<meta name="robots" content="index, follow, max-image-preview:large" />`}
<meta name="color-scheme" content="light dark" />
<meta name="theme-color" content="#cbe5dd" media="(prefers-color-scheme: light)" />
<meta name="theme-color" content="#0a2233" media="(prefers-color-scheme: dark)" />
<meta property="og:type" content="${type}" />
<meta property="og:locale" content="en_US" />
<meta property="og:site_name" content="Wisp Agents" />
<meta property="og:url" content="${url}" />
<meta property="og:title" content="${esc(title)}" />
<meta property="og:description" content="${esc(description)}" />
<meta property="og:image" content="${SITE}${image}" />
<meta property="og:image:width" content="1200" />
<meta property="og:image:height" content="630" />
<meta property="og:image:alt" content="${esc(imageAlt)}" />
<meta name="twitter:card" content="summary_large_image" />
<meta name="twitter:site" content="@trywispagents" />
<meta name="twitter:title" content="${esc(title)}" />
<meta name="twitter:description" content="${esc(description)}" />
<meta name="twitter:image" content="${SITE}${image}" />
<meta name="twitter:image:alt" content="${esc(imageAlt)}" />
<link rel="icon" href="/favicon.ico" sizes="48x48" />
<link rel="icon" href="/assets/icon.svg" type="image/svg+xml" />
<link rel="apple-touch-icon" href="/assets/apple-touch-icon.png" sizes="180x180" />
<link rel="sitemap" type="application/xml" href="/sitemap.xml" />
<link rel="alternate" type="text/plain" href="/llms.txt" title="llms.txt" />
${graph.length ? `<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@graph': graph })}</script>\n` : ''}<style>${main ? CSS.replace('font-display:swap', 'font-display:fallback') : CSS}${css}</style>
${main ? FONT : ''}${head}</head>
<body${bodyClass ? ` class="${bodyClass}"` : ''}>
<a class="skip" href="#main">Skip to content</a>
<header class="nav">
  <div class="wrap nav-in">
    <a class="brand" href="/" aria-label="Wisp Agents, home">${MARK}Wisp Agents</a>
    <nav class="links" aria-label="Main">
      ${NAV.map(([t, h, c]) => `<a${c ? ` class="${c}"` : ''} href="${h}"${p === h || (h !== '/' && h.length > 1 && p.startsWith(h) && h !== DOCS_URL) ? ' aria-current="page"' : ''}>${t}</a>`).join('\n      ')}
    </nav>
    <a class="gh" href="${REPO}" rel="noopener" aria-label="GitHub">${GH_ICON}<span>GitHub</span></a>
    <a class="btn ghost demo" href="${DEMO_URL}" target="_blank" rel="noopener" data-cta="demo"><span class="d-long">Book a demo</span><span class="d-short">Demo</span></a>
    <a class="btn primary" href="/app.html">Get the app</a>
  </div>
</header>
<main id="main" class="${main}">
${up ? body.replace('<header class="pg-head">', `<header class="pg-head"><nav class="crumbs" aria-label="Breadcrumb"><a href="${up[1]}">${esc(up[0])}</a></nav>`) : body}
</main>
<footer class="foot">
  <div class="wrap foot-in">
    <div>
      <a class="brand" href="/">${MARK}Wisp Agents</a>
      <p class="muted small" style="margin-top:10px">The control room for your coding agents.<br />Open source, MIT. Runs on your machines.</p>
    </div>
    <div><h2>Product</h2><ul>
      <li><a href="/app.html">Desktop and phone apps</a></li>
      <li><a href="/cloud.html">Wisp Agents Cloud &amp; Grid</a></li>
      <li><a href="/agents/">Agents</a></li>
      <li><a href="/changelog.html">Changelog</a></li>
      <li><a href="${DEMO_URL}" target="_blank" rel="noopener" data-cta="demo-footer">Book a demo</a></li>
    </ul></div>
    <div><h2>Learn</h2><ul>
      <li><a href="/docs/">Docs</a></li>
      <li><a href="/agents-as-code.html">Agents as code</a></li>
      <li><a href="/docs/guides/">Guides</a></li>
      <li><a href="/blog/">Blog</a></li>
      <li><a href="/guides/conductor-alternatives.html">Conductor alternatives</a></li>
      <li><a href="/docs/reference/cli/">CLI reference</a></li>
      <li><a href="/docs/integrations/your-agent/">Integrations</a></li>
    </ul></div>
    <div><h2>More</h2><ul>
      <li><a href="${REPO}" rel="noopener">GitHub</a></li>
      <li><a href="https://www.npmjs.com/package/wisp-agents" rel="noopener">npm</a></li>
      <li><a href="https://x.com/trywispagents" rel="noopener">X</a></li>
      <li><a href="/privacy.html">Privacy</a></li>
    </ul></div>
  </div>
</footer>
${PAGE_JS}
${ANALYTICS}
</body>
</html>
`;
}

// ---------- pieces ----------

/** A real screenshot from the app, light or dark as the reader's system is, AVIF with WebP for older browsers. */
function shot(name, widths, ratio, alt, { sizes = '100vw', eager = false } = {}) {
  const set = (s, ext) => widths.map((w) => `/assets/app/${name}-${s}-${w}.${ext} ${w}w`).join(', ');
  const [w, h] = ratio;
  return `<picture>
  <source media="(prefers-color-scheme: dark)" type="image/avif" srcset="${set('dark', 'avif')}" sizes="${sizes}" />
  <source media="(prefers-color-scheme: dark)" type="image/webp" srcset="${set('dark', 'webp')}" sizes="${sizes}" />
  <source type="image/avif" srcset="${set('light', 'avif')}" sizes="${sizes}" />
  <img src="/assets/app/${name}-light-${widths[1] ?? widths[0]}.webp" srcset="${set('light', 'webp')}" sizes="${sizes}" width="${w}" height="${h}" alt="${esc(alt)}"${eager ? ' fetchpriority="high"' : ' loading="lazy" decoding="async"'} />
</picture>`;
}
const DESK = [640, 960, 1440, 2160];
const PHONE = [240, 390, 780];
const DESK_3 = new Set(['desktop-machines']);
/** The app's window (its own title bar has room for the three lights); `lights: false` for a page in a browser. */
const deskShot = (name, alt, { lights = true, ...o } = {}) => `<div class="desk">${lights ? '<span class="lights" aria-hidden="true"><i></i><i></i><i></i></span>' : ''}${shot(name, DESK_3.has(name) ? [640, 960, 1440] : DESK, [1440, 900], alt, o)}</div>`;
const phoneShot = (name, alt, o) => `<div class="phone">${shot(name, PHONE, [390, 844], alt, o)}</div>`;
/** Spirits of the home page's crew, on the edge of what follows. */
const perch = (...ix) => `<div class="perch" aria-hidden="true">${ix.map((i) => spiritSvg(CREW[i].code)).join('')}</div>`;

const SEND_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12v7a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-7M12 3v12M7 8l5-5 5 5"/></svg>';
const install = (cmd = 'npx wisp-agents') =>
  `<div class="install"><span class="dollar" aria-hidden="true">$</span><code>${esc(cmd)}</code><button class="copy" type="button" data-copy="${esc(cmd)}" aria-label="Copy command">${COPY_ICON}</button></div>`;
/** One task four ways: the desktop app, the phone app, the terminal UI and the command line. `desktop`, `phone`,
 * `tui`: HTML; `cli`: a shell snippet. The pick is one for the whole site and the docs: WAYS' labels are what
 * trywisp.dev/docs's synced tabs keep in localStorage (`starlight-synced-tabs__way`), and the head's script draws the
 * right one before paint (Desktop app with no pick, Phone app on a phone). */
const WAYS = [['desktop', 'Desktop app'], ['phone', 'Phone app'], ['tui', 'TUI'], ['cli', 'CLI']];
let waysN = 0;
function ways({ desktop, phone, tui, cli }) {
  const n = ++waysN;
  const html = { desktop, phone, tui, cli: `<pre><code>${cli}</code></pre>` };
  const tab = ([k, t]) => `<button type="button" role="tab" id="w${n}-${k}" aria-controls="w${n}-${k}p" data-way-pick="${k}" aria-selected="${k === 'desktop'}"${k === 'desktop' ? '' : ' tabindex="-1"'}>${t}</button>`;
  const panel = ([k]) => `<div class="way" data-k="${k}" role="tabpanel" id="w${n}-${k}p" aria-labelledby="w${n}-${k}">${html[k]}</div>`;
  return `<div class="ways">
  <div class="see" role="tablist" aria-label="Do it from">${WAYS.map(tab).join('')}</div>
  <div class="ways-all">
  ${WAYS.map(panel).join('\n  ')}
  </div>
</div>`;
}
// a shell line: the command, then a dim comment
const sh = (cmd, note = '') => `${esc(cmd)}${note ? `   <span class="muted"># ${esc(note)}</span>` : ''}`;

const LOGO = (a, size = 20) => `<img src="/assets/logos/${a.logo}" alt="" width="${size}" height="${size}"${a.mono ? ' class="mono"' : ''} />`;

const FAQ = [
  ['Is Wisp Agents free?', 'Yes. Wisp Agents is open source under the MIT license and runs on your own computers. You use the coding agents you already have, on your own plans and keys, so Wisp Agents adds nothing to your bill. Wisp Agents Cloud, a hosted instance on a server, is optional.'],
  ['Which coding agents does Wisp Agents work with?', 'Claude Code, Codex, Cursor CLI, opencode, GitHub Copilot CLI, Grok Build and Antigravity, plus any agent that speaks the Agent Client Protocol (ACP): Gemini CLI, goose, Kiro, Qwen Code, Mistral Vibe and the rest of ACP’s registry, added from Settings → Agents. Wisp Agents runs the real CLIs you already installed and signed in to, so each agent keeps its own models, tools and settings.'],
  ['Does my code leave my computer?', 'No. Wisp Agents runs on your machines. Your prompts and code go only to the agents you use, under your own accounts, as they would without Wisp Agents. Wisp Agents sends anonymous usage counts you can turn off, never your code or prompts.'],
  ['Do I need an API key?', 'No. If you already use Claude Code or Codex with a subscription, Wisp Agents uses that same sign-in. API keys work too, for agents that take them.'],
  ['Can I use it from the terminal?', 'Yes. Everything the app does, the CLI does (wisp "fix the flaky test", wisp ls, wisp ship), and wisp tui is a full terminal UI. After a command fails, wisp "check the error above" hands the agent what just happened in that terminal. Your agents can drive Wisp Agents too, through its MCP server.'],
  ['Is there a phone app?', 'Yes, for iPhone and Android: the iPhone app on TestFlight, the Android app on Google Play. Get it on the Get the app page, and we email you the link. You can also use Wisp Agents from your phone’s browser, from Wisp Agents Cloud or a computer you put on the Grid.'],
  ['Does it run on Windows and Linux?', 'Yes. The desktop app runs on macOS, Windows and Linux, and the command line installs with npm on macOS, Windows and Linux, x64 and Arm (Node.js 18 or later).'],
  ['What does “as code” mean here?', 'Your agents, crew, machines, skills, MCP servers and workflows can live as files in your repo’s .wisp/ folder. You review them in a pull request, apply them with wisp apply, and every task the agents ran is kept next to the code it wrote.'],
];

// ---------- the home page ----------

function landing(field) {
  const body = homeBody(field, { REPO, DL, GRID, OS_ICON, SEND_ICON, esc, shot, DESK, PHONE });
  const homeDesc = 'Wisp Agents is an open-source app, TUI and CLI to run Claude Code, Codex and Cursor in parallel, declare agents as code, and track every line they write.';
  return page({
    path: '/',
    title: 'Wisp Agents — The control room for your coding agents',
    description: homeDesc,
    body,
    main: '',
    css: HOME_CSS,
    bodyClass: 'home',
    image: '/assets/og-home.jpg',
    imageAlt: 'The control room for your coding agents: the Wisp Agents spirits over a marsh at dusk, where every flower is a commit',
    head: homeHead(fieldVersion(DOCS, field)),
    schema: [
      { '@type': 'WebSite', '@id': `${SITE}/#website`, url: `${SITE}/`, name: 'Wisp Agents', alternateName: ['wisp', 'wisp-agents'], description: homeDesc, publisher: { '@id': `${SITE}/#org` }, inLanguage: 'en' },
      { '@type': 'Organization', '@id': `${SITE}/#org`, name: 'Wisp Agents', alternateName: 'wisp', url: `${SITE}/`, email: 'hello@trywisp.dev', logo: { '@type': 'ImageObject', url: `${SITE}/assets/icon.png`, width: 1024, height: 1024 }, sameAs: [REPO, 'https://github.com/WispAgents', 'https://x.com/trywispagents', 'https://www.npmjs.com/package/wisp-agents', 'https://github.com/WispAgents/homebrew-tap'] },
      SOFTWARE,
    ],
  });
}

const SOFTWARE = {
  '@type': 'SoftwareApplication',
  '@id': `${SITE}/#app`,
  name: 'Wisp Agents',
  alternateName: ['wisp', 'wisp-agents'],
  softwareVersion: VERSION,
  url: `${SITE}/`,
  description: 'Open-source app, TUI and CLI to run Claude Code, Codex, Cursor and other coding agents in parallel, declare them as code, and track every line they write.',
  applicationCategory: 'DeveloperApplication',
  operatingSystem: 'macOS, Windows, Linux, iOS, Android',
  license: 'https://opensource.org/licenses/MIT',
  codeRepository: REPO,
  offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
  downloadUrl: 'https://github.com/WispAgents/wisp/releases/latest',
  installUrl: `${SITE}/app.html`,
  softwareHelp: `${SITE}/docs/`,
  screenshot: `${SITE}/assets/app/desktop-task-light-1440.webp`,
  author: { '@id': `${SITE}/#org` },
};

/** The phone apps' sign-up (ADR-0169, ADR-0174). Posts to wisp Cloud's list (apps/grid edge_waitlist.rs, kind
 * phone-app); for Android the grid adds the address to the Play testers and emails the link, for the iPhone it emails
 * the TestFlight public link (its answer's `ios`).
 * The button says what the picked phone gets. Without JavaScript the form still posts there. */
function waitlistForm(where) {
  const id = `wl-${where}`;
  return `<form class="wl ph-no-capture" data-waitlist action="${GRID}/api/waitlist" method="post" novalidate>
  <input type="hidden" name="kind" value="phone-app" /><input type="hidden" name="source" value="site" />
  <label class="sr" for="${id}">Your email</label>
  <div class="wl-row">
    <input id="${id}" type="email" name="email" required autocomplete="email" inputmode="email" placeholder="you@example.com" maxlength="254" />
    <button class="btn primary" type="submit">${PHONE_ICON}<span data-cta>Get both</span></button>
  </div>
  <fieldset><legend>For</legend>
    <label><input type="radio" name="platform" value="ios" /> iPhone</label>
    <label><input type="radio" name="platform" value="android" /> Android</label>
    <label><input type="radio" name="platform" value="both" checked /> Both</label>
  </fieldset>
  <p class="msg" role="alert" aria-live="polite"></p>
  <p class="small muted" style="margin:0">iPhone: on TestFlight, the link by email. Android: on Google Play, the link by email (use your Play account’s address). Nothing else. <a href="/privacy.html#the-phone-app-waitlist">What we do with your address</a>.</p>
</form>`;
}

// ---------- Get the app ----------

/** The dock's platforms, in its order on a computer (a phone puts Android and iPhone first, in CSS). Each key is also
 * the page's hash for it: trywisp.dev/app.html#linux opens Linux. */
const PLATFORMS = [['mac', 'macOS', 'desk'], ['windows', 'Windows', 'desk'], ['linux', 'Linux', 'desk'], ['android', 'Android', 'phone'], ['iphone', 'iPhone', 'phone'], ['terminal', 'Terminal', 'term'], ['chrome', 'Chrome', 'chrome']];
/** Other names a shared link may use for a platform. */
const OS_ALIAS = { macos: 'mac', osx: 'mac', win: 'windows', ios: 'iphone', cli: 'terminal', tui: 'terminal', extension: 'chrome', browser: 'chrome' };
/** Before paint: which platform the reader is on (or the hash names), so the dock and its panel draw already picked.
 * #desktop and #phone (older links, the home page's) pick the reader's own computer or phone. */
const OS_HEAD = `<script>try{var r=document.documentElement,n=navigator,u=n.userAgent,p=(n.userAgentData&&n.userAgentData.platform)||n.platform||'',K=${JSON.stringify(PLATFORMS.map(([k]) => k))},A=${JSON.stringify(OS_ALIAS)},h=location.hash.slice(1).toLowerCase(),h=A[h]||h,o=/iPhone|iPad|iPod/.test(u)||(/Mac/.test(p)&&n.maxTouchPoints>1)?'iphone':/Android/.test(u)?'android':/Win/.test(p)?'windows':/Linux|CrOS|X11/.test(p)?'linux':'mac',ph=o==='android'||o==='iphone';r.dataset.os=K.indexOf(h)>=0?h:h==='phone'?(ph?o:'android'):h==='desktop'?(ph?'mac':o):o}catch(e){}</script>`;
/** The dock: a tab per platform; picking one shows its panel, keeps the hash, ticks the phone form's platform. */
const DOCK_JS = `<script>
(function () {
  var d = document, r = d.documentElement, K = ${JSON.stringify(PLATFORMS.map(([k]) => k))}, A = ${JSON.stringify(OS_ALIAS)};
  var tabs = [].slice.call(d.querySelectorAll('[data-os-pick]'));
  function track(e, p) { try { window.posthog && posthog.capture && posthog.capture(e, p); } catch (x) {} }
  function form(os) {
    var i = (os === 'android' || os === 'iphone') && d.querySelector('#pane-phone input[name=platform][value=' + (os === 'iphone' ? 'ios' : 'android') + ']');
    if (i) { i.checked = true; i.dispatchEvent(new Event('change')); }
  }
  function pick(os, how) {
    r.dataset.os = os;
    tabs.forEach(function (t) { var on = t.getAttribute('data-os-pick') === os; t.setAttribute('aria-selected', on); t.tabIndex = on ? 0 : -1; });
    // the phone panel's form asks for the phone just picked: the iPhone app or the Android app
    form(os);
    if (how) { try { history.replaceState(null, '', '#' + os); } catch (x) {} track('site platform', { os: os, how: how }); }
  }
  // arrows move in the order the dock shows (a phone shows its own first)
  function shown() { return tabs.slice().sort(function (a, b) { return (+getComputedStyle(a).order) - (+getComputedStyle(b).order); }); }
  tabs.forEach(function (t) {
    t.addEventListener('click', function () { pick(t.getAttribute('data-os-pick'), 'click'); });
    t.addEventListener('keydown', function (ev) {
      var all = shown(), i = all.indexOf(t), n = ev.key === 'ArrowRight' ? 1 : ev.key === 'ArrowLeft' ? -1 : 0;
      if (!n) return; var next = all[(i + n + all.length) % all.length]; pick(next.getAttribute('data-os-pick'), 'key'); next.focus(); ev.preventDefault();
    });
  });
  addEventListener('hashchange', function () { var h = location.hash.slice(1).toLowerCase(); h = A[h] || h; if (K.indexOf(h) >= 0) pick(h); });
  pick(r.dataset.os || 'mac');
  // the form's own script (end of the page) relabels its button on change: tick again once it listens
  d.addEventListener('DOMContentLoaded', function () { form(r.dataset.os); });
})();
</script>`;

function appPage() {
  waysN = 0;
  const dl = (f, text, cls = 'ghost') => `<a class="btn ${cls}" href="${DL}/${f}" data-dl="${f}">${cls === 'primary big' ? DL_ICON : ''}${text}</a>`;
  const dock = PLATFORMS.map(([k, label, kind]) => `<button type="button" role="tab" id="tab-${k}"${kind === 'phone' ? ' class="t-phone"' : ''} data-os-pick="${k}" aria-controls="pane-${kind === 'desk' ? k : kind}" aria-selected="false" tabindex="-1">${OS_ICON[k]}<span>${label}</span></button>`).join('');
  // each platform has its own address to share: trywisp.dev/app.html#android opens Android
  const share = (k, name, cls = '') => `<button type="button" class="sharel${cls}" data-copy="${SITE}/app.html#${k}" aria-label="Copy the link to ${name}">${COPY_ICON}<span>Copy link to ${name}</span></button>`;
  const desk = (k, name, h2, buttons, note) => `<div class="pane" id="pane-${k}" role="tabpanel" aria-labelledby="tab-${k}">
    <div class="pane-text">
      <h2>${h2}</h2>
      <p class="muted">No browser inside: it’s drawn on your graphics card. Every task with its answer and its diff, notifications when an agent needs you, and updates that install themselves.</p>
      <div class="pane-cta">${buttons}</div>
      <p class="small muted">${note}</p>
      ${share(k, name)}
    </div>
    <div class="pane-shot">${k === 'mac' ? perch(1, 4) : ''}${deskShot('native-task', 'The desktop app: a finished task that limits /login, with the project’s other tasks beside it', { sizes: '(max-width: 880px) 92vw, 620px', lights: k === 'mac' })}</div>
  </div>`;
  const body = `
<div class="wrap">
  <header class="pg-head get-head" data-where="hero">
    <h1>Get the app</h1>
    <p class="lede">The same Wisp Agents on your computer, your phone, in your terminal and in your browser.</p>
  </header>
  <div class="see dock" role="tablist" aria-label="Platform">${dock}</div>
  <div class="panes">
  ${desk('mac', 'macOS', 'Wisp Agents for macOS', `${dl('wisp-mac-arm64.dmg', 'Download for macOS', 'primary big')}${dl('wisp-mac-x64.dmg', 'Intel Mac')}`, `Apple silicon .dmg; Homebrew below. Signed and notarized by Apple: it opens without a warning.`)}
  ${desk('windows', 'Windows', 'Wisp Agents for Windows', `${dl('wisp-windows-x64-setup.exe', 'Download for Windows', 'primary big')}${dl('wisp-windows-arm64-setup.exe', 'Arm')}`, 'x64 installer. Not signed yet: SmartScreen → <b>More info</b> → <b>Run anyway</b>.')}
  ${desk('linux', 'Linux', 'Wisp Agents for Linux', `${dl('wisp-linux-x64.AppImage', 'Download AppImage', 'primary big')}${dl('wisp-linux-x64.deb', '.deb')}${dl('wisp-linux-arm64.AppImage', 'Arm AppImage')}${dl('wisp-linux-arm64.deb', 'Arm .deb')}`, 'x64 unless it says Arm. Checksums are in <code>SHA256SUMS.txt</code> on the latest release.')}
  <div class="pane" id="pane-phone" role="tabpanel" aria-labelledby="tab-android tab-iphone">
    <div class="pane-text">
      <h2>Your agents, in your pocket</h2>
      <p class="muted">The same native app, sized for your hand. Your tasks and crew, the answers and their diffs, notifications, Wisp Agents Cloud, and your own computers through the Grid or over SSH.</p>
      ${waitlistForm('app')}
      <p class="small muted">Rather not install? Open your Wisp Agents Cloud instance, or a computer you put on the Grid, in your phone’s browser and choose <b>Add to Home Screen</b>: it runs full screen. <a href="/docs/guides/apps/phone-app/">How</a>.</p>
      ${share('android', 'Android', ' for-android')}${share('iphone', 'iPhone', ' for-iphone')}
    </div>
    <div class="pane-shot is-phone">
      ${phoneShot('native-home', 'The phone app: two tasks work, four are finished', { sizes: '250px' })}
    </div>
  </div>
  <div class="pane" id="pane-term" role="tabpanel" aria-labelledby="tab-terminal">
    <div class="pane-text">
      <h2 id="cli-h">No window needed</h2>
      <p class="muted">The <code>wisp</code> command runs everything the app does, and <code>wisp tui</code> is a full terminal UI. It needs Node.js 18 or later.</p>
      <div class="pane-cta">${install('npm install -g wisp-agents')}</div>
      <p class="small muted">Also: <code>curl -fsSL https://trywisp.dev/install.sh | bash</code> · <code>brew install wispagents/tap/wisp-agents</code> · try it with <code>npx wisp-agents</code>. <a href="/docs/start/install/">Install guide</a>.</p>
      ${share('terminal', 'Terminal')}
    </div>
    <div class="pane-shot"><pre aria-label="A task run from the terminal">$ wisp "check the error above"
● claude · reading the failed command, its exit code and output
→ the test imports a file that moved
✓ fixed · 1 file · tests pass</pre>
    <p class="small muted">A command just failed? The agent gets the command, its exit code, its output and your folder, with secrets masked. <a href="/docs/guides/run/terminal-context/">How it works</a>.</p></div>
  </div>
  <div class="pane" id="pane-chrome" role="tabpanel" aria-labelledby="tab-chrome">
    <div class="pane-text">
      <h2>Point at it, don’t describe it</h2>
      <p class="muted">wisp for Chrome starts a task from any web page: click a button, drag an area or take the whole page, write what you want. The agent gets the page’s address, the element’s HTML, its styles and a screenshot.</p>
      <div class="pane-cta"><a class="btn primary big" href="${CHROME_STORE}" data-dl="chrome-extension">${OS_ICON.chrome}Add to Chrome</a></div>
      <p class="small muted">Needs Wisp Agents on your computer: turn on <b>wisp for Chrome</b> in Settings → Agents, then press <b>Connect to wisp</b> in the extension. <a href="/docs/guides/run/wisp-for-chrome/">How it works</a>.</p>
      ${share('chrome', 'Chrome')}
    </div>
    <div class="pane-shot">${deskShot('chrome-pick', 'wisp for Chrome on a landing page: the headline picked, and a New task box beside it with a prompt, the project and Claude Code', { sizes: '(max-width: 880px) 92vw, 620px', lights: false })}
    <p class="small muted">Works on your dev server, your staging site or any page; <code>localhost:5173</code> remembers its own project.</p></div>
  </div>
  </div>
  <div class="opens">
    <details id="all">
      <summary>Every download: macOS, Windows, Linux, Homebrew, checksums</summary>
      <div class="scroll-x"><table class="table">
        ${[['macOS', [['Apple silicon (.dmg)', 'wisp-mac-arm64.dmg'], ['Intel (.dmg)', 'wisp-mac-x64.dmg']]], ['Windows', [['x64 installer', 'wisp-windows-x64-setup.exe'], ['Arm installer', 'wisp-windows-arm64-setup.exe']]], ['Linux', [['.deb x64', 'wisp-linux-x64.deb'], ['.deb Arm', 'wisp-linux-arm64.deb'], ['AppImage x64', 'wisp-linux-x64.AppImage'], ['AppImage Arm', 'wisp-linux-arm64.AppImage']]]].map(([os, items]) => `<tr><th scope="row">${os}</th><td>${items.map(([t, f]) => `<a href="${DL}/${f}" data-dl="${f}">${t}</a>`).join(' · ')}</td></tr>`).join('\n      ')}
      </table></div>
      <p class="small muted">Homebrew: <code>brew install --cask wispagents/tap/wisp</code>. Checksums are in <code>SHA256SUMS.txt</code> on the <a href="${REPO}/releases/latest">latest release</a>.</p>
    </details>
  </div>
  <section id="faq" aria-labelledby="faq-h">
    <h2 id="faq-h">Before you ask</h2>
    <div class="opens">
  ${FAQ.map(([q, a]) => `<details><summary>${esc(q)}</summary><p>${esc(a)}</p></details>`).join('\n    ')}
    </div>
    <p class="muted small" style="margin-top:24px">Wisp Agents is in alpha: expect rough edges, and <a href="${REPO}/issues">tell us what breaks</a>.</p>
  </section>
</div>
${DOCK_JS}`;
  return page({
    path: '/app.html',
    title: 'Download Wisp Agents — macOS, Windows, Linux, Phone & Chrome',
    description: 'Download the Wisp Agents desktop app for macOS, Windows and Linux, get the iPhone and Android apps, or add wisp for Chrome. Follow your agents anywhere.',
    crumbs: [['Get the app', '/app.html']],
    body,
    head: OS_HEAD,
    schema: [
      { ...SOFTWARE, '@id': `${SITE}/app.html#app` },
      { '@type': 'FAQPage', '@id': `${SITE}/app.html#faq`, mainEntity: FAQ.map(([q, a]) => ({ '@type': 'Question', name: q, acceptedAnswer: { '@type': 'Answer', text: a } })) },
    ],
  });
}

// ---------- Wisp Agents Cloud ----------

function cloudPage() {
  waysN = 0;
  const body = `
<div class="wrap">
  <header class="pg-head" id="join">
    <h1>Your agents work while your laptop sleeps</h1>
    <p class="lede">Wisp Agents Cloud is your own instance on a server, yours alone. Reach it, and your own computers, from any browser or your phone.</p>
    <div class="cta"><a class="btn primary" href="${GRID}">Sign in to Wisp Agents Cloud</a><a class="plain" href="/docs/guides/run/machines/">How it works</a></div>
  </header>
  <h2 class="sr">What Wisp Agents Cloud includes</h2>
  <ul class="rows">
    <li><h3>Always on</h3><p>Tasks run on your cloud instance while your computers are off. It sleeps when idle and wakes when you or a trigger need it.</p></li>
    <li><h3>Your computers too</h3><p><code>wisp computer on</code> puts a computer on the Grid. Open it at your Grid address from anywhere: no SSH, no open ports.</p></li>
    <li><h3>Your sign-ins</h3><p>Sign in to Claude Code, Codex and the others on your cloud instance, with your own plans. Secrets are encrypted.</p></li>
    <li><h3>Share</h3><p>Share a task, a setup or a crew member with a link, with the access you choose.</p></li>
    <li><h3>From your phone</h3><p>Get <a href="/app.html#phone">the iPhone and Android apps</a>, or open your Grid address on your phone and add it to your Home Screen.</p></li>
    <li><h3>Run your own Grid</h3><p>The same service on your own server for your team: <code>wisp grid serve</code>, with sign-in through GitHub or Google. <a href="/docs/guides/run/own-grid/">How</a>.</p></li>
  </ul>
  <section aria-labelledby="how-h">
    <h2 id="how-h">Get started</h2>
    <div class="start">
    ${ways({
      desktop: `<ol><li>Open <b>Settings</b> → <b>wisp Grid</b> and press <b>Sign in</b>, or press <b>Sign in</b> at the bottom of the sidebar.</li><li>Continue with GitHub or Google.</li><li>Your cloud instance and your computers show under <b>Settings</b> → <b>Computers</b>.</li></ol>`,
      phone: `<ol><li>Open the app and tap <b>Continue with GitHub</b> or <b>Continue with Google</b>.</li><li>Your cloud instance and the computers on your account show there. Tap one.</li></ol>`,
      tui: `<ol><li><kbd>g</kbd> <kbd>m</kbd> opens the machines view.</li><li>Send <code>/grid-client signin --add-computer</code> from the reply box.</li></ol>`,
      cli: `${sh('wisp cloud signin')}
${sh('wisp cloud status')}
${sh('wisp computer on')}
${sh('wisp "check the deps" --on cloud')}`,
    })}
    <div>${perch(0, 3)}${deskShot('desktop-machines', 'Settings → wisp Grid in the desktop app', { sizes: '(max-width: 880px) 90vw, 620px' })}</div>
    </div>
  </section>
</div>`;
  const cloudDesc = 'Wisp Agents Cloud runs your coding agents on a dedicated server when your laptop sleeps, reachable from any browser or phone. Or self-host a Wisp Grid.';
  return page({
    path: '/cloud.html',
    title: 'Wisp Agents Cloud — Run Coding Agents 24/7 on a Server',
    description: cloudDesc,
    crumbs: [['Wisp Agents Cloud', '/cloud.html']],
    body,
    image: '/assets/og.png',
    schema: [{ '@type': 'WebPage', '@id': `${SITE}/cloud.html#page`, name: 'Wisp Agents Cloud', description: cloudDesc, url: `${SITE}/cloud.html`, isPartOf: { '@id': `${SITE}/#website` }, about: { '@id': `${SITE}/#app` }, inLanguage: 'en' }],
  });
}

// ---------- the harnesses ----------

function agentPage(a) {
  const others = AGENTS.filter((x) => x !== a);
  const body = `
<div class="wrap">
  <header class="pg-head">
    <div class="mark">${LOGO(a, 48)}</div>
    <h1>Run ${esc(a.name)} with Wisp Agents</h1>
    <p class="lede">${a.lede}</p>
    <div class="cta">${install(`wisp "fix the flaky test" --agent ${a.id}`)}<a class="plain" href="/docs/guides/agents/${a.slug}/">Start with ${esc(a.name)}</a></div>
  </header>
  <div class="prose">
    <h2>How Wisp Agents runs it</h2>
    <pre><code>${esc(a.run)}</code></pre>
    <div class="scroll-x"><table class="table">
      <thead><tr><th scope="col">Wisp Agents mode</th><th scope="col">What ${esc(a.name)} gets</th></tr></thead>
      <tbody>${Object.entries(MODES).map(([k, t]) => `<tr><td>${esc(t)}</td><td><code>${esc(a.modes[k])}</code></td></tr>`).join('')}</tbody>
    </table></div>
    <h2>Questions and permissions</h2>
    <p>${a.ask}</p>
    <p>${a.approve}</p>
    <h2>Models</h2>
    <p>${a.models}</p>
    <h2>Ask on the side, pick it up yourself</h2>
    <p>A <code>btw</code> question is ${a.btw}. <b>Open in ${esc(a.name)}</b> (<kbd>o</kbd> in the TUI) resumes the same conversation in its own CLI: <code>${esc(a.resume)}</code>.</p>
    <h2>Also</h2>
    <ul>${a.extras.map((x) => `<li>${x}</li>`).join('')}</ul>
    <h2>The other agents</h2>
    <ul class="logos">${others.map((o) => `<li><a href="/agents/${o.slug}.html">${LOGO(o)}${esc(o.name)}</a></li>`).join('')}${ACP_PILL()}</ul>
  </div>
</div>`;
  const desc = `Run ${a.name} with Wisp Agents in parallel git worktrees on your own plan. Route questions and approvals to you with a report, diff and test run.`;
  return page({
    path: `/agents/${a.slug}.html`,
    title: `Run ${a.name} in Parallel · Wisp Agents`,
    description: desc,
    crumbs: [['Agents', '/agents/'], [a.name, `/agents/${a.slug}.html`]],
    body,
    type: 'article',
    schema: [{
      '@type': 'TechArticle',
      headline: `Run ${a.name} with Wisp Agents`,
      description: desc,
      url: `${SITE}/agents/${a.slug}.html`,
      image: `${SITE}/assets/og.png`,
      dateModified: lastmod(['scripts/site.mjs', `plugins/${a.id}`]),
      author: { '@id': `${SITE}/#org` },
      publisher: { '@id': `${SITE}/#org` },
      isPartOf: { '@id': `${SITE}/#website` },
      about: { '@id': `${SITE}/#app` },
      inLanguage: 'en',
    }],
  });
}

function acpPage() {
  const body = `
<div class="wrap">
  <header class="pg-head">
    <div class="mark">${LOGO(ACP, 48)}</div>
    <h1>Run any ACP agent with Wisp Agents</h1>
    <p class="lede">Gemini CLI, goose, Kiro, Qwen Code, Mistral Vibe and every other coding agent that speaks the <a href="https://agentclientprotocol.com" rel="noopener">Agent Client Protocol</a> runs in Wisp Agents like a built-in: its own worktree per task, the agent picker, questions and approvals on the card, the diff and the report. Pick it from ACP’s registry, or give its command.</p>
    <div class="cta">${install('wisp acp add --registry gemini')}<a class="plain" href="/docs/guides/agents/acp/">Start with an ACP agent</a></div>
  </header>
  <div class="prose">
    <h2>Add one</h2>
    <p>In the app: <b>Settings</b> → <b>Agents</b>. Turn on <b>Other agents</b> (off until you do), press <b>Add one</b> in its list, search ACP’s registry and press <b>Add</b>. Not in the registry? <b>Add one by its command</b> takes its command line.</p>
    <pre><code>${sh('wisp settings set acp.enabled true')}
${sh('wisp acp registry', 'the agents this computer can run')}
${sh('wisp acp add --registry goose')}
${sh('wisp acp add --command "kimi acp"', 'any ACP agent, by its command')}
${sh('wisp "fix the flaky test" --agent goose')}</code></pre>
    <p>Or declare it in <code>wisp.yml</code>, so the team gets the same agent:</p>
    <pre><code>acp:
  goose:
    name: goose
    registry: goose
    command: goose
    args: [acp]</code></pre>
    <h2>From ACP’s registry</h2>
    <p>${ACP.examples.map(esc).join(', ')} and the rest of <a href="https://agentclientprotocol.com/get-started/registry" rel="noopener">ACP’s registry</a>. Agents that run with <code>npx</code> or <code>uvx</code> need nothing installed: Wisp Agents runs the version the registry pins. An agent named like a built-in comes in as its own harness (<em>OpenCode (ACP)</em>), so you can use both.</p>
    <h2>How Wisp Agents runs it</h2>
    <p>It starts the agent’s command and speaks ACP over its stdin and stdout: <code>initialize</code>, then <code>session/new</code> with the task’s worktree, its other folders and Wisp Agents’ MCP server, then <code>session/prompt</code>. The agent’s messages, thinking, tool calls and diffs become the task’s card and report. <b>Stop</b> sends <code>session/cancel</code>. A follow-up resumes the same session when the agent can (<code>session/load</code>).</p>
    <div class="scroll-x"><table class="table">
      <thead><tr><th scope="col">Wisp Agents mode</th><th scope="col">What the agent may do when it asks</th></tr></thead>
      <tbody><tr><td>${esc(MODES.plan)}</td><td>Read, search and fetch</td></tr><tr><td>${esc(MODES.edits)}</td><td>Read, search, fetch and edit files</td></tr><tr><td>${esc(MODES.auto)}</td><td>Everything</td></tr></tbody>
    </table></div>
    <p>Each <code>session/request_permission</code> is answered by the task’s mode. One the mode refuses comes back on the card with <b>Allow &amp; retry</b>. An agent asks only for what its own settings say to ask about.</p>
    <h2>Test and sign in</h2>
    <p><b>Test</b> starts the agent and opens a session without a prompt, so nothing is spent: it shows the agent’s name and version, whether it can resume, take Wisp Agents’ MCP server and images, or why it can’t start, with one button to fix it (<em>Get Node.js</em>, <em>Get uv</em>, <em>Add key</em>). A signed-out agent signs in from the same page with its own methods (its browser sign-in, its login command, or a key kept in <code>secrets.json</code>), with no terminal.</p>
    <h2>What only the built-ins have</h2>
    <p>ACP doesn’t carry usage limits, several accounts, a model list or a terminal take-over, so an ACP agent runs on the model its own settings pick and has no <b>Open in</b>. For those, use one of the built-ins.</p>
    <h2>The built-in agents</h2>
    <ul class="logos">${AGENTS.map((o) => `<li><a href="/agents/${o.slug}.html">${LOGO(o)}${esc(o.name)}</a></li>`).join('')}</ul>
  </div>
</div>`;
  const desc = 'Run Gemini CLI, goose, Kiro, Qwen Code or any Agent Client Protocol agent with Wisp Agents: added from ACP’s registry, in parallel git worktrees, with a report and diff.';
  return page({
    path: '/agents/acp.html',
    title: 'Run Any ACP Agent in Parallel · Wisp Agents',
    description: desc,
    crumbs: [['Agents', '/agents/'], [ACP.name, '/agents/acp.html']],
    body,
    type: 'article',
    schema: [{
      '@type': 'TechArticle',
      headline: 'Run any ACP agent with Wisp Agents',
      description: desc,
      url: `${SITE}/agents/acp.html`,
      image: `${SITE}/assets/og.png`,
      dateModified: lastmod(['scripts/site.mjs', 'plugins/acp']),
      author: { '@id': `${SITE}/#org` },
      publisher: { '@id': `${SITE}/#org` },
      isPartOf: { '@id': `${SITE}/#website` },
      about: { '@id': `${SITE}/#app` },
      inLanguage: 'en',
    }],
  });
}

function agentsIndex() {
  const body = `
<div class="wrap">
  <header class="pg-head">
    <h1>Every coding agent, one place</h1>
    <p class="lede">Wisp Agents runs the real CLIs you already installed and signed in to, on your own plans. Pick one per task, compare two on the same task, or let a crew mix them.</p>
  </header>
  <ul class="rows agents">
    ${AGENTS.map((a) => `<li><h2>${LOGO(a, 28)}<a href="/agents/${a.slug}.html">${esc(a.name)}</a></h2><p>${a.models}</p><code>${esc(a.bin)}</code></li>`).join('\n    ')}
    <li><h2>${LOGO(ACP, 28)}<a href="/agents/${ACP.slug}.html">${esc(ACP.name)}</a></h2><p>${ACP.examples.slice(0, 6).map(esc).join(', ')} and every other agent that speaks the Agent Client Protocol.</p><code>acp</code></li>
  </ul>
</div>`;
  const desc = 'Wisp Agents runs Claude Code, Codex, Cursor CLI, opencode, GitHub Copilot CLI, Grok Build, Antigravity and any ACP agent in parallel on your own plans, from one place.';
  return page({
    path: '/agents/',
    title: 'Run Claude Code, Codex, Cursor & More · Wisp Agents',
    description: desc,
    crumbs: [['Agents', '/agents/']],
    body,
    schema: [{
      '@type': 'CollectionPage',
      '@id': `${SITE}/agents/#page`,
      name: 'Coding agents supported by Wisp Agents',
      description: desc,
      url: `${SITE}/agents/`,
      isPartOf: { '@id': `${SITE}/#website` },
      mainEntity: {
        '@type': 'ItemList',
        itemListElement: [...AGENTS, ACP].map((a, i) => ({ '@type': 'ListItem', position: i + 1, name: a.name, url: `${SITE}/agents/${a.slug}.html` })),
      },
      inLanguage: 'en',
    }],
  });
}

// ---------- pages from markdown ----------

function mdPage({ path: p, file, title, description, h1, lede = '', base = `${REPO}/blob/main/docs/`, type, schema, under = [] }) {
  const src = readText(file);
  const html = markdown(src.replace(/^# .+\n/m, ''), base);
  const toc = [...html.matchAll(/<h2 id="([^"]+)">(.*?)<\/h2>/g)].map(([, id, t]) => `<li><a href="#${id}">${t}</a></li>`).join('');
  return page({
    path: p,
    title,
    description,
    type,
    schema,
    crumbs: [...under, [h1, p]],
    body: `
<div class="wrap">
  <header class="pg-head"><h1>${esc(h1)}</h1>${lede}</header>
  <div class="two"><article class="prose">${html}</article><nav class="toc" aria-label="On this page"><ul>${toc}</ul></nav></div>
</div>`,
  });
}

const privacyPage = () =>
  mdPage({
    path: '/privacy.html',
    file: path.join(DOCS, 'privacy.md'),
    title: 'Privacy Policy · Wisp Agents',
    description: 'What Wisp Agents, its phone apps, Wisp Agents Cloud and trywisp.dev collect, what stays on your computer, and how to delete your cloud account.',
    h1: 'Privacy policy',
  });

/** The product has no version in its name on the site: release notes written while it was being rebuilt say "v2" and
 * "as v1 did"; readers get "now" and "as before". Code (`action@v1`, `ref=v1`) is left alone. */
export function noVersionNames(md) {
  const keep = [];
  const out = md
    .replace(/`[^`\n]*`/g, (c) => `\u0001${keep.push(c) - 1}\u0001`)
    .replace(/\*\*v2:\s+(\S)/g, (_, c) => `**${c.toUpperCase()}`)
    .replace(/\b([Ii])n v2\b,?/g, (_, i) => (i === 'I' ? 'Now' : 'now'))
    .replace(/\b(?:the )?v2's\s+/g, 'the ')
    .replace(/\bthe v2\s+/g, 'the ')
    .replace(/,? as (?:in |for )?v1(?: did)?\b/g, ', as before')
    .replace(/\(v1 (#\d+)\)/g, '($1)')
    .replace(/\bv1 (#\d+)/g, '$1')
    .replace(/\bmatch v1\b/g, 'match the earlier look')
    .replace(/\bup with v1\b/g, 'up as before')
    .replace(/\bfrom v1\b/g, 'from an earlier wisp')
    .replace(/\bv1's\b/g, "the earlier wisp's")
    .replace(/\b(?:a|the) v1\b/g, 'an earlier wisp')
    .replace(/\b(for|in|to|on) v2\b/g, '$1 wisp')
    .replace(/\bv2\b\s*/g, '')
    .replace(/\bv1\b/g, 'the earlier wisp')
    .replace(/\u0001(\d+)\u0001/g, (_, i) => keep[i]);
  return out;
}

function changelogPage() {
  const src = noVersionNames(readText(path.join(ROOT, 'CHANGELOG.md')));
  // Released versions only: Unreleased describes main, not what `npx wisp-agents` gets. Before the first release
  // there are none: the page shows what's coming in it instead, under its own name.
  const all = src.split(/^(?=## \[)/m);
  const released = all.filter((s) => /^## \[\d/.test(s));
  const upcoming = all.find((s) => /^## \[Unreleased\]/.test(s));
  const releases = released.length || !upcoming ? released : [upcoming.replace(/^## \[Unreleased\][^\n]*/, '## [Coming in the first release]')];
  const section = (r) => {
    const [, version, said] = r.match(/^## \[([^\]]+)\](?:\s*-\s*(\S+))?/);
    // a date only when it is one (a section can say "- unreleased" until its release day)
    const date = /^\d{4}-\d{2}-\d{2}$/.test(said ?? '') ? said : undefined;
    const rest = r.replace(/^.*\n/, '').replace(/^\[[^\]]+\]: \S+[ \t]*$/gm, '');
    const id = `${/^\d/.test(version) ? 'v' : ''}${version.toLowerCase().replace(/[^a-z0-9.-]+/g, '-')}`;
    return { version, date, html: `<section class="release" id="${esc(id)}">
      <h2><a href="#${esc(id)}">${esc(version)}</a>${date ? ` <time datetime="${esc(date)}">${esc(date)}</time>` : ''}</h2>
      ${markdown(rest)}
    </section>` };
  };
  const weeks = [];
  for (const r of releases.map(section)) {
    const d = r.date ? new Date(`${r.date}T00:00:00Z`) : null;
    if (d) d.setUTCDate(d.getUTCDate() - ((d.getUTCDay() + 6) % 7));
    const key = d ? d.toISOString().slice(0, 10) : '';
    if (weeks.at(-1)?.key !== key) weeks.push({ key, d, list: [] });
    weeks.at(-1).list.push(r);
  }
  const weekName = (d) => (d ? `Week of ${d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' })}` : 'Not released yet');
  const list = weeks.map((w, i) => {
    const span = w.list.length > 1 ? `${w.list.at(-1).version} – ${w.list[0].version}` : w.list[0].version;
    return `<details class="rel-week"${i === 0 ? ' open' : ''}>
      <summary><b>${esc(weekName(w.d))}</b><span class="muted">${esc(span)}</span></summary>
      ${w.list.map((r) => r.html).join('\n')}
    </details>`;
  }).join('\n');
  const latest = released[0]?.match(/^## \[([^\]]+)\]/)?.[1];
  const clDesc = `Release notes for Wisp Agents (wisp-agents on npm)${latest ? `, latest ${latest}` : ''}: new features, improvements and fixes.`;
  return page({
    path: '/changelog.html',
    title: 'Wisp Agents Changelog — Releases & Updates',
    description: clDesc,
    crumbs: [['Changelog', '/changelog.html']],
    schema: [{ '@type': 'WebPage', '@id': `${SITE}/changelog.html#page`, name: 'Wisp Agents Changelog', description: clDesc, url: `${SITE}/changelog.html`, isPartOf: { '@id': `${SITE}/#website` }, inLanguage: 'en' }],
    body: `
<div class="wrap">
  <header class="pg-head">
    <h1>What’s new in Wisp Agents</h1>
    <p class="lede">Every release of <code>wisp-agents</code>, a week at a time, newest first. Update with <code>npm install -g wisp-agents</code>, or let the app update itself.</p>
  </header>
  <article class="prose">${list}</article>
</div>
<script>
function openRelease() { var el = location.hash && document.getElementById(location.hash.slice(1)); var wk = el && el.closest('details'); if (wk && !wk.open) { wk.open = true; el.scrollIntoView(); } }
addEventListener('hashchange', openRelease); openRelease();
</script>`,
  });
}

/** What "agents as code" means, for someone who searched for it (docs/agents-as-code.md). */
const AS_CODE = {
  path: '/agents-as-code.html',
  file: 'docs/agents-as-code.md',
  description: 'Agents as code means defining AI agents in version-controlled files you can review, plan and roll back. What it means, a working example, and how to start.',
};
function agentsAsCodePage() {
  const url = `${SITE}${AS_CODE.path}`;
  const org = { '@type': 'Organization', name: 'Wisp Agents', url: `${SITE}/` };
  return mdPage({
    path: AS_CODE.path,
    file: path.join(ROOT, AS_CODE.file),
    title: 'Agents as code: what it means, with examples',
    description: AS_CODE.description,
    h1: 'Agents as code',
    lede: '<p class="lede">Define your AI agents in files, review them like code, and roll them back when they go wrong.</p>',
    base: `${SITE}/`,
    type: 'article',
    schema: [{ '@type': 'Article', headline: 'Agents as code: what it means, with examples', description: AS_CODE.description, url, mainEntityOfPage: url, image: `${SITE}/assets/og.png`, dateModified: lastmod([AS_CODE.file]), author: org, publisher: org }],
  });
}

/** The blog (docs/blog/<slug>.md), newest first. A post earns its place with something you can't read elsewhere:
 * an experiment, a number, a thing that broke. What a feature does belongs in the docs. */
const POSTS = [
  {
    slug: 'what-git-worktrees-dont-isolate',
    date: '2026-12-25',
    h1: 'What git worktrees don’t isolate',
    title: 'What git worktrees don’t isolate between coding agents',
    description: 'We ran two worktrees side by side and made them collide: ports, databases, .env files, git stash and a clean merge that was wrong. With fixes to copy.',
  },
  {
    slug: 'git-worktree-remove-deletes-files',
    date: '2026-12-25',
    h1: 'What git worktree remove deletes without asking',
    title: 'What git worktree remove deletes without asking',
    description: 'We removed worktrees holding seven kinds of leftover work. Ignored files such as .env went without a warning. How to check first, and how to get commits back.',
  },
  {
    slug: 'what-ten-git-worktrees-cost',
    date: '2026-12-25',
    h1: 'What ten git worktrees cost in disk space',
    title: 'What ten git worktrees cost in disk space and time',
    description: 'We measured ten worktrees and three ways to fill node_modules: npm took 426 MB each, pnpm 5 MB, and a copy-on-write copy about nothing.',
  },
  {
    slug: 'which-prompt-wrote-this-line',
    date: '2026-12-25',
    h1: 'Which prompt wrote this line?',
    title: 'Which prompt wrote this line? git blame and coding agents',
    description: 'A squash merge erases which prompt wrote which line. We tested commits, trailers and git notes to see what survives, and what to do instead.',
  },
];
const postDate = (d) => new Date(`${d}T00:00:00Z`).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });
const postPath = (p) => `/blog/${p.slug}.html`;

function postPage(p) {
  const url = `${SITE}${postPath(p)}`;
  const us = { '@type': 'Organization', name: 'Wisp Agents', url: `${SITE}/` };
  return mdPage({
    path: postPath(p),
    file: path.join(DOCS, 'blog', `${p.slug}.md`),
    title: p.title,
    description: p.description,
    h1: p.h1,
    lede: `<p class="muted" style="margin-top:12px"><time datetime="${p.date}">${postDate(p.date)}</time></p>`,
    base: `${SITE}/`,
    under: [['Blog', '/blog/']],
    type: 'article',
    schema: [{ '@type': 'BlogPosting', headline: p.h1, description: p.description, url, mainEntityOfPage: url, image: `${SITE}/assets/og.png`, datePublished: p.date, author: us, publisher: us }],
  });
}

function blogIndex() {
  return page({
    path: '/blog/',
    title: 'Blog · Wisp Agents',
    description: 'Experiments and lessons from running many coding agents at once, with commands you can try yourself.',
    crumbs: [['Blog', '/blog/']],
    body: `
<div class="wrap">
  <header class="pg-head"><h1>Blog</h1><p class="lede">Experiments and lessons from running many coding agents at once.</p></header>
  <div class="prose">${POSTS.map((p) => `<h2><a href="${postPath(p)}">${esc(p.h1)}</a></h2><p>${esc(p.description)}</p><p class="muted"><time datetime="${p.date}">${postDate(p.date)}</time></p>`).join('')}</div>
</div>`,
  });
}

function notFoundPage() {
  return page({
    path: '/404.html',
    title: 'Page not found · Wisp Agents',
    description: 'This page doesn’t exist.',
    noindex: true,
    body: `
<div class="wrap">
  <header class="pg-head">
    <div class="mark spirit" aria-hidden="true">${spiritSvg(CREW[0].code, true)}</div>
    <h1>Nothing here</h1>
    <p class="lede">That page doesn’t exist, or it moved. Try the <a href="/">home page</a>, the <a href="/docs/">docs</a>, the <a href="/docs/guides/">guides</a> or the <a href="/changelog.html">changelog</a>.</p>
  </header>
</div>`,
  });
}

/** A page that compares wisp with another tool, from docs/compare/<slug>.md (its frontmatter is the page's head). */
const comparePath = (slug) => `/guides/${slug}.html`;
const compareSource = (slug) => `docs/compare/${slug}.md`;
function compareRead(slug) {
  const [, head, body] = readText(path.join(ROOT, compareSource(slug))).match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
  const meta = Object.fromEntries(head.split('\n').map((l) => [l.slice(0, l.indexOf(':')), l.slice(l.indexOf(':') + 1).trim()]));
  return { slug, path: comparePath(slug), ...meta, body };
}
// Links in these tables are sentences, not names: they wrap. On a phone two tools fit side by side; the seven at once
// scroll sideways.
const COMPARE_CSS = `.prose .table td + td a { white-space: normal; }
@media (max-width: 600px) { .prose .table :is(td, th) { padding-right: 14px; font-size: 15px; } .prose .table th:nth-child(2):nth-last-child(4) { min-width: 9em; } }`;
function comparePage(slug) {
  const c = compareRead(slug);
  const hub = compareRead(COMPARE[0]);
  const html = markdown(c.body, `${SITE}/`).replaceAll(`href="${SITE}/`, 'href="/');
  const toc = [...html.matchAll(/<h2 id="([^"]+)">(.*?)<\/h2>/g)].map(([, id, t]) => `<li><a href="#${id}">${t}</a></li>`).join('');
  const others = COMPARE.filter((x) => x !== slug).map(compareRead);
  return page({
    path: c.path,
    title: c.title,
    description: c.description,
    type: 'article',
    css: COMPARE_CSS,
    crumbs: slug === hub.slug ? [[c.h1, c.path]] : [[hub.h1, hub.path], [c.h1, c.path]],
    schema: [{
      '@type': 'Article',
      headline: c.h1,
      description: c.description,
      url: `${SITE}${c.path}`,
      mainEntityOfPage: `${SITE}${c.path}`,
      image: `${SITE}/assets/og.png`,
      dateModified: lastmod([compareSource(slug)]),
      author: { '@type': 'Organization', name: 'Wisp Agents', url: `${SITE}/` },
      publisher: { '@type': 'Organization', name: 'Wisp Agents', url: `${SITE}/` },
    }],
    body: `
<div class="wrap">
  <header class="pg-head">
    <h1>${esc(c.h1)}</h1>
    <p class="lede">${esc(c.lede)}</p>
    <div class="cta"><a class="btn primary" href="/app.html">Get Wisp Agents</a><a class="plain" href="/docs/start/first-task/">Your first task</a></div>
  </header>
  <div class="two"><article class="prose">${html}
    <h2>More comparisons</h2>
    <ul>${others.map((o) => `<li><a href="${o.path}">${esc(o.h1)}</a></li>`).join('')}</ul>
  </article><nav class="toc" aria-label="On this page"><ul>${toc}</ul></nav></div>
</div>`,
  });
}

/** An old address kept alive: the page says where it went. GitHub Pages can't send a 301, so search engines follow the
 * instant refresh and the canonical link. No robots noindex here: it would drop the old address instead of moving it. */
function redirectPage(from, to, title) {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>${esc(title)} · Wisp Agents</title>
<link rel="canonical" href="${to.startsWith('http') ? to : `${SITE}${to}`}" />
<meta http-equiv="refresh" content="0; url=${esc(to)}" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<style>body{font:16px/1.6 system-ui,sans-serif;margin:3rem auto;max-width:36rem;padding:0 1rem}</style>
</head>
<body>
<p>This page moved: <a href="${esc(to)}">${esc(title)}</a>.</p>
<script>location.replace(${JSON.stringify(to)} + location.hash)</script>
</body>
</html>
`;
}

// ---------- llms.txt, robots.txt ----------

function llmsTxt() {
  return `# Wisp Agents

> Wisp Agents: the control room for your coding agents. An open-source app, terminal UI and CLI that runs Claude Code, Codex, Cursor CLI, opencode, GitHub Copilot CLI, Grok Build, Antigravity and any Agent Client Protocol (ACP) agent in parallel (each task in its own git worktree, on your own plans), lets you declare agents, crew, machines, skills and MCP servers as code in a repo's .wisp/ folder, and keeps every task next to the code it wrote (wisp blame, wisp resume). Desktop app for macOS, Windows and Linux; phone apps for iPhone and Android; Wisp Agents Cloud and self-hosted Grids for always-on agents.

Install: \`npm install -g wisp-agents\` (Node.js 18+), \`brew install --cask wispagents/tap/wisp\` (desktop app), or \`npx wisp-agents\` to try it. Every feature works from the desktop app, the phone app, \`wisp tui\` and the CLI, and from your own agent through \`wisp mcp\`.

## Docs

- [Docs index for agents](${SITE}/docs/llms.txt): every docs page as markdown, with a one-line summary
- [All docs in one file](${SITE}/docs/llms-full.txt)
- [Install](${SITE}/docs/start/install.md)
- [Your first task](${SITE}/docs/start/first-task.md)
- [CLI reference](${SITE}/docs/reference/cli.md)
- [MCP tools](${SITE}/docs/reference/mcp-tools.md)

## Pages

- [Home](${SITE}/): what Wisp Agents is, Declare · Run · Track
- [Agents as code](${SITE}${AS_CODE.path}): what it means, a working example, and how to start
${POSTS.map((p) => `- [${p.h1}](${SITE}${postPath(p)}): ${p.description}`).join('\n')}
- [Get the app](${SITE}/app.html): desktop downloads, the iPhone and Android apps
- [Wisp Agents Cloud](${SITE}/cloud.html): your own instance on a server; self-hosted Grids
- [Agents](${SITE}/agents/): how Wisp Agents runs each coding agent
${AGENTS.map((a) => `- [${a.name}](${SITE}/agents/${a.slug}.html): flags, modes, models`).join('\n')}
- [Any ACP agent](${SITE}/agents/acp.html): Gemini CLI, goose, Kiro, Qwen Code and the rest of ACP's registry, added from Settings → Agents
- [Use Wisp Agents from your agent](${SITE}/docs/integrations/your-agent.md): MCP server and skill
${COMPARE.map(compareRead).map((c) => `- [${c.h1}](${SITE}${c.path}): ${c.description}`).join('\n')}
- [Changelog](${SITE}/changelog.html)
- [Privacy](${SITE}/privacy.html)

## Source

- [GitHub](${REPO}): MIT
- [npm: wisp-agents](https://www.npmjs.com/package/wisp-agents)
`;
}

const ROBOTS = `User-agent: *
Allow: /

Sitemap: ${SITE}/sitemap.xml
Sitemap: ${SITE}/docs/sitemap-index.xml
`;

// ---------- build ----------

function lastmod(files) {
  try {
    return execFileSync('git', ['log', '-1', '--format=%cs', '--', ...files], { cwd: ROOT, encoding: 'utf8' }).trim() || today();
  } catch {
    return today();
  }
}
const today = () => new Date().toISOString().slice(0, 10);

export function build(out = DOCS) {
  const field = fieldData(ROOT);
  const pages = [
    { path: '/', file: 'index.html', html: landing(field), sources: ['scripts/site.mjs', 'scripts/site-home.mjs', 'scripts/site-demo.json', 'docs/site.css', 'docs/field.css', 'docs/assets/field'], priority: '1.0' },
    { path: '/app.html', file: 'app.html', html: appPage(), sources: ['scripts/site.mjs'], priority: '0.9' },
    { path: '/cloud.html', file: 'cloud.html', html: cloudPage(), sources: ['scripts/site.mjs'], priority: '0.8' },
    { path: AS_CODE.path, file: 'agents-as-code.html', html: agentsAsCodePage(), sources: [AS_CODE.file], priority: '0.9' },
    { path: '/agents/', file: 'agents/index.html', html: agentsIndex(), sources: ['scripts/site.mjs'], priority: '0.8' },
    ...AGENTS.map((a) => ({ path: `/agents/${a.slug}.html`, file: `agents/${a.slug}.html`, html: agentPage(a), sources: ['scripts/site.mjs', `plugins/${a.id}`], priority: '0.8' })),
    { path: '/agents/acp.html', file: 'agents/acp.html', html: acpPage(), sources: ['scripts/site.mjs', 'plugins/acp'], priority: '0.8' },
    // integrations live in the docs now (your agent, MCP, the reference); docs/integrations.md describes an older API
    { path: '/integrations.html', file: 'integrations.html', html: redirectPage('/integrations.html', '/docs/integrations/your-agent/', 'Use Wisp Agents from your agent or editor'), noindex: true },
    { path: '/blog/', file: 'blog/index.html', html: blogIndex(), sources: ['docs/blog'], priority: '0.6' },
    ...POSTS.map((p) => ({ path: postPath(p), file: `blog/${p.slug}.html`, html: postPage(p), sources: [`docs/blog/${p.slug}.md`], priority: '0.7' })),
    { path: '/changelog.html', file: 'changelog.html', html: changelogPage(), sources: ['CHANGELOG.md'], priority: '0.5' },
    { path: '/privacy.html', file: 'privacy.html', html: privacyPage(), sources: ['docs/privacy.md'], priority: '0.3' },
    { path: '/404.html', file: '404.html', html: notFoundPage(), noindex: true },
    ...COMPARE.map((slug) => ({ path: comparePath(slug), file: `guides/${slug}.html`, html: comparePage(slug), sources: [compareSource(slug)], priority: '0.8' })),
    // the old guides now live in the docs: each address sends its readers (and search engines) there
    { path: '/guides/', file: 'guides/index.html', html: redirectPage('/guides/', '/docs/guides/', 'Guides'), noindex: true },
    ...MOVED_GUIDES.map(([slug, to, title]) => ({ path: `/guides/${slug}.html`, file: `guides/${slug}.html`, html: redirectPage(`/guides/${slug}.html`, to, title), noindex: true })),
  ];
  for (const p of pages) {
    fs.mkdirSync(path.dirname(path.join(out, p.file)), { recursive: true });
    fs.writeFileSync(path.join(out, p.file), p.html);
  }
  fs.writeFileSync(path.join(out, 'field.json'), JSON.stringify(field.commits)); // the home page's flowers
  fs.writeFileSync(path.join(out, 'llms.txt'), llmsTxt());
  fs.writeFileSync(path.join(out, 'robots.txt'), ROBOTS);
  const urls = pages.filter((p) => !p.noindex).map((p) => `  <url>\n    <loc>${SITE}${p.path}</loc>\n    <lastmod>${lastmod(p.sources)}</lastmod>\n    <priority>${p.priority}</priority>\n  </url>`);
  fs.writeFileSync(path.join(out, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join('\n')}\n</urlset>\n`);
  return pages;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const out = path.resolve(process.argv[2] || DOCS);
  const pages = build(out);
  console.log(`site: ${pages.length} pages + sitemap.xml (${pages.filter((p) => !p.noindex).length} urls), llms.txt, robots.txt → ${path.relative(process.cwd(), out) || '.'}`);
}
