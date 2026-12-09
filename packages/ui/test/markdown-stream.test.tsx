// A streaming answer grows its last paragraph a token at a time. Its <p> and its runs of text keep their nodes: one put
// in place of the old per token made WebKit clamp the page to its height without it, so a view following the end
// jumped up by the paragraph several times a second ("the task page scrolls randomly").
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { createSignal } from 'solid-js';
import { Markdown } from '../src/content/rich.ts';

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
