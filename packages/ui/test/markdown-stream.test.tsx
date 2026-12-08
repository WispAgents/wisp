// A streaming answer grows its last paragraph a token at a time. Its <p> and its runs of text keep their nodes: one put
// in place of the old per token made WebKit clamp the page to its height without it, so a view following the end
// jumped up by the paragraph several times a second ("the task page scrolls randomly").
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { createSignal } from 'solid-js';
import { Markdown } from '../src/content/rich.ts';
import { parseMarkdown, parseMarkdownStream, type MarkdownStreamState } from '../src/content/markdown/block.ts';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = '';
});

test('a paragraph streaming in keeps its node and its text node as words land', () => {
  const host = document.createElement('div');
  document.body.append(host);
  const [src, setSrc] = createSignal('Intro.\n\nThe flake comes');
  dispose = render(() => <Markdown source={src()} />, host);
  const p = host.querySelectorAll('[data-kit="md-p"]')[1];
  const text = p?.firstChild;
  const removed: Node[] = [];
  new MutationObserver((rs) => rs.forEach((r) => removed.push(...r.removedNodes))).observe(host, { childList: true, subtree: true });
  setSrc('Intro.\n\nThe flake comes from a timer');
  setSrc('Intro.\n\nThe flake comes from a timer that fires late.');
  const after = host.querySelectorAll('[data-kit="md-p"]')[1];
  expect(after).toBe(p);
  expect(after?.firstChild).toBe(text);
  expect(after?.textContent).toBe('The flake comes from a timer that fires late.');
  expect(host.querySelectorAll('[data-kit="md-p"]')[0]?.textContent).toBe('Intro.');
});

test('a paragraph that turns bold mid-stream draws the bold, and later words keep their own node', () => {
  const host = document.createElement('div');
  document.body.append(host);
  const [src, setSrc] = createSignal('Run it **now');
  dispose = render(() => <Markdown source={src()} />, host);
  setSrc('Run it **now** then');
  const p = host.querySelector('[data-kit="md-p"]');
  expect(p?.querySelector('[data-kit="md-strong"]')?.textContent).toBe('now');
  const tail = p?.lastChild;
  setSrc('Run it **now** then wait.');
  expect(p?.lastChild).toBe(tail);
  expect(p?.textContent).toBe('Run it now then wait.');
  // a paragraph that becomes another block draws that block
  setSrc('# Done');
  expect(host.querySelector('[data-kit="md-p"]')).toBeNull();
  expect(host.querySelector('[data-kit="md-heading"]')?.textContent).toBe('Done');
});

test('parseMarkdownStream matches parseMarkdown at every streaming chunk and preserves earlier block identity', () => {
  const doc = [
    '# Heading 1',
    '',
    'First paragraph with **bold** and `code`.',
    '',
    'Steps:',
    '- alpha',
    '- beta',
    '',
    'Setext title',
    '---',
    '',
    '```ts',
    'const x = 1;',
    'const y = 2;',
    '```',
    '',
    '| A | B |',
    '|---|---|',
    '| 1 | 2 |',
    '| 3 | 4 |',
    '',
    '> quoted line',
    '> second line',
    '',
    '<details>',
    '<summary>More</summary>',
    'inside',
    '</details>',
    '',
    'Final paragraph.',
  ].join('\n');
  let state: MarkdownStreamState | undefined;
  let prevFirst: unknown;
  for (let len = 1; len <= doc.length; len += 3) {
    const slice = doc.slice(0, len);
    state = parseMarkdownStream(slice, state);
    expect(state.blocks, `mismatch at len=${len}`).toEqual(parseMarkdown(slice));
    if (state.blocks.length >= 4) {
      if (prevFirst === undefined) prevFirst = state.blocks[0];
      else expect(state.blocks[0], 'earlier finalized block keeps exact reference').toBe(prevFirst);
    }
  }
  state = parseMarkdownStream(doc, state);
  expect(state.blocks).toEqual(parseMarkdown(doc));
});
