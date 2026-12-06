// R2-11: the iOS Add computer sheet didn't fit an iPhone SE (Add below the fold) and its fields were filled inputs in a
// grey cell, labels above. In a sheet a form section is iOS form rows: label leading, the field filling the row with no
// fill of its own, inset separators, the hint or error under its row. (Seen at 375×667 and 390×844 in WebKit.)
/// <reference types="vite/client" />
import CSS from '../src/css/platform/ios.css?raw';
import { expect, test } from 'vitest';

const FORM = ":root[data-platform='ios'] [data-kit='sheet'] [data-kit='section'][data-action]";
const rule = (sel: string): string => {
  const i = CSS.lastIndexOf(`${sel} {`); // the last word on it
  return i < 0 ? '' : CSS.slice(i, CSS.indexOf('}', i));
};

test('a_form_in_an_ios_sheet_is_form_rows_label_and_field_in_one_row', () => {
  const field = rule(`${FORM} [data-kit='field']`);
  expect(field).toContain('display: grid');
  expect(field).toContain('grid-template-columns: auto minmax(0, 1fr)');
  const input = rule(`${FORM} [data-kit='field'] > [data-kit='input']`);
  expect(input).toContain('height: var(--row-h-1)');
  expect(input).toContain('background: transparent');
  expect(rule(`${FORM} [data-kit='field'] + [data-kit='field']`)).toContain('var(--hairline)');
  expect(rule(`${FORM} > [data-kit='section-body']`)).toContain('padding: var(--space-0)');
  expect(rule(`${FORM} [data-kit='field-error']`)).toContain('grid-column: 1 / -1');
});
