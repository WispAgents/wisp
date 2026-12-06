// The phone apps from inside wisp (ADR-0169): what Home's card, Settings → General's row and the dialog read of
// where this wisp's person stands (Settings → Cloud's row carries it), and the address rule the grid applies. DOM-free.

/** grid-client's PhoneApp (plugins/grid-client/api/bindings/grid-client/PhoneApp.ts), as the row carries it. */
export interface PhoneApp {
  readonly email: string;
  readonly ios: boolean;
  /** '' not asked · added (the TestFlight link works now) · requested (on the list, emailed once there's a link) */
  readonly iosAccess: string;
  readonly iosLink: string;
  readonly iosQr: readonly string[];
  /** '' not asked · added (the link works now) · requested (added later, then emailed) */
  readonly android: string;
  readonly link: string;
  readonly qr: readonly string[];
  readonly suggested: string;
}

export type Platform = 'ios' | 'android';

export const NO_PHONE: PhoneApp = { email: '', ios: false, iosAccess: '', iosLink: '', iosQr: [], android: '', link: '', qr: [], suggested: '' };

/** The switch for Home's card (declared by wisp.grid-client, off until the owner turns it on: D-0023). */
export const PHONE_ON_HOME = 'grid-client.phoneApp';

/** The dialog's view. */
export const VIEW_PHONE = 'grid-client.phone-app';

export const phoneOf = (row: { readonly phone?: PhoneApp | null } | undefined): PhoneApp => ({ ...NO_PHONE, ...(row?.phone ?? {}) });

/** Where the iPhone's early access stands: a wisp that joined the old waitlist (asked, no access yet) is requested. */
export const iosState = (p: PhoneApp): string => p.iosAccess || (p.ios ? 'requested' : '');

/** Asked for either: Home's card has done its job. */
export const asked = (p: PhoneApp): boolean => p.ios || p.android !== '';

/** The grid's rule (apps/grid/src/waitlist.rs `is_email`), so a typo is caught in the field. */
export function isEmail(s: string): boolean {
  const v = s.trim();
  const bad = /[@\s<>"']/;
  const at = v.indexOf('@');
  if (at < 1 || v.length > 254 || at !== v.lastIndexOf('@')) return false;
  const local = v.slice(0, at);
  const domain = v.slice(at + 1);
  const dot = domain.lastIndexOf('.');
  if (local.length > 64 || dot < 1) return false;
  const name = domain.slice(0, dot);
  const tld = domain.slice(dot + 1);
  return !bad.test(local) && !bad.test(name) && tld.length >= 2 && !bad.test(tld);
}

/** The address the dialog starts with: the one last used, else the signed-in account's, else none (a field). */
export const startEmail = (p: PhoneApp): string => p.email || p.suggested;

/** Which phone this browser is on, so its row is first: iPhone, Android, or neither (a computer: iPhone first). */
export function onPhone(userAgent: string): Platform | undefined {
  if (/iPhone|iPad|iPod/.test(userAgent)) return 'ios';
  if (/Android/.test(userAgent)) return 'android';
  return undefined;
}

export const order = (first: Platform | undefined): readonly Platform[] => (first === 'android' ? ['android', 'ios'] : ['ios', 'android']);
