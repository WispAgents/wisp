import { describe, expect, it } from 'vitest';
import { asked, iosState, isEmail, NO_PHONE, onPhone, order, phoneOf, startEmail } from '../src/phone.ts';

describe('the phone apps', () => {
  it('reads an older server’s row (no phone) as nothing asked', () => {
    expect(phoneOf(undefined)).toEqual(NO_PHONE);
    expect(phoneOf({ phone: null })).toEqual(NO_PHONE);
    expect(asked(phoneOf({}))).toBe(false);
  });

  it('counts either list as asked, so Home’s card goes', () => {
    expect(asked({ ...NO_PHONE, ios: true })).toBe(true);
    expect(asked({ ...NO_PHONE, android: 'requested' })).toBe(true);
  });

  it('reads the iPhone’s early access, and the old waitlist as requested', () => {
    expect(iosState(NO_PHONE)).toBe('');
    expect(iosState({ ...NO_PHONE, ios: true })).toBe('requested');
    expect(iosState({ ...NO_PHONE, ios: true, iosAccess: 'added', iosLink: 'https://testflight.apple.com/join/AbC1' })).toBe('added');
  });

  it('checks an address as the grid does', () => {
    for (const ok of ['ada@x.dev', ' a.b+c@mail.example.co ']) expect(isEmail(ok)).toBe(true);
    for (const bad of ['', 'ada', 'ada@x', 'ada@x.d', 'a b@x.dev', 'ada@@x.dev', '<ada>@x.dev']) expect(isEmail(bad)).toBe(false);
  });

  it('starts with the address last used, else the account’s', () => {
    expect(startEmail({ ...NO_PHONE, suggested: 'ada@x.dev' })).toBe('ada@x.dev');
    expect(startEmail({ ...NO_PHONE, email: 'bob@x.dev', suggested: 'ada@x.dev' })).toBe('bob@x.dev');
  });

  it('puts the phone this browser is on first', () => {
    expect(onPhone('Mozilla/5.0 (Linux; Android 14; Pixel 8)')).toBe('android');
    expect(onPhone('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)')).toBe('ios');
    expect(onPhone('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)')).toBeUndefined();
    expect(order('android')).toEqual(['android', 'ios']);
    expect(order(undefined)).toEqual(['ios', 'android']);
  });
});
