// The strings only the phone apps' bars use (PhoneHead.tsx, en.phone.json), ADR-0011: they load with that chunk, the
// phone's first screen, not in the desktop's first page. A module that uses one imports this file for its effect (the
// build keeps it: vite.config.ts moduleSideEffects), as ./home.ts does for en.home.json.
import { SHELL_STRINGS } from './en.ts';
import phone from './en.phone.json' with { type: 'json' };

Object.assign(SHELL_STRINGS as Record<string, string>, phone);
