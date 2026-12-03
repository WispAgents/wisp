// QrCode (ADR-0161): the host's module rows become one path inside the 4-module quiet zone, a rectangle per dark run.
import { expect, test } from 'vitest';
import { QrCode, qrPath } from '../src/content/QrCode.tsx';
import { mount } from './helpers.tsx';

test('a run of dark modules is one rectangle, offset by the quiet zone', () => {
  expect(qrPath(['110', '001'])).toBe('M4 4h2v1h-2zM6 5h1v1h-1z');
  expect(qrPath(['000'])).toBe('');
});

test('the svg is square with the quiet zone, named for a screen reader', () => {
  const container = mount(() => <QrCode rows={['101', '010', '101']} label="QR code to add mo@studio" />);
  const svg = container.querySelector('[data-kit="qr"]');
  expect(svg?.getAttribute('viewBox')).toBe('0 0 11 11');
  expect(svg?.getAttribute('role')).toBe('img');
  expect(svg?.getAttribute('aria-label')).toBe('QR code to add mo@studio');
  expect(svg?.getAttribute('data-part')).toBe('ui.qr');
});
