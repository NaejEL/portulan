/*
 * Six palettes, each with a light and a dark variant, chosen by the user (ADR 0020).
 * Nord is the default on first launch. Light or dark follows the operating system until the user chooses.
 *
 * Seven tokens per variant carry the interface (bg, panel, fg, fgStrong, muted, accent, line).
 * - Industrial: the values of the industrial palette of the maintainer's UI reference.
 * - The five named palettes: the values of that reference's table, used as given.
 * The frame (top bar and sidebar), the hover surface and the status colours are this product's own,
 * checked for a contrast of at least 4.5:1 on every surface in every variant (AC20).
 */
export type Mode = 'light' | 'dark';
export interface Tokens {
  bg: string; panel: string; fg: string; fgStrong: string; muted: string; accent: string; line: string;
  frame?: string;
  alert?: string; warn?: string; ok?: string; info?: string;
}
export interface Palette { id: string; name: string; light: Tokens; dark: Tokens }

export const PALETTES: Palette[] = [
  { id: 'industrial', name: 'Industrial',
    light: { bg: '#f8f9fa', panel: '#ffffff', fg: '#212529', fgStrong: '#000000', muted: '#495057', accent: '#2c5f8d', line: '#ced4da', frame: '#e9ecef' },
    dark: { bg: '#1c1c1e', panel: '#2c2c2e', fg: '#f5f5f7', fgStrong: '#ffffff', muted: '#aeaeb2', accent: '#7eb8db', line: '#48484a', frame: '#232325' } },
  { id: 'tokyo-night', name: 'Tokyo Night',
    light: { bg: '#e1e2e7', panel: '#d8d9df', fg: '#343b58', fgStrong: '#1c2033', muted: '#565a6e', accent: '#2a54c0', line: '#bcbec9' },
    dark: { bg: '#16161e', panel: '#1a1b26', fg: '#c0caf5', fgStrong: '#e6ebff', muted: '#8b93ba', accent: '#7aa2f7', line: '#2a2e42' } },
  { id: 'dracula', name: 'Dracula',
    light: { bg: '#fffbeb', panel: '#f6f0d8', fg: '#2a2823', fgStrong: '#1f1f1f', muted: '#5f5940', accent: '#5a3fc0', line: '#ddd6bd' },
    dark: { bg: '#21222c', panel: '#282a36', fg: '#f8f8f2', fgStrong: '#ffffff', muted: '#a9aed0', accent: '#bd93f9', line: '#3b3d4d' } },
  { id: 'nord', name: 'Nord',
    light: { bg: '#eceff4', panel: '#e5e9f0', fg: '#3b4252', fgStrong: '#2e3440', muted: '#4c566a', accent: '#2f5f88', line: '#d0d6e0' },
    dark: { bg: '#2e3440', panel: '#3b4252', fg: '#d8dee9', fgStrong: '#eceff4', muted: '#a9b4c6', accent: '#88c0d0', line: '#4c566a', alert: '#ffa59a' } },
  { id: 'rose-pine', name: 'Rosé Pine',
    light: { bg: '#faf4ed', panel: '#f2e9e1', fg: '#575279', fgStrong: '#3d3a55', muted: '#68647a', accent: '#7a4d94', line: '#dfd6cd' },
    dark: { bg: '#191724', panel: '#1f1d2e', fg: '#e0def4', fgStrong: '#f2f0ff', muted: '#a9a4c9', accent: '#c4a7e7', line: '#302c48' } },
  { id: 'catppuccin', name: 'Catppuccin',
    light: { bg: '#eff1f5', panel: '#e6e9ef', fg: '#4c4f69', fgStrong: '#3a3c52', muted: '#5c5f77', accent: '#7c2fd4', line: '#ccd0da' },
    dark: { bg: '#181825', panel: '#1e1e2e', fg: '#cdd6f4', fgStrong: '#eff1f5', muted: '#a6adc8', accent: '#cba6f7', line: '#313244' } },
];

