import { describe, expect, it } from 'vitest';
import { htmlOf, selectorOf, shortName, stableClasses, stylesOf, wordsOf } from '../src/pick.ts';

function page(html: string): Document {
  document.body.innerHTML = html;
  return document;
}

describe('what the agent reads about a pick', () => {
  it('names it short, skipping build hashes, and finds it again', () => {
    const d = page('<main><div class="cards"><div class="card">a</div><div class="card pro css-1x2y3z">b</div></div></main>');
    const el = d.querySelectorAll('.card')[1] as Element;
    expect(stableClasses(el)).toEqual(['card', 'pro']);
    expect(shortName(el)).toBe('div.card.pro');
    const sel = selectorOf(el);
    expect(sel).toBe('main > div.cards > div.card.pro:nth-of-type(2)');
    expect(d.querySelector(sel)).toBe(el);
  });

  it('starts the selector at the nearest id', () => {
    const d = page('<section id="pricing"><p>x</p><p><b>y</b></p></section>');
    const el = d.querySelector('b') as Element;
    expect(selectorOf(el)).toBe('#pricing > p:nth-of-type(2) > b');
    expect(d.querySelector(selectorOf(el))).toBe(el);
  });

  it('leaves out scripts, handlers, form values and inline images, and cuts long HTML', () => {
    const d = page('<form><input type="password" value="hunter2" onclick="steal()"><script>x()</script><img src="data:image/png;base64,AAAA"></form>');
    const html = htmlOf(d.querySelector('form') as Element);
    expect(html).not.toContain('hunter2');
    expect(html).not.toContain('steal');
    expect(html).not.toContain('<script');
    expect(html).not.toContain('data:image');
    const big = page(`<div>${'<span>word</span>'.repeat(400)}</div>`);
    const long = htmlOf(big.querySelector('div') as Element);
    expect(long.length).toBe(2001);
    expect(long.endsWith('…')).toBe(true);
  });

  it('keeps its words on one line and the styles not at their initial value', () => {
    const d = page('<div>Team\n   $24 <i>per month</i></div>');
    expect(wordsOf(d.querySelector('div') as Element)).toBe('Team $24 per month');
    const style = { getPropertyValue: (k: string) => ({ padding: '20px', 'border-radius': '14px', display: 'block', margin: '0px', opacity: '1' })[k] ?? '' };
    expect(stylesOf(style)).toBe('display: block; padding: 20px; border-radius: 14px');
  });
});
