import { expect, test } from 'vitest';
import { loopbackPort, onPort } from '../src/page.ts';

test('a_loopback_page_s_port_is_what_gets_forwarded', () => {
  expect(loopbackPort('http://localhost:5173/a?b#c')).toBe(5173);
  expect(loopbackPort('http://127.0.0.1:3000/')).toBe(3000);
  expect(loopbackPort('http://[::1]:8000/x')).toBe(8000);
  expect(loopbackPort('http://0.0.0.0:4321/')).toBe(4321);
  expect(loopbackPort('http://localhost/')).toBe(80);
  expect(loopbackPort('https://example.com:5173/')).toBeUndefined();
  expect(loopbackPort('file:///etc/passwd')).toBeUndefined();
  expect(loopbackPort('not a url')).toBeUndefined();
});

test('the_forwarded_address_keeps_path_query_and_hash', () => {
  expect(onPort('http://127.0.0.1:5173/a/b?q=1#top', 61234)).toBe('http://localhost:61234/a/b?q=1#top');
});
