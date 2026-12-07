// What the agent reads about a picked element (ADR-0191 §1): its short name, a selector that finds it again, its words,
// its HTML (cut, form values and scripts left out) and the styles that shape how it looks. Tested in test/pick.test.ts.

const MAX_HTML = 2000;
const MAX_TEXT = 300;
/** The computed styles worth an agent's attention: box, type, colour, layout. */
export const STYLE_KEYS = [
  'display',
  'position',
  'width',
  'height',
  'margin',
  'padding',
  'border',
  'border-radius',
  'background-color',
  'color',
  'font-family',
  'font-size',
  'font-weight',
  'line-height',
  'gap',
  'flex-direction',
  'justify-content',
  'align-items',
  'grid-template-columns',
  'box-shadow',
  'opacity',
  'z-index',
] as const;

const cssId = (s: string): string => (typeof globalThis.CSS?.escape === 'function' ? CSS.escape(s) : s.replace(/[^\w-]/g, (c) => `\\${c}`));

/** Classes a person wrote, not a build's hash (`css-1x2y3z`, `sc-AbCd`, `_3fA9`). */
export function stableClasses(el: Element): string[] {
  return [...el.classList].filter((c) => !/^(css|sc|jsx|svelte|emotion)-|^_[\w-]{4,}$|\d{3,}|^[a-z]{1,2}[A-Z0-9][\w-]{4,}$/.test(c)).slice(0, 3);
}

/** `div.card.pro`, `button#buy`, `a`. */
export function shortName(el: Element): string {
  const tag = el.tagName.toLowerCase();
  if (el.id && !/\d{3,}/.test(el.id)) return `${tag}#${el.id}`;
  const cls = stableClasses(el);
  return cls.length ? `${tag}.${cls.join('.')}` : tag;
}

/** A selector that finds this element again on the page: from the nearest id, each step by tag, class and position. */
export function selectorOf(el: Element): string {
  const steps: string[] = [];
  let at: Element | null = el;
  while (at && at.nodeType === 1 && steps.length < 6) {
    const tag = at.tagName.toLowerCase();
    if (tag === 'html' || tag === 'body') break;
    if (at.id && !/\d{3,}/.test(at.id)) {
      steps.unshift(`#${cssId(at.id)}`);
      break;
    }
    let step = tag;
    const cls = stableClasses(at);
    if (cls.length) step += cls.map((c) => `.${cssId(c)}`).join('');
    const parent: Element | null = at.parentElement;
    if (parent) {
      const same = [...parent.children].filter((c) => c.tagName === at?.tagName);
      if (same.length > 1) step += `:nth-of-type(${same.indexOf(at) + 1})`;
    }
    steps.unshift(step);
    at = parent;
  }
  return steps.join(' > ');
}

/** Its words on one line, cut. */
export function wordsOf(el: Element): string {
  const raw = (el as HTMLElement).innerText ?? el.textContent ?? '';
  const one = raw.replace(/\s+/g, ' ').trim();
  return one.length > MAX_TEXT ? `${one.slice(0, MAX_TEXT)}…` : one;
}

/** Its HTML without what never goes to an agent: scripts, styles, form values, inline data images; cut. */
export function htmlOf(el: Element): string {
  const copy = el.cloneNode(true) as Element;
  for (const x of copy.querySelectorAll('script, style, noscript, template')) x.remove();
  const all = [copy, ...copy.querySelectorAll('*')];
  for (const x of all) {
    if (x.tagName === 'INPUT' || x.tagName === 'TEXTAREA' || x.tagName === 'SELECT') x.removeAttribute('value');
    for (const a of [...x.attributes]) {
      if (/^on/i.test(a.name) || (a.name === 'src' && a.value.startsWith('data:')) || a.name === 'srcset') x.removeAttribute(a.name);
      else if (a.value.length > 200) x.setAttribute(a.name, `${a.value.slice(0, 200)}…`);
    }
  }
  const html = copy.outerHTML.replace(/\s+/g, ' ');
  return html.length > MAX_HTML ? `${html.slice(0, MAX_HTML)}…` : html;
}

/** The styles that matter, the ones not at their initial value: `padding: 20px; border-radius: 14px`. */
export function stylesOf(style: Pick<CSSStyleDeclaration, 'getPropertyValue'>): string {
  const skip = new Set(['', 'none', 'normal', 'auto', '0px', 'static', 'rgba(0, 0, 0, 0)', '1', '0px none rgb(0, 0, 0)', 'start']);
  return STYLE_KEYS.map((k) => [k, style.getPropertyValue(k).trim()] as const)
    .filter(([, v]) => !skip.has(v))
    .map(([k, v]) => `${k}: ${v}`)
    .join('; ');
}
