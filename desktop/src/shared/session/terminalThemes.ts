// GPUI reads the palette calls below in source order (crates/cala-desktop/src/terminal.rs).
// ANSI indices 0–7 and 8–15, in terminal order.
type Row=[string,string,string,string,string,string,string,string];
function palette(background:string,foreground:string,cursor:string,selectionBackground:string,
  [black,red,green,yellow,blue,magenta,cyan,white]:Row,
  [brightBlack,brightRed,brightGreen,brightYellow,brightBlue,brightMagenta,brightCyan,brightWhite]:Row){
  return {background,foreground,cursor,cursorAccent:background,selectionBackground,
    black,red,green,yellow,blue,magenta,cyan,white,
    brightBlack,brightRed,brightGreen,brightYellow,brightBlue,brightMagenta,brightCyan,brightWhite};
}

const dark=palette('#191d25','#e6ebf2','#9edcd5','#39526b',
  ['#10141b','#ff928d','#77d9b7','#f5c881','#91b9ff','#cea4ef','#74d8dd','#dce4ef'],
  ['#8190a4','#ffaaa4','#94edcb','#ffdc9f','#abcaff','#dfbaff','#95f0ef','#ffffff']);
const light=palette('#fcfdfe','#1e3041','#146b70','#cbe3ef',
  ['#1e3041','#b13636','#127356','#96610b','#265cad','#87479d','#0b737e','#d1dbe4'],
  ['#637585','#cc3434','#008662','#aa6904','#1969cf','#9e48ac','#00848c','#ffffff']);

export const presets={
  // github.com/folke/tokyonight.nvim/tree/main/extras/alacritty
  'Tokyo Night':palette('#1a1b26','#c0caf5','#c0caf5','#283457',
    ['#15161e','#f7768e','#9ece6a','#e0af68','#7aa2f7','#bb9af7','#7dcfff','#a9b1d6'],
    ['#414868','#ff899d','#9fe044','#faba4a','#8db0ff','#c7a9ff','#a4daff','#c0caf5']),
  // github.com/alacritty/alacritty-theme/tree/master/themes
  'One Dark':palette('#282c34','#abb2bf','#528bff','#3e4451',
    ['#1e2127','#e06c75','#98c379','#d19a66','#61afef','#c678dd','#56b6c2','#abb2bf'],
    ['#5c6370','#e06c75','#98c379','#d19a66','#61afef','#c678dd','#56b6c2','#ffffff']),
  'Solarized Light':palette('#fdf6e3','#586e75','#586e75','#e4dfcd',
    ['#073642','#dc322f','#859900','#b58900','#268bd2','#d33682','#2aa198','#eee8d5'],
    ['#002b36','#cb4b16','#586e75','#657b83','#839496','#6c71c4','#93a1a1','#fdf6e3']),
  // github.com/catppuccin/alacritty
  'Catppuccin Mocha':palette('#1e1e2e','#cdd6f4','#f5e0dc','#45475a',
    ['#45475a','#f38ba8','#a6e3a1','#f9e2af','#89b4fa','#f5c2e7','#94e2d5','#a6adc8'],
    ['#585b70','#f37799','#89d88b','#ebd391','#74a8fc','#f2aede','#6bd7ca','#bac2de']),
  'Catppuccin Latte':palette('#eff1f5','#4c4f69','#dc8a78','#ccd0da',
    ['#5c5f77','#d20f39','#40a02b','#df8e1d','#1e66f5','#ea76cb','#179299','#acb0be'],
    ['#6c6f85','#de293e','#49af3d','#eea02d','#456eff','#fe85d8','#2d9fa8','#bcc0cc']),
};
export type TerminalTheme='auto'|keyof typeof presets;
export function terminalColors(name:TerminalTheme,darkMode:boolean){
  return name==='auto'?(darkMode?dark:light):presets[name];
}
