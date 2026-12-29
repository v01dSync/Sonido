export interface M3ToneSet {
  bg: string;
  bgRgb: string;
  elevated: string;
  panel: string;
  surface: string;
  surfaceHi: string;
  ink: string;
  muted: string;
  accent: string;
  accentInk: string;
  accentBorder: string;
  track: string;
  tint1: string;
  tint2: string;
}

export interface M3SongPalette {
  dark: M3ToneSet;
  light: M3ToneSet;
}

function clamp(v: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, v));
}

function parseHex(raw?: string): [number, number, number] | null {
  if (!raw) return null;
  const clean = raw.trim().replace(/^#/, "");
  const hex =
    clean.length === 3
      ? `${clean[0]}${clean[0]}${clean[1]}${clean[1]}${clean[2]}${clean[2]}`
      : clean.slice(0, 6);
  if (hex.length !== 6) return null;
  const n = Number.parseInt(hex, 16);
  if (Number.isNaN(n)) return null;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) * 0.5;
  const d = max - min;
  if (d < 1e-5) return [0, 0, l];
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) h = ((gn - bn) / d + (gn < bn ? 6 : 0)) / 6;
  else if (max === gn) h = ((bn - rn) / d + 2) / 6;
  else h = ((rn - gn) / d + 4) / 6;
  return [h * 360, s, l];
}

function hslToRgb(hDeg: number, s: number, l: number): [number, number, number] {
  const h = (((hDeg % 360) + 360) % 360) / 360;
  if (s < 1e-5) {
    const v = Math.round(clamp(l, 0, 1) * 255);
    return [v, v, v];
  }
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const chan = (t: number) => {
    let x = t;
    if (x < 0) x += 1;
    if (x > 1) x -= 1;
    if (x < 1 / 6) return p + (q - p) * 6 * x;
    if (x < 1 / 2) return q;
    if (x < 2 / 3) return p + (q - p) * (2 / 3 - x) * 6;
    return p;
  };
  return [
    Math.round(clamp(chan(h + 1 / 3), 0, 1) * 255),
    Math.round(clamp(chan(h), 0, 1) * 255),
    Math.round(clamp(chan(h - 1 / 3), 0, 1) * 255),
  ];
}

function hexFromHsl(h: number, s: number, l: number): string {
  const [r, g, b] = hslToRgb(h, s, l);
  return `#${r.toString(16).padStart(2, "0")}${g.toString(16).padStart(2, "0")}${b.toString(16).padStart(2, "0")}`;
}

function rgbStrFromHsl(h: number, s: number, l: number): string {
  const [r, g, b] = hslToRgb(h, s, l);
  return `${r}, ${g}, ${b}`;
}

/**
 * Picks the most expressive (saturated, balanced-luminance) artwork hex as the M3 seed,
 * falling back to Sonido's classic olive-lime hue when artwork is absent or monochrome.
 */
function pickSeedHsl(hexes: string[]): { h: number; s: number; h2: number; s2: number } {
  const fallback = { h: 76, s: 0.44, h2: 88, s2: 0.36 };
  const parsed = hexes
    .map((hx) => parseHex(hx))
    .filter((v): v is [number, number, number] => v !== null)
    .map(([r, g, b]) => {
      const [h, s, l] = rgbToHsl(r, g, b);
      // Prefer vivid mid-tone hues over washed-out whites or murky blacks
      const lumWeight = 1 - Math.abs(l - 0.52) * 1.4;
      const score = s * Math.max(0.2, lumWeight);
      return { h, s, l, score };
    })
    .sort((a, b) => b.score - a.score);

  const primary = parsed[0];
  if (!primary || primary.s < 0.08) {
    return fallback;
  }
  const secondary = parsed.find((c, i) => i > 0 && c.s >= 0.08) ?? primary;
  return { h: primary.h, s: primary.s, h2: secondary.h, s2: secondary.s };
}

