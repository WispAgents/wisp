// QrCode: a QR code another device's camera reads (Machines → Add to your phone, ADR-0161). The modules come encoded
// (the host encodes them, one string per row, `1` dark); this draws them as one SVG path inside the 4-module quiet
// zone scanners need, dark on white in both themes (a light-on-dark QR is refused by many scanners).
import { createMemo, type JSX } from 'solid-js';
import type { KitProps } from '../core/props.ts';
import '../css/qr.css';

export interface QrCodeProps extends KitProps {
  /** The modules, a row per string, `1` dark; no quiet zone. */
  readonly rows: readonly string[];
  /** What it holds, said to a screen reader. */
  readonly label: string;
}

const QUIET = 4;

/** One `M…h…v1h…z` rectangle per run of dark modules in a row. */
export function qrPath(rows: readonly string[]): string {
  let d = '';
  rows.forEach((row, y) => {
    let x = 0;
    while (x < row.length) {
      if (row[x] !== '1') {
        x += 1;
        continue;
      }
      const from = x;
      while (row[x] === '1') x += 1;
      d += `M${from + QUIET} ${y + QUIET}h${x - from}v1h-${x - from}z`;
    }
  });
  return d;
}

export function QrCode(props: QrCodeProps): JSX.Element {
  const size = (): number => props.rows.length + QUIET * 2;
  const d = createMemo(() => qrPath(props.rows));
  return (
    <svg id={props.id} data-kit="qr" data-part={props.part ?? 'ui.qr'} viewBox={`0 0 ${size()} ${size()}`} role="img" aria-label={props.label} shape-rendering="crispEdges">
      <rect width={size()} height={size()} data-kit="qr-paper" />
      <path d={d()} data-kit="qr-ink" />
    </svg>
  );
}
