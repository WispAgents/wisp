// A 5-field cron in words ("Weekdays at 9:00"), and the helpers the schedule parser (schedule.ts) shares. Its own
// module so a screen that only reads a schedule out (the phone's crew stories, on its first screen) doesn't load
// the parser's tables.

export const DAY_NAMES = ['sunday', 'monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday'] as const;

export const ordinal = (n: number): string => n + (n % 100 >= 11 && n % 100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th'));

export type Time = readonly [number, number];

export function clock(h: string | number, mm: string | undefined, ap: string | undefined): Time | null {
  let hh = Number(h);
  const min = Number(mm || 0);
  if (ap) {
    if (hh < 1 || hh > 12) return null;
    hh = (hh % 12) + (ap.startsWith('p') ? 12 : 0);
  }
  return hh > 23 || min > 59 ? null : [hh, min];
}

const pad = (n: number): string => String(n).padStart(2, '0');
export type ClockFormat = (h: number, m: number) => string;
/** 24-hour clock, the tests' and the fallback format. */
export const clock24: ClockFormat = (h, m) => `${h}:${pad(m)}`;

function nums(field: string, lo: number, hi: number): number[] | null {
  const out: number[] = [];
  for (const piece of field.split(',')) {
    const r = /^(\d+)(?:-(\d+))?$/.exec(piece);
    if (!r) return null;
    const a = Number(r[1]);
    const b = r[2] ? Number(r[2]) : a;
    if (a < lo || b > hi || a > b) return null;
    for (let v = a; v <= b; v++) out.push(v);
  }
  return out;
}

/** "Weekdays" → "weekdays" inside a sentence; day names keep their capital. */
export const midSentence = (s: string): string => (s && !DAY_NAMES.some((d) => s.toLowerCase().startsWith(d)) ? (s[0] ?? '').toLowerCase() + s.slice(1) : s);
const joinAnd = (xs: readonly string[]): string => (xs.length > 1 ? `${xs.slice(0, -1).join(', ')} and ${xs.at(-1)}` : (xs[0] ?? ''));
const dayName = (d: number): string => {
  const n = DAY_NAMES[d] ?? '';
  return (n[0] ?? '').toUpperCase() + n.slice(1);
};

function daysWords(dow: string): string | null {
  if (dow === '*') return '';
  const ds = nums(dow.replace(/\b7\b/g, '0'), 0, 6);
  if (!ds) return null;
  const set = [...new Set(ds)].sort((a, b) => a - b);
  const key = set.join();
  if (key === '1,2,3,4,5') return 'Weekdays';
  if (key === '0,6') return 'Weekends';
  if (set.length === 7) return '';
  if (/^\d-\d$/.test(dow) && set.length > 2) return `${dayName(set[0] ?? 0)} to ${dayName(set.at(-1) ?? 0)}`;
  return joinAnd(set.map((d) => `${dayName(d)}s`));
}

const ALIAS: Readonly<Record<string, string>> = { '@hourly': '0 * * * *', '@daily': '0 0 * * *', '@weekly': '0 0 * * 0', '@monthly': '0 0 1 * *', '@weekdays': '0 9 * * 1-5' };

function hourly(mi: number, hr: string, fmt: ClockFormat, tail: string): string | null {
  const hstep = /^(?:\*|(\d+)-(\d+))(?:\/(\d+))?$/.exec(hr);
  if (!hstep) return null;
  const n = Number(hstep[3] || 1);
  const every = n === 1 ? (mi ? `Every hour at :${pad(mi)}` : 'Hourly') : `Every ${n} hours${mi ? ` at :${pad(mi)}` : ''}`;
  const span = hstep[1] ? `${fmt(Number(hstep[1]), 0)} to ${fmt((Number(hstep[2]) + 1) % 24, 0)}` : '';
  return [every, span, midSentence(tail)].filter(Boolean).join(', ');
}

/**
 * A cron in words ("Weekdays at 8:00", "Every 15 min, 9:00 to 18:00"), or null when it's more than
 * words can say simply (callers then show the cron itself).
 */
export function cronWords(cron: unknown, fmt: ClockFormat = clock24): string | null {
  const raw = String(cron ?? '').trim();
  const f = (ALIAS[raw] ?? raw).split(/\s+/);
  if (f.length !== 5 || f[3] !== '*') return null;
  const [mi = '', hr = '', dom = '', , dow = ''] = f;
  const days = daysWords(dow);
  if (days === null) return null;
  let monthly = '';
  if (dom !== '*') {
    const d = nums(dom, 1, 31);
    if (!d || d.length !== 1 || dow !== '*') return null;
    monthly = `On the ${ordinal(d[0] ?? 1)} of each month`;
  }
  const tail = monthly || days;
  const step = /^\*(?:\/(\d+))?$/.exec(mi);
  if (step) {
    const n = Number(step[1] || 1);
    const every = n === 1 ? 'Every minute' : `Every ${n} min`;
    if (hr === '*') return [every, midSentence(tail)].filter(Boolean).join(', ');
    const span = /^(\d+)-(\d+)$/.exec(hr);
    if (!span) return null;
    return [every, `${fmt(Number(span[1]), 0)} to ${fmt((Number(span[2]) + 1) % 24, 0)}`, midSentence(tail)].filter(Boolean).join(', ');
  }
  const minute = nums(mi, 0, 59);
  if (!minute || minute.length !== 1) return null;
  const m0 = minute[0] ?? 0;
  if (/^(?:\*|\d+-\d+)(?:\/\d+)?$/.test(hr)) return hourly(m0, hr, fmt, tail);
  const hs = nums(hr, 0, 23);
  if (!hs || hs.length > 4) return null;
  const at = `at ${joinAnd(hs.map((h) => fmt(h, m0)))}`;
  return tail ? `${tail} ${at}` : `Every day ${at}`;
}
