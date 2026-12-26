// Order: bg side up hov line ink mut ask run fin bad main on_main, the fields of apps/native/src/theme.rs
const K = ['bg','side','up','hov','line','ink','mut','ask','run','fin','bad','main','on']
const T = (s) => Object.fromEntries(s.split(' ').map((c, i) => [K[i], '#' + c]))
export const THEMES = {
  wisp: { name: 'wisp', light: T('ffffff f7f7f6 f3f3f2 ececea e6e6e4 1b1b1b 666666 8f5400 2f5bea 147a4e bd3a2c 1b1b1b ffffff'), dark: T('111111 0c0c0c 1b1b1b 1e1e1e 262626 ededed a0a0a0 f0b35a 7d9bff 5fc99a f08a80 ededed 111111') },
  github: { name: 'GitHub', light: T('ffffff f6f8fa f3f5f8 eaeef2 d8dee4 1f2328 59636e 8a5c00 0861c6 187533 cf222e 1f7f3a ffffff'), dark: T('0d1117 010409 161b22 21262d 30363d e6edf3 9198a1 d29922 58a6ff 3fb950 ff7b72 238636 ffffff') },
  one: { name: 'One', light: T('fafafa f0f0f1 eeeeef e5e5e6 dbdbdc 383a42 62656f 8a5a00 2a5acb 33702f b52e23 3a66db ffffff'), dark: T('282c34 21252b 2f343d 363b46 3e4451 d7dae0 a5adba e5c07b 61afef 98c379 f28e96 61afef 1b1f25') },
  dracula: { name: 'Dracula', light: T('fffbeb f5f1df f1edda e8e4d0 dedccf 1f1f1f 645f46 984611 036a96 14710a b63022 644ac9 ffffff'), dark: T('282a36 21222c 343746 3a3d4f 44475a f8f8f2 abb3d1 ffb86c 8be9fd 50fa7b ff8c8c bd93f9 21222c') },
  tokyo: { name: 'Tokyo Night', light: T('e6e7ed dcdee6 dadce5 cfd2df c8cbd9 343b58 4e5473 7d4a00 2455aa 3b5c22 a52440 2959aa ffffff'), dark: T('1a1b26 16161e 222433 292e42 2f344d c0caf5 98a1c9 e0af68 7aa2f7 9ece6a f7768e 7aa2f7 16161e') },
  catppuccin: { name: 'Catppuccin', light: T('eff1f5 e6e9ef e3e6ed dce0e8 ccd0da 4c4f69 5a5d74 964900 1957d2 2a701c c20e35 8839ef ffffff'), dark: T('1e1e2e 181825 28283a 313244 3a3b50 cdd6f4 a6adc8 fab387 89b4fa a6e3a1 f38ba8 cba6f7 11111b') },
  gruvbox: { name: 'Gruvbox', light: T('fbf1c7 f2e5bc f0e2b6 e9d8a9 dfcfa5 3c3836 5f564e 8a4a00 076678 5a5600 9d0006 af3a03 ffffff'), dark: T('282828 1d2021 32302f 3c3836 45403d ebdbb2 b5a68d fabd2f 8ec0b0 b8bb26 ff7a66 fe8019 1d2021') },
}
