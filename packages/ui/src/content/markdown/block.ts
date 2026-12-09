// Block Markdown: headings (ATX and setext), fences, indented code, rules, quotes, lists, tables,
// `<details>`, paragraphs.
// Line based and forgiving: an unclosed fence runs to the end, so a streaming answer renders
// while it's still arriving.
import type { Block, CellAlign, Inline } from './ast.ts';
import { parseInline } from './inline.ts';
import { list } from './list.ts';
import { splitRow, DELIM } from './table.ts';
import { blank, DETAILS, DETAILS_END, FENCE, HEADING, HR, QUOTE, SETEXT, startsBlock, SUMMARY } from './patterns.ts';

export interface Parsed {
  readonly block: Block;
  readonly end: number;
}

function fence(lines: readonly string[], i: number): Parsed | undefined {
  const m = FENCE.exec(lines[i] ?? '');
  if (!m) return undefined;
  const indent = (m[1] ?? '').length;
  const marker = m[2] ?? '```';
  const closer = new RegExp(`^ {0,3}${marker[0] === '`' ? '`' : '~'}{${marker.length},}[ \\t]*$`);
  const body: string[] = [];
  let j = i + 1;
  for (; j < lines.length; j++) {
    const line = lines[j] ?? '';
    if (closer.test(line)) return { block: { t: 'code', lang: m[3] ?? '', v: body.join('\n'), open: false }, end: j + 1 };
    // Content keeps its own indentation, less the fence's.
    body.push(line.replace(new RegExp(`^ {0,${indent}}`), ''));
  }
  // No closer yet: the answer is still arriving, so a renderer that needs the whole body (a diagram) waits.
  return { block: { t: 'code', lang: m[3] ?? '', v: body.join('\n'), open: true }, end: j };
}

function details(lines: readonly string[], i: number): Parsed | undefined {
  const m = DETAILS.exec(lines[i] ?? '');
  if (!m) return undefined;
  let j = i + 1;
  const s = SUMMARY.exec(lines[j] ?? '');
  const summary = s ? parseInline((s[1] ?? '').trim()) : null;
  if (s) j++;
  const body: string[] = [];
  // Nested `<details>` close their own `</details>`, so only the matching one ends this block.
  let depth = 0;
  for (; j < lines.length; j++) {
    const line = lines[j] ?? '';
    if (DETAILS_END.test(line)) {
      if (depth === 0) return { block: { t: 'details', open: m[1] !== undefined, summary, c: parseBlocks(body), closed: true }, end: j + 1 };
      depth--;
    } else if (DETAILS.test(line)) depth++;
    body.push(line);
  }
  return { block: { t: 'details', open: m[1] !== undefined, summary, c: parseBlocks(body), closed: false }, end: j };
}

function heading(lines: readonly string[], i: number): Parsed | undefined {
  const m = HEADING.exec(lines[i] ?? '');
  if (!m) return undefined;
  const level = (m[1] ?? '#').length as 1 | 2 | 3 | 4 | 5 | 6;
  return { block: { t: 'heading', level, c: parseInline(m[2] ?? '') }, end: i + 1 };
}

function rule(lines: readonly string[], i: number): Parsed | undefined {
  return HR.test(lines[i] ?? '') ? { block: { t: 'hr' }, end: i + 1 } : undefined;
}

function quote(lines: readonly string[], i: number): Parsed | undefined {
  if (!QUOTE.test(lines[i] ?? '')) return undefined;
  const body: string[] = [];
  let j = i;
  for (; j < lines.length; j++) {
    const line = lines[j] ?? '';
    if (QUOTE.test(line)) body.push(line.replace(QUOTE, ''));
    // A lazy line carries on the quote's paragraph.
    else if (!blank(line) && !blank(body[body.length - 1]) && !startsBlock(line)) body.push(line);
    else break;
  }
  return { block: { t: 'quote', c: parseBlocks(body) }, end: j };
}

function table(lines: readonly string[], i: number): Parsed | undefined {
  const head = lines[i] ?? '';
  const delim = lines[i + 1];
  if (!head.includes('|') || delim === undefined || !delim.includes('|') || !DELIM.test(delim)) return undefined;
  const align: CellAlign[] = splitRow(delim).map((c) => {
    const cell = c.trim();
    if (cell.startsWith(':') && cell.endsWith(':')) return 'center';
    if (cell.endsWith(':')) return 'right';
    return cell.startsWith(':') ? 'left' : null;
  });
  const headCells = splitRow(head);
  if (headCells.length !== align.length) return undefined;
  const cells = (row: readonly string[]): Inline[][] => align.map((_, k) => parseInline((row[k] ?? '').trim()));
  const rows: Inline[][][] = [];
  let j = i + 2;
  for (; j < lines.length && !blank(lines[j]) && (lines[j] ?? '').includes('|'); j++) rows.push(cells(splitRow(lines[j] ?? '')));
  return { block: { t: 'table', align, head: cells(headCells), rows }, end: j };
}

function indented(lines: readonly string[], i: number): Parsed | undefined {
  if (!/^ {4}/.test(lines[i] ?? '')) return undefined;
  const body: string[] = [];
  let j = i;
  for (; j < lines.length && (blank(lines[j]) || /^ {4}/.test(lines[j] ?? '')); j++) body.push((lines[j] ?? '').slice(4));
  while (body.length > 0 && blank(body[body.length - 1])) body.pop();
  // Trailing blank lines belong to the gap after the block, not to the code.
  while (j > i && blank(lines[j - 1])) j--;
  return { block: { t: 'code', lang: '', v: body.join('\n'), open: false }, end: j };
}

