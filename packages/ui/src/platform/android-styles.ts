// The Android app's stylesheet, loaded by importing this module (CSS imports stay inside the kit); `sheets` brings its
// landscape and tablet sheets after it (phone-sheets.ts).
import '../css/platform/android.css';
import { sheetsFor } from './phone-sheets.ts';

export const sheets = (matches: (q: string) => boolean): Promise<unknown> => sheetsFor('android', matches);