/** Status colours: one hue per meaning, always paired with an icon and a word. */
const STATUS: Record<Mode, { alert: string; warn: string; ok: string; info: string }> = {
  dark: { alert: '#ff8b7d', warn: '#f5b83d', ok: '#3ddc97', info: '#7eb0ff' },
  light: { alert: '#b42318', warn: '#8a4b00', ok: '#0b6b4f', info: '#1f4fa8' },
};

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
function lum(hex: string) {
  const c = rgb(hex).map((x) => x / 255).map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}
/** WCAG 2.x contrast ratio. */
export function contrast(a: string, b: string) {
  const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}
/** The same result as CSS `color-mix(in srgb, a p%, b)`. */
export function mixHex(a: string, b: string, p: number): string {
  const x = rgb(a), y = rgb(b);
  return '#' + x.map((v, i) => Math.round(v * p + y[i] * (1 - p)).toString(16).padStart(2, '0')).join('');
}

export interface Surfaces { page: string; card: string; hover: string; frame: string }
export function surfaces(t: Tokens): Surfaces {
  // hover / inset surface: halfway between page and card when they differ, else a hint of the text colour
  const hover = contrast(t.bg, t.panel) > 1.08 ? mixHex(t.panel, t.bg, 0.5) : mixHex(t.panel, t.fg, 0.96);
  return { page: t.bg, card: t.panel, hover, frame: t.frame ?? t.bg };
}
/** The text tokens of a variant: body, strong, muted, accent and the four status colours. */
export function textTokens(t: Tokens, mode: Mode): Record<string, string> {
  const s = { ...STATUS[mode], ...Object.fromEntries(Object.entries(t).filter(([k]) => k in STATUS[mode])) } as Record<string, string>;
  return { body: t.fg, strong: t.fgStrong, muted: t.muted, accent: t.accent, alert: s.alert, warn: s.warn, ok: s.ok, info: s.info };
}

function vars(t: Tokens, mode: Mode): string {
  const s = textTokens(t, mode);
  const sf = surfaces(t);
  const onAccent = contrast('#ffffff', t.accent) >= contrast('#000000', t.accent) ? '#ffffff' : '#0b0b0f';
  return [
    `--bg:${t.bg}`, `--panel:${t.panel}`, `--fg:${t.fg}`, `--fg-strong:${t.fgStrong}`, `--muted:${t.muted}`,
    `--accent:${t.accent}`, `--line:${t.line}`, `--frame:${sf.frame}`, `--on-accent:${onAccent}`,
    `--alert:${s.alert}`, `--warn:${s.warn}`, `--ok:${s.ok}`, `--info:${s.info}`,
    `--raised:${sf.hover}`,
    `--line-strong:color-mix(in srgb, var(--line) 60%, var(--muted))`,
    `--accent-soft:color-mix(in srgb, var(--accent) ${mode === 'dark' ? 18 : 12}%, transparent)`,
    `--shadow:${mode === 'dark' ? '0 1px 0 rgba(0,0,0,.35), 0 8px 24px rgba(0,0,0,.35)' : '0 1px 0 rgba(0,0,0,.04), 0 6px 20px rgba(20,24,28,.08)'}`,
  ].join(';');
}

/** One style sheet for the 12 combinations, keyed on the html attributes. */
export function paletteCss(): string {
  return PALETTES.map((p) => (['light', 'dark'] as Mode[]).map((m) =>
    `html[data-palette="${p.id}"][data-mantine-color-scheme="${m}"]{${vars(p[m], m)}}`).join('\n')).join('\n');
}

export const PALETTE_KEY = 'portulan-palette';
/** Default on first launch (ADR 0020). Light or dark still follows the system until the user chooses. */
export const DEFAULT_PALETTE = 'nord';
export function storedPalette(): string {
  try { const v = localStorage.getItem(PALETTE_KEY); if (v && PALETTES.some((p) => p.id === v)) return v; } catch { /* ignore */ }
  return DEFAULT_PALETTE;
}
