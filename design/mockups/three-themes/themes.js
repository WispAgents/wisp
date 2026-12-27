// The five there are (crates/wisp-view/src/themes.rs) and the three proposed. Order: bg side up hov line ink mut ask run fin bad main on
import { THEMES as OLD } from '../look-tab/themes.js'
const K = ['bg', 'side', 'up', 'hov', 'line', 'ink', 'mut', 'ask', 'run', 'fin', 'bad', 'main', 'on']
const T = (s, more) => ({ ...Object.fromEntries(s.split(' ').map((c, i) => [K[i], '#' + c])), ...more })
const { one, ...five } = OLD
export const THEMES = {
  ...five,
  // `glass`: how much of bg and side covers what is behind the window. Phones, the browser and the terminal get the solid colours.
  glass: {
    name: 'Glass',
    light: T('fbfbfc f1f1f3 ffffff e4e4e8 d6d6db 17171a 47474d 633a00 1c42b8 0a5534 94211a 17171a ffffff', { glass: { bg: 0.9, side: 0.8 } }),
    dark: T('141416 0e0e10 1f1f23 2a2a2f 34343a f4f4f5 c2c2c7 f7c675 b0c2ff 74d9ab ffada5 f4f4f5 141416', { glass: { bg: 0.9, side: 0.8 } }),
  },
  // `sky`: the colours one gradient passes across the whole window; `veil` is what the sidebar adds to it.
  horizon: {
    name: 'Horizon',
    light: T('faf6f5 f3eff0 ffffff efe6e3 e6dad6 2a2230 625868 854800 2b55b8 1d6b45 b02f36 a8432a ffffff', { sky: ['f3f6fd', 'faf5f6', 'fdeade'], veil: '#5a3c500a' }),
    dark: T('171624 12111c 282433 332d3d 3b3444 f1eaf0 b3a8ba f2b870 94b0ff 72cfa2 ff968c ffb08a 2a1510', { sky: ['0f1524', '1b182a', '33202a'], veil: '#00000033' }),
  },
  fern: {
    name: 'Fern',
    light: T('f8faf6 eff3eb ebf0e7 e2e9dd d4ddcf 1c261f 56635a 7a4b00 1f5cb8 2d6a1f b0322a 2f6b3c ffffff'),
    dark: T('0f1512 0b100d 18201b 1f2923 29342d e3ebe4 9aaba0 e8b765 86b6f0 8fd46a f48f82 a9d18e 0f1a10'),
  },
}
