import { describe, expect, test } from 'vitest';
import { createSignal } from 'solid-js';
import { mount, part, tick } from './helpers.tsx';
import { Answer, type AnswerCommentAt, type AnswerCommentMark } from '../src/index.ts';
import { COMMENT_WORDS, locate, quoteOf } from '../src/blocks/comment-range.ts';

describe('F-page-10: comments on an answer (v1 comments.js)', () => {
  test('F-page-10: locate_finds_the_words_across_text_nodes_with_whitespace_runs_as_one_v1_find_range', () => {
    // a selection across two paragraphs reads "one two\n\nthree"; the text nodes have the break in their own way
    const texts = ['Intro: one ', 'two', '\n  \n', 'three four'];
    expect(locate(texts, 'one two\n\nthree')).toEqual({ from: [0, 7], to: [3, 5] });
    expect(locate(texts, 'two')).toEqual({ from: [1, 0], to: [1, 3] });
    expect(locate(texts, 'missing')).toBeUndefined();
    expect(locate(texts, '   ')).toBeUndefined();
    expect(locate([], 'x')).toBeUndefined();
    // <p>one</p><p>two</p> has no whitespace node between them: the break the walk adds stands in for it
    expect(locate(['one', ' ', 'two'], 'one\n\ntwo')).toEqual({ from: [0, 0], to: [2, 3] });
    expect(quoteOf(' a ')).toBeUndefined();
    expect(quoteOf('x'.repeat(700))?.length).toBe(600);
  });

  test('F-page-10: a_block_takes_a_comment_from_its_button_and_shows_its_number_once_kept_v1_comments', async () => {
    const [marks, setMarks] = createSignal<readonly AnswerCommentMark[]>([]);
    const added: [AnswerCommentAt, string][] = [];
    const comment = {
      marks,
      next: () => marks().length + 1,
      label: (at: AnswerCommentAt) => `Text · ${at.i}`,
      add: (at: AnswerCommentAt, note: string) => {
        added.push([at, note]);
        setMarks([...marks(), { n: marks().length + 1, i: at.i, note }]);
      },
    };
    const blocks = [{ type: 'markdown', text: 'Hello there' }, { type: 'next', items: ['Ship it'] }];
    const host = mount(() => <Answer blocks={blocks} ctx={{ comment }} />);
    // the buttons-already blocks (next, actions, question, blocked) take none
    const buttons = host.querySelectorAll('[data-part="answer.block.comment"]');
    expect(buttons).toHaveLength(1);
    expect(buttons[0]?.closest('[data-kit="answer-block"]')?.getAttribute('data-type')).toBe('markdown');
    (buttons[0] as HTMLButtonElement).click();
    const card = part('answer.comment.card');
    expect(card).not.toBeNull();
    expect(card?.textContent).toContain('Text · 0');
    const box = card?.querySelector('textarea');
    if (!box) throw new Error('no note box');
    box.value = 'Say it shorter';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, bubbles: true }));
    expect(added).toEqual([[{ i: 0, block: blocks[0] }, 'Say it shorter']]);
    expect(part('answer.comment.card')).toBeNull();
    await tick();
    // kept: the block is ringed, its number in the corner
    const mark = host.querySelector('[data-kit="cmt-corners"] [data-part="answer.comment.mark"]');
    expect(mark?.textContent).toBe('1');
    expect(mark?.getAttribute('title')).toBe('Say it shorter');
    expect(host.querySelector('[data-kit="cmt-ring"]')).not.toBeNull();
  });

  test('F-page-10: escape_lets_the_card_go_and_nothing_is_kept_and_an_answer_without_a_host_offers_no_comments', () => {
    const added: unknown[] = [];
    const comment = { marks: () => [], next: () => 1, label: () => 'Text', add: (...a: unknown[]) => void added.push(a) };
    const host = mount(() => <Answer blocks={[{ type: 'markdown', text: 'Hi' }]} ctx={{ comment }} />);
    (host.querySelector('[data-part="answer.block.comment"]') as HTMLButtonElement).click();
    part('answer.comment.card')?.querySelector('textarea')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(part('answer.comment.card')).toBeNull();
    expect(added).toEqual([]);
    const share = mount(() => <Answer blocks={[{ type: 'markdown', text: 'Hi' }]} ctx={{}} />);
    expect(share.querySelector('[data-part="answer.block.comment"]')).toBeNull();
  });

  // 2026-12-04 (comments on a phone): a finger has no hover, so a block's Comment came up only where the browser
  // happens to keep a tap's :hover; the block a finger touches now shows it (v1 comments.js `cmt-touch`)
  const host = (n = 1) => {
    const comment = { marks: () => [], next: () => n, label: (at: AnswerCommentAt) => `Text · ${at.i}`, add: () => undefined };
    const blocks = [
      { type: 'markdown', text: 'One two three' },
      { type: 'markdown', text: 'Four five six' },
      { type: 'task', id: 'abc' },
    ];
    return mount(() => <Answer blocks={blocks} ctx={{ comment }} />);
  };
  const touchDown = (el: Element, pointerType = 'touch'): void => void el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, pointerType, isPrimary: true }));

  test('F-page-10: a_finger_on_a_block_brings_up_its_comment_and_another_block_or_elsewhere_takes_it_away', () => {
    const box = host();
    const [a, b] = [...box.querySelectorAll('[data-kit="answer-block"]')];
    if (!a || !b) throw new Error('no blocks');
    touchDown(a.querySelector('p') ?? a);
    expect(a.hasAttribute('data-cmt-touch')).toBe(true);
    touchDown(b.querySelector('p') ?? b);
    expect(a.hasAttribute('data-cmt-touch'), 'one block at a time').toBe(false);
    expect(b.hasAttribute('data-cmt-touch')).toBe(true);
    touchDown(document.body);
    expect(b.hasAttribute('data-cmt-touch'), 'a touch elsewhere lets it go').toBe(false);
    touchDown(a, 'mouse');
    expect(a.hasAttribute('data-cmt-touch'), 'a mouse has its hover').toBe(false);
    const css = Object.entries(import.meta.glob<string>('../src/css/answer-comments.css', { query: '?raw', import: 'default', eager: true }))[0]?.[1] ?? '';
    expect(css).toContain("[data-kit='answer-block'][data-cmt-touch] > [data-kit='cmt-add']");
  });

  test('F-page-10: a_block_that_is_one_control_keeps_its_comment_up_on_touch_and_others_do_not', () => {
    const box = host();
    const adds = [...box.querySelectorAll<HTMLElement>('[data-part="answer.block.comment"]')];
    expect(adds.map((b) => b.closest('[data-kit="answer-block"]')?.getAttribute('data-type') + ':' + b.hasAttribute('data-whole'))).toEqual(['markdown:false', 'markdown:false', 'task:true']);
  });

  test('F-page-10: words_handed_to_a_block_by_the_phone_menu_open_the_card_on_those_words', () => {
    const box = host();
    const b = box.querySelectorAll('[data-kit="answer-block"]')[1] as HTMLElement;
    const text = b.querySelector('p')?.firstChild as Text;
    const r = document.createRange();
    r.setStart(text, 5);
    r.setEnd(text, 9);
    b.dispatchEvent(new CustomEvent(COMMENT_WORDS, { detail: r }));
    const card = part('answer.comment.card');
    expect(card?.querySelector('[data-kit="cmt-code"]')?.textContent).toBe('five');
    expect(card?.textContent).toContain('Text · 1');
    // a pointer's hint names ⌘↵
    expect(card?.querySelector('[data-kit="cmt-hint"]')?.textContent).toContain('⌘↵');
  });

  test('F-page-10: a_touch_screens_card_hint_has_no_keys', () => {
    const was = window.matchMedia;
    window.matchMedia = ((q: string) => ({ matches: q === '(hover: none)', media: q, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
    try {
      const box = host();
      (box.querySelector('[data-part="answer.block.comment"]') as HTMLButtonElement).click();
      expect(part('answer.comment.card')?.querySelector('[data-kit="cmt-hint"]')?.textContent).toBe('It goes with your next follow-up');
    } finally {
      window.matchMedia = was;
    }
  });
});