/**
 * Whether a lone `-` underline may still be a list opener on its way in: followed by a space (`- ` waiting
 * for its text) or the last line of the text so far. Agents write `Steps:\n- a` with no blank line, so
 * while it streams the prose line must stay a paragraph instead of flashing as an h2.
 */
function listOpenerInFlight(lines: readonly string[], j: number): boolean {
  const line = lines[j] ?? '';
  if (!/^ {0,3}-[ \t]*$/.test(line)) return false;
  if (/-[ \t]+$/.test(line)) return true;
  for (let k = j + 1; k < lines.length; k++) if (!blank(lines[k])) return false;
  return true;
}

function paragraph(lines: readonly string[], i: number): Parsed {
  const body: string[] = [];
  let j = i;
  for (; j < lines.length; j++) {
    const line = lines[j] ?? '';
    // A setext underline turns the lines above it into a heading; checked before the rule test,
    // since `---` under text is an h2, not a paragraph and a rule.
    const setext = j > i ? SETEXT.exec(line) : null;
    if (setext && !listOpenerInFlight(lines, j)) {
      const level = (setext[1] ?? '=')[0] === '=' ? 1 : 2;
      return { block: { t: 'heading', level, c: parseInline(body.join('\n').replace(/\s+$/, '')) }, end: j + 1 };
    }
    if (blank(line) || (j > i && (startsBlock(line) || table(lines, j)))) break;
    body.push(line.replace(/^\s+/, ''));
  }
  return { block: { t: 'paragraph', c: parseInline(body.join('\n').replace(/\s+$/, '')) }, end: j };
}

/** Parses lines into blocks; lists and quotes call back in for their content. */
export function parseBlocks(lines: readonly string[]): Block[] {
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    if (blank(lines[i])) {
      i++;
      continue;
    }
    const r = fence(lines, i) ?? details(lines, i) ?? heading(lines, i) ?? rule(lines, i) ?? quote(lines, i) ?? list(lines, i, parseBlocks) ?? table(lines, i) ?? indented(lines, i) ?? paragraph(lines, i);
    out.push(r.block);
    i = r.end;
  }
  return out;
}

/** Markdown source → blocks. Tabs count as four spaces; Windows line ends are fine. */
export function parseMarkdown(source: string): Block[] {
  return parseBlocks(source.replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n'));
}

/** Cached state for incremental streaming markdown parsing (O(tail) per appended chunk instead of O(N²)). */
export interface MarkdownStreamState {
  readonly source: string;
  readonly blocks: readonly Block[];
  /** Line index where each block ended (0-based, exclusive), relative to the full source. */
  readonly ends: readonly number[];
  /** Character offset of line `cutLine` in `source` (only valid when `!hasCR`). */
  readonly cutLine: number;
  readonly cutChar: number;
  readonly hasCR: boolean;
}

function parseBlocksTracked(lines: readonly string[], lineOffset: number): { blocks: Block[]; ends: number[] } {
  const blocks: Block[] = [];
  const ends: number[] = [];
  let i = 0;
  while (i < lines.length) {
    if (blank(lines[i])) {
      i++;
      continue;
    }
    const r = fence(lines, i) ?? details(lines, i) ?? heading(lines, i) ?? rule(lines, i) ?? quote(lines, i) ?? list(lines, i, parseBlocks) ?? table(lines, i) ?? indented(lines, i) ?? paragraph(lines, i);
    blocks.push(r.block);
    ends.push(lineOffset + r.end);
    i = r.end;
  }
  return { blocks, ends };
}

function advanceNewlines(source: string, fromChar: number, count: number): number {
  let pos = fromChar;
  for (let n = 0; n < count; n++) {
    const nl = source.indexOf('\n', pos);
    if (nl < 0) return -1;
    pos = nl + 1;
  }
  return pos;
}

/**
 * Incremental markdown parser for streaming text: when `source` appends to `prev.source`, blocks strictly before the
 * last two blocks are immutable (no cross-block references exist, and keeping 2 tail blocks guards setext/list-opener
 * lookahead), so only the tail slice is normalized and parsed, and prior block objects keep referential identity.
 */
export function parseMarkdownStream(source: string, prev?: MarkdownStreamState): MarkdownStreamState {
  if (prev && source === prev.source) return prev;
  if (prev && !prev.hasCR && prev.blocks.length >= 3 && source.startsWith(prev.source) && !source.includes('\r', prev.source.length)) {
    const safe = prev.blocks.length - 2;
    const cutLine = prev.ends[safe - 1] ?? 0;
    const cutChar = advanceNewlines(source, prev.cutChar, cutLine - prev.cutLine);
    if (cutChar >= 0) {
      const tail = source.slice(cutChar);
      const tailLines = (tail.includes('\t') ? tail.replace(/\t/g, '    ') : tail).split('\n');
      const parsed = parseBlocksTracked(tailLines, cutLine);
      const blocks = prev.blocks.slice(0, safe);
      const ends = prev.ends.slice(0, safe);
      for (let i = 0; i < parsed.blocks.length; i++) {
        blocks.push(parsed.blocks[i]!);
        ends.push(parsed.ends[i]!);
      }
      return { source, blocks, ends, cutLine, cutChar, hasCR: false };
    }
  }
  const hasCR = source.includes('\r');
  const norm = (hasCR ? source.replace(/\r\n?/g, '\n') : source).replace(/\t/g, '    ');
  const parsed = parseBlocksTracked(norm.split('\n'), 0);
  return { source, blocks: parsed.blocks, ends: parsed.ends, cutLine: 0, cutChar: 0, hasCR };
}
