// The app's own line icons (24 units, a 1.7 stroke), path for path as apps/native/src/icons.rs has them; test/look.test.ts
// holds the two together.

export const ICONS = {
  answer: 'M4 5h16v11h-8l-4.500 3.500V16H4zM8 9h8M8 12.300h5',
  app: 'M4 5h16v14H4zM4 9h16M7 7h.01M9.500 7h.01',
  shield: 'M12 3.500l7 2.500v6c0 4-3 7-7 8.500-4-1.500-7-4.500-7-8.500V6z',
  folder: 'M4 6h6l2 2h8v10H4z',
  pc: 'M5 5h14v10H5zM2.500 19h19',
  cloud: 'M7 18a4 4 0 0 1-.500-8 6 6 0 0 1 11.500 1.500A3.300 3.300 0 0 1 17.500 18z',
  search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4.5 4.5',
  x: 'M6 6l12 12M18 6L6 18',
  up: 'M12 19V5M6 11l6-6 6 6',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  chev: 'M9 6l6 6-6 6',
  gear: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4',
  ring: 'M12 2.5a9.5 9.5 0 1 1-9.5 9.5',
  pointer: 'M5 4l14.500 6-6.300 2.300L10.700 19z',
  area: 'M4 8V4h4M12 4h.01M16 4h4v4M20 12v.01M20 16v4h-4M12 20h.01M8 20H4v-4M4 12v.01',
  open: 'M13 5h6v6M19 5l-9 9M11 5H5v14h14v-6',
  crew: 'M9 5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM2.5 20c.4-3.6 3-5.5 6.500-5.500s6.100 1.900 6.500 5.500M15.500 5.300a3.300 3.300 0 0 1 0 6.400M18 14.900c2 .7 3.200 2.500 3.500 5.100',
} as const;

export type IconName = keyof typeof ICONS;

/** An icon as an element: the page's own HTML parser (and its Trusted Types) is never asked. */
export function icon(name: IconName): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', ICONS[name]);
  svg.append(path);
  return svg;
}
