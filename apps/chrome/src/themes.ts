// The themes you can pick in wisp (Settings, Look), as wisp for Chrome wears them: copies of crates/wisp-view/src/themes.rs,
// held to it by test/look.test.ts. Light, then dark.

export const THEMES: Readonly<Record<string, readonly [light: string, dark: string]>> = {
  'github': [
    '--bg:#ffffff;--up:#f3f5f8;--hov:#eaeef2;--line:#d8dee4;--ink:#1f2328;--mut:#59636e;--ask:#8a5c00;--run:#0861c6;--fin:#187533;--bad:#cf222e;--main:#1f7f3a;--on-main:#ffffff',
    '--bg:#0d1117;--up:#161b22;--hov:#21262d;--line:#30363d;--ink:#e6edf3;--mut:#9198a1;--ask:#d29922;--run:#58a6ff;--fin:#3fb950;--bad:#ff7b72;--main:#238636;--on-main:#ffffff',
  ],
  'dracula': [
    '--bg:#fffbeb;--up:#f1edda;--hov:#e8e4d0;--line:#dedccf;--ink:#1f1f1f;--mut:#645f46;--ask:#984611;--run:#036a96;--fin:#14710a;--bad:#b63022;--main:#644ac9;--on-main:#ffffff',
    '--bg:#282a36;--up:#343746;--hov:#3a3d4f;--line:#44475a;--ink:#f8f8f2;--mut:#abb3d1;--ask:#ffb86c;--run:#8be9fd;--fin:#50fa7b;--bad:#ff8c8c;--main:#bd93f9;--on-main:#21222c',
  ],
  'tokyo-night': [
    '--bg:#e6e7ed;--up:#dadce5;--hov:#cfd2df;--line:#c8cbd9;--ink:#343b58;--mut:#4e5473;--ask:#7d4a00;--run:#2455aa;--fin:#3b5c22;--bad:#a52440;--main:#2959aa;--on-main:#ffffff',
    '--bg:#1a1b26;--up:#222433;--hov:#292e42;--line:#2f344d;--ink:#c0caf5;--mut:#98a1c9;--ask:#e0af68;--run:#7aa2f7;--fin:#9ece6a;--bad:#f7768e;--main:#7aa2f7;--on-main:#16161e',
  ],
  'catppuccin': [
    '--bg:#eff1f5;--up:#e3e6ed;--hov:#dce0e8;--line:#ccd0da;--ink:#4c4f69;--mut:#5a5d74;--ask:#964900;--run:#1957d2;--fin:#2a701c;--bad:#c20e35;--main:#8839ef;--on-main:#ffffff',
    '--bg:#1e1e2e;--up:#28283a;--hov:#313244;--line:#3a3b50;--ink:#cdd6f4;--mut:#a6adc8;--ask:#fab387;--run:#89b4fa;--fin:#a6e3a1;--bad:#f38ba8;--main:#cba6f7;--on-main:#11111b',
  ],
  'gruvbox': [
    '--bg:#fbf1c7;--up:#f0e2b6;--hov:#e9d8a9;--line:#dfcfa5;--ink:#3c3836;--mut:#5f564e;--ask:#8a4a00;--run:#076678;--fin:#5a5600;--bad:#9d0006;--main:#af3a03;--on-main:#ffffff',
    '--bg:#282828;--up:#32302f;--hov:#3c3836;--line:#45403d;--ink:#ebdbb2;--mut:#b5a68d;--ask:#fabd2f;--run:#8ec0b0;--fin:#b8bb26;--bad:#ff7a66;--main:#fe8019;--on-main:#1d2021',
  ],
  'glass': [
    '--bg:#fbfbfc;--up:#ffffff;--hov:#e4e4e8;--line:#d6d6db;--ink:#17171a;--mut:#47474d;--ask:#633a00;--run:#1c42b8;--fin:#0a5534;--bad:#94211a;--main:#17171a;--on-main:#ffffff',
    '--bg:#141416;--up:#1f1f23;--hov:#2a2a2f;--line:#34343a;--ink:#f4f4f5;--mut:#c2c2c7;--ask:#f7c675;--run:#b0c2ff;--fin:#74d9ab;--bad:#ffada5;--main:#f4f4f5;--on-main:#141416',
  ],
  'horizon': [
    '--bg:#faf6f5;--up:#ffffff;--hov:#efe6e3;--line:#e6dad6;--ink:#2a2230;--mut:#625868;--ask:#854800;--run:#2b55b8;--fin:#1d6b45;--bad:#b02f36;--main:#a8432a;--on-main:#ffffff',
    '--bg:#171624;--up:#282433;--hov:#332d3d;--line:#3b3444;--ink:#f1eaf0;--mut:#b3a8ba;--ask:#f2b870;--run:#94b0ff;--fin:#72cfa2;--bad:#ff968c;--main:#ffb08a;--on-main:#2a1510',
  ],
  'fern': [
    '--bg:#f8faf6;--up:#ebf0e7;--hov:#e2e9dd;--line:#d4ddcf;--ink:#1c261f;--mut:#56635a;--ask:#7a4b00;--run:#1f5cb8;--fin:#2d6a1f;--bad:#b0322a;--main:#2f6b3c;--on-main:#ffffff',
    '--bg:#0f1512;--up:#18201b;--hov:#1f2923;--line:#29342d;--ink:#e3ebe4;--mut:#9aaba0;--ask:#e8b765;--run:#86b6f0;--fin:#8fd46a;--bad:#f48f82;--main:#a9d18e;--on-main:#0f1a10',
  ],
};