export function deriveM3SongPalette(hexes: string[]): M3SongPalette {
  const { h, s, h2, s2 } = pickSeedHsl(hexes);

  // Dark Material 3 Expressive tones (high readability, rich song-tinted neutrals)
  const dBgSat = clamp(s * 0.42, 0.14, 0.30);
  const dAccSat = clamp(s * 0.88, 0.44, 0.78);
  const dTint1 = rgbStrFromHsl(h, clamp(s * 0.78, 0.38, 0.70), 0.62);
  const dTint2 = rgbStrFromHsl(h2, clamp(s2 * 0.68, 0.32, 0.62), 0.50);
  const dBgRgb = rgbStrFromHsl(h, dBgSat, 0.065);

  // Adjust accent lightness slightly for hues like deep blue/purple so contrast stays crisp
  const blueBoost = h > 205 && h < 290 ? 0.06 : 0;
  const dAccLum = clamp(0.71 + blueBoost, 0.68, 0.80);

  const dark: M3ToneSet = {
    bg: hexFromHsl(h, dBgSat, 0.065),
    bgRgb: dBgRgb,
    panel: hexFromHsl(h, dBgSat * 0.92, 0.092),
    elevated: hexFromHsl(h, dBgSat * 0.88, 0.115),
    surface: hexFromHsl(h, dBgSat * 0.88, 0.125),
    surfaceHi: hexFromHsl(h, dBgSat * 0.92, 0.175),
    ink: hexFromHsl(h, 0.18, 0.95),
    muted: `hsla(${Math.round(h)}, 16%, 90%, 0.58)`,
    accent: hexFromHsl(h, dAccSat, dAccLum),
    accentInk: hexFromHsl(h, clamp(dBgSat + 0.08, 0.22, 0.42), 0.09),
    accentBorder: hexFromHsl(h, clamp(s * 0.45, 0.20, 0.40), 0.28),
    track: hexFromHsl(h, dBgSat * 0.85, 0.21),
    tint1: `rgba(${dTint1}, 0.58)`,
    tint2: `rgba(${dTint2}, 0.40)`,
  };

  // Light Material 3 Expressive tones (soft tinted parchment + deep accessible primary)
  const lBgSat = clamp(s * 0.28, 0.10, 0.28);
  const lAccSat = clamp(s * 0.78, 0.38, 0.68);
  const lBgRgb = rgbStrFromHsl(h, lBgSat, 0.935);
  const lTint1 = rgbStrFromHsl(h, clamp(s * 0.65, 0.28, 0.56), 0.38);
  const lTint2 = rgbStrFromHsl(h2, clamp(s2 * 0.55, 0.24, 0.48), 0.52);

  const light: M3ToneSet = {
    bg: hexFromHsl(h, lBgSat, 0.935),
    bgRgb: lBgRgb,
    panel: hexFromHsl(h, lBgSat * 0.9, 0.96),
    elevated: hexFromHsl(h, lBgSat * 0.92, 0.895),
    surface: hexFromHsl(h, lBgSat * 0.92, 0.88),
    surfaceHi: hexFromHsl(h, lBgSat * 0.95, 0.825),
    ink: hexFromHsl(h, 0.24, 0.11),
    muted: `hsla(${Math.round(h)}, 18%, 14%, 0.58)`,
    accent: hexFromHsl(h, lAccSat, 0.32),
    accentInk: "#ffffff",
    accentBorder: hexFromHsl(h, lBgSat * 1.15, 0.76),
    track: hexFromHsl(h, lBgSat * 0.95, 0.80),
    tint1: `rgba(${lTint1}, 0.38)`,
    tint2: `rgba(${lTint2}, 0.24)`,
  };

  return { dark, light };
}

export function buildM3ShellCssVars(p: M3SongPalette, isLight: boolean): string {
  const t = isLight ? p.light : p.dark;
  const cardBg = isLight ? "#ffffff" : t.surface;
  return [
    `--bg-base: ${t.bg}`,
    `--bg-elevated: ${t.elevated}`,
    `--bg-panel: ${t.panel}`,
    `--bg-popover: ${isLight ? "#ffffff" : t.surfaceHi}`,
    `--bg-glass: ${cardBg}`,
    `--bg-glass-strong: ${isLight ? t.elevated : t.surfaceHi}`,
    `--bg-glass-pill: ${t.surface}`,
    `--bg-card: ${cardBg}`,
    `--bg-card-hover: ${isLight ? t.elevated : t.surfaceHi}`,
    `--glass-border: ${isLight ? t.accentBorder : "transparent"}`,
    `--glass-border-strong: ${t.accentBorder}`,
    `--text-primary: ${t.ink}`,
    `--text-secondary: ${t.muted}`,
    `--accent: ${t.accent}`,
    `--accent-contrast: ${t.accentInk}`,
    `--accent-brand: ${t.accent}`,
    `--accent-soft: ${t.surfaceHi}`,
    `--accent-border: ${t.accentBorder}`,
    `--slider-track: ${t.track}`,
    `--slider-fill: ${t.accent}`,
    `--eq-canvas: ${t.bg}`,
    `--eq-card: ${t.surface}`,
    `--eq-graph-bg: ${t.panel}`,
    `--eq-grid: ${t.track}`,
    `--eq-accent: ${t.accent}`,
    `--eq-track: ${t.track}`,
    `--eq-thumb: ${t.accent}`,
    `--danger-bg: ${t.surfaceHi}`,
    `--danger-text: ${t.ink}`,
  ].join("; ");
}

export function buildDuotoneCssVars(p: M3SongPalette): string {
  return [
    `--dh-d-bg: ${p.dark.bg}`,
    `--dh-d-bg-rgb: ${p.dark.bgRgb}`,
    `--dh-d-surface: ${p.dark.surface}`,
    `--dh-d-surface-hi: ${p.dark.surfaceHi}`,
    `--dh-d-ink: ${p.dark.ink}`,
    `--dh-d-muted: ${p.dark.muted}`,
    `--dh-d-accent: ${p.dark.accent}`,
    `--dh-d-accent-ink: ${p.dark.accentInk}`,
    `--dh-d-tint-1: ${p.dark.tint1}`,
    `--dh-d-tint-2: ${p.dark.tint2}`,
    `--dh-l-bg: ${p.light.bg}`,
    `--dh-l-bg-rgb: ${p.light.bgRgb}`,
    `--dh-l-surface: ${p.light.surface}`,
    `--dh-l-surface-hi: ${p.light.surfaceHi}`,
    `--dh-l-ink: ${p.light.ink}`,
    `--dh-l-muted: ${p.light.muted}`,
    `--dh-l-accent: ${p.light.accent}`,
    `--dh-l-accent-ink: ${p.light.accentInk}`,
    `--dh-l-tint-1: ${p.light.tint1}`,
    `--dh-l-tint-2: ${p.light.tint2}`,
  ].join("; ");
}
