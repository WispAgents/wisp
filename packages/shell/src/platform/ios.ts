// The Capacitor iPhone app (mobile/ios, ADR-0065 build step 10, ADR-0173). Its Swift side is the app's WispSsh plugin
// (mobile/ios/App/App/WispSshPlugin.swift); everything else here is a stock Capacitor plugin or the WKWebView's own
// browser API.

import { browserPlatform } from './browser.ts';
import { capacitorPlatform, pluginFn } from './capacitor.ts';
import type { Platform, PlatformWindow } from './types.ts';

export function iosPlatform(w: PlatformWindow): Platform {
  const base = browserPlatform(w);
  // Safari through the app's plugin: a WKWebView's window.open from a promise (the sign-in's, after the device code
  // arrives) is no click, and may be held as an unasked popup. An app without it still opens the tab.
  const open = pluginFn(w.Capacitor, 'WispSsh', 'openExternal');
  const openExternal = (url: string): void => {
    if (open) void open({ url }).catch(() => base.openExternal(url));
    else base.openExternal(url);
  };
  // a sign-in page over the app: Safari's view controller (WispSshPlugin.openInApp), closed by the page once allowed
  // (IOS-07: it was the Safari app, and the person came back by hand); an app without it opens Safari
  const inApp = pluginFn(w.Capacitor, 'WispSsh', 'openInApp');
  const cap = capacitorPlatform(w, 'ios', openExternal);
  return { ...cap, openInApp: (url) => (inApp ? void inApp({ url }).catch(() => cap.openInApp(url)) : cap.openInApp(url)), apple: true, notifyOnlyOpen: true };
}
