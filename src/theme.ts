import { createContext, useContext, useEffect, useState } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

// Every colour in the UI comes from these tokens (see index.css, which maps
// them to Tailwind classes such as bg-surface / text-muted / bg-accent).
// A theme is a palette with a light and a dark version; the mode picks one.
export interface Palette {
  app: string; // window background
  canvas: string; // sidebar, page backdrop, sunken areas
  surface: string; // cards, popups, inputs
  subtle: string; // hover and quiet fills
  line: string; // borders and dividers
  fg: string; // body text
  muted: string; // secondary text
  faint: string; // hints, placeholders
  accent: string;
  accentHover: string;
  accentSoft: string; // tinted backgrounds (selected nav item, badges)
  accentFg: string; // accent-coloured text on accentSoft
  onAccent: string; // text on a solid accent button
}

// Reader highlight colours as "r g b" (index.css picks the opacity):
// nouns, verbs, adjectives, and the dotted underline under idioms. Each theme
// has its own set, chosen to sit with its palette rather than fight it.
export interface Highlights {
  n: string;
  v: string;
  a: string;
  i: string;
}

export interface Theme {
  id: ThemeId;
  name: string;
  zh: string;
  light: Palette;
  dark: Palette;
  hl: { light: Highlights; dark: Highlights };
  // Saturation (%) for the other parts of speech, whose hues are shared (see
  // EXTRA_HUES): low for Graphite and Sepia, higher for the bolder themes.
  posSaturation: number;
}

// The parts of speech the reader can colour (sidecar/segmentation.py
// _CATEGORY), in legend order; "i" is the idiom underline.
export type PosCategory = "n" | "v" | "a" | "d" | "r" | "m" | "p" | "c" | "u" | "i";

export const POS_CATEGORIES: { id: PosCategory; label: string; example: string }[] = [
  { id: "n", label: "Noun", example: "书" },
  { id: "v", label: "Verb", example: "看" },
  { id: "a", label: "Adjective", example: "好" },
  { id: "d", label: "Adverb", example: "很" },
  { id: "r", label: "Pronoun", example: "我" },
  { id: "m", label: "Number & measure", example: "三个" },
  { id: "p", label: "Preposition", example: "在" },
  { id: "c", label: "Conjunction", example: "和" },
  { id: "u", label: "Particle", example: "的" },
  { id: "i", label: "Idiom", example: "成语" },
];

// Hues for the parts of speech beyond noun/verb/adjective, spread around
// the wheel away from the themes' noun (blue), verb (green) and adjective
// (red-orange) colours. Particles use the theme's own grey instead.
const EXTRA_HUES: Record<"d" | "r" | "m" | "p" | "c", number> = { d: 280, r: 330, m: 45, p: 165, c: 245 };

function hslTriple(h: number, s: number, l: number): string {
  const sat = s / 100;
  const lig = l / 100;
  const k = (n: number) => (n + h / 30) % 12;
  const a = sat * Math.min(lig, 1 - lig);
  const f = (n: number) => lig - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return [f(0), f(8), f(4)].map((x) => Math.round(x * 255)).join(" ");
}

function hexTriple(hex: string): string {
  const v = parseInt(hex.slice(1), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255].join(" ");
}

// Every category's colour for a theme and mode, as "r g b".
export function posColours(theme: Theme, dark: boolean): Record<PosCategory, string> {
  const base = theme.hl[dark ? "dark" : "light"];
  const lightness = dark ? 70 : 46;
  const extra = Object.fromEntries(
    Object.entries(EXTRA_HUES).map(([k, h]) => [k, hslTriple(h, theme.posSaturation, lightness)]),
  ) as Record<keyof typeof EXTRA_HUES, string>;
  return { ...base, ...extra, u: hexTriple(theme[dark ? "dark" : "light"].muted) };
}

export type ThemeId = "cinnabar" | "jade" | "indigo" | "sepia" | "graphite";
export type Mode = "system" | "light" | "dark";
export type DarkPages = "normal" | "dim" | "invert";

export const THEMES: Theme[] = [
  {
    id: "cinnabar",
    name: "Cinnabar",
    zh: "朱砂",
    light: {
      app: "#FAF8F5", canvas: "#F1EDE6", surface: "#FFFFFF", subtle: "#F4F0EA", line: "#E4DDD3",
      fg: "#1F1D1A", muted: "#6B645B", faint: "#9C948A",
      accent: "#B8432F", accentHover: "#A03A28", accentSoft: "#F6E3DE", accentFg: "#8E3322", onAccent: "#FFFFFF",
    },
    dark: {
      app: "#181614", canvas: "#121110", surface: "#211E1B", subtle: "#2A2622", line: "#36312C",
      fg: "#ECE7DF", muted: "#A9A096", faint: "#7A7269",
      accent: "#E07A5F", accentHover: "#E98E75", accentSoft: "#3A2621", accentFg: "#F0A48F", onAccent: "#1A0F0B",
    },
    posSaturation: 38,
    hl: {
      light: { n: "70 130 160", v: "105 140 85", a: "196 110 80", i: "185 135 40" },
      dark: { n: "120 175 205", v: "150 190 125", a: "232 150 120", i: "225 180 90" },
    },
  },
  {
    id: "jade",
    name: "Jade",
    zh: "翡翠",
    light: {
      app: "#F6F8F6", canvas: "#ECF0ED", surface: "#FFFFFF", subtle: "#EEF3F0", line: "#DCE4DF",
      fg: "#18201C", muted: "#5C6862", faint: "#8D9893",
      accent: "#2F7D6D", accentHover: "#276A5C", accentSoft: "#DDEFEA", accentFg: "#23604F", onAccent: "#FFFFFF",
    },
    dark: {
      app: "#131816", canvas: "#0E1211", surface: "#1A201E", subtle: "#222A27", line: "#2E3834",
      fg: "#E4ECE8", muted: "#9AA8A1", faint: "#6E7C75",
      accent: "#5FBFA8", accentHover: "#78CCB8", accentSoft: "#1C332D", accentFg: "#8AD6C3", onAccent: "#08140F",
    },
    posSaturation: 34,
    hl: {
      light: { n: "60 120 170", v: "47 125 109", a: "160 100 150", i: "180 140 50" },
      dark: { n: "110 170 220", v: "95 191 168", a: "205 150 195", i: "225 190 100" },
    },
  },
  {
    id: "indigo",
    name: "Indigo",
    zh: "靛青",
    light: {
      app: "#F7F8FB", canvas: "#ECEFF5", surface: "#FFFFFF", subtle: "#EFF2F8", line: "#DDE2EC",
      fg: "#1A1D26", muted: "#5E6577", faint: "#9098AA",
      accent: "#3F51A8", accentHover: "#34448F", accentSoft: "#E2E6F6", accentFg: "#2F3D85", onAccent: "#FFFFFF",
    },
    dark: {
      app: "#14161D", canvas: "#0F1116", surface: "#1B1E27", subtle: "#232733", line: "#30354A",
      fg: "#E5E8F0", muted: "#A0A6B8", faint: "#707789",
      accent: "#8C9BEA", accentHover: "#A2AEEF", accentSoft: "#252B48", accentFg: "#B0BCF5", onAccent: "#0D1030",
    },
    posSaturation: 42,
    hl: {
      light: { n: "63 81 168", v: "45 135 125", a: "170 90 140", i: "190 140 50" },
      dark: { n: "140 155 234", v: "110 200 185", a: "215 140 190", i: "230 190 100" },
    },
  },
  {
    id: "sepia",
    name: "Sepia",
    zh: "茶褐",
    light: {
      app: "#F5EFE3", canvas: "#EBE2D1", surface: "#FBF7EE", subtle: "#EFE7D8", line: "#DDD1BC",
      fg: "#2E261C", muted: "#6F6252", faint: "#9C8F7C",
      accent: "#8A5A2B", accentHover: "#754B22", accentSoft: "#EBDCC6", accentFg: "#6B4520", onAccent: "#FFF9EF",
    },
    dark: {
      app: "#1C1814", canvas: "#16130F", surface: "#241F1A", subtle: "#2D2721", line: "#3B342C",
      fg: "#E8DDCB", muted: "#AD9F8A", faint: "#7F735F",
      accent: "#D3A36A", accentHover: "#DDB27F", accentSoft: "#3A2E21", accentFg: "#E6BF8E", onAccent: "#1C1307",
    },
    posSaturation: 28,
    hl: {
      light: { n: "100 115 150", v: "115 130 75", a: "165 95 70", i: "138 90 43" },
      dark: { n: "160 170 200", v: "175 190 120", a: "215 145 115", i: "211 163 106" },
    },
  },
  {
    id: "graphite",
    name: "Graphite",
    zh: "墨",
    light: {
      app: "#F8F8F7", canvas: "#EEEEEC", surface: "#FFFFFF", subtle: "#F1F1EF", line: "#E0E0DC",
      fg: "#1C1C1B", muted: "#63635F", faint: "#96968F",
      accent: "#2B2B2A", accentHover: "#000000", accentSoft: "#E7E7E4", accentFg: "#2B2B2A", onAccent: "#FFFFFF",
    },
    dark: {
      app: "#161616", canvas: "#111111", surface: "#1E1E1E", subtle: "#272727", line: "#333333",
      fg: "#EAEAEA", muted: "#A3A3A3", faint: "#737373",
      accent: "#E6E6E6", accentHover: "#FFFFFF", accentSoft: "#2E2E2E", accentFg: "#F0F0F0", onAccent: "#111111",
    },
    posSaturation: 14,
    hl: {
      light: { n: "85 110 145", v: "95 125 100", a: "140 100 125", i: "150 120 60" },
      dark: { n: "150 170 200", v: "155 185 160", a: "200 160 180", i: "210 180 110" },
    },
  },
];

export interface Appearance {
  theme: ThemeId;
  mode: Mode;
  // Faint noun/verb/adjective tints in the reader.
  highlights: boolean;
  // How white PDF pages are shown in dark mode.
  darkPages: DarkPages;
  // The small key to the highlight colours in the reader.
  legend: boolean;
  // Parts of speech switched off individually (from the colour key).
  posOff: PosCategory[];
  // Highlight strength, 0 (faint) to 100 (strong); 50 is the designed look.
  hlIntensity: number;
}

export const DEFAULT_APPEARANCE: Appearance = {
  theme: "cinnabar",
  mode: "system",
  highlights: true,
  darkPages: "dim",
  legend: true,
  posOff: [],
  hlIntensity: 50,
};

// Opacity of the highlight colours at intensity 0, 50 and 100, per view and
// mode. The ends are limits, not just a scale:
// - the low end is the least opacity at which every theme's every colour
//   still differs visibly from the page (CIE76 ΔE ≥ 3);
// - Reflow tints sit behind the text, so the high end is capped where body
//   text keeps at least 5.9:1 contrast on the tint in every theme (WCAG AA
//   asks 4.5:1);
// - page overlays are blended with the page (index.css, .ov-hover: multiply,
//   or screen on inverted dark pages), so printed text keeps its own colour
//   at any opacity and can go higher.
const HL_ALPHA_RANGE = {
  reflow: { light: [0.075, 0.1, 0.3], dark: [0.06, 0.14, 0.34] },
  overlay: { light: [0.08, 0.2, 0.55], dark: [0.12, 0.24, 0.55] },
  underline: { light: [0.4, 0.75, 1], dark: [0.45, 0.8, 1] },
} as const;

function alphaAt([low, mid, high]: readonly [number, number, number], intensity: number): number {
  const t = Math.min(100, Math.max(0, intensity)) / 50;
  const a = t <= 1 ? low + (mid - low) * t : mid + (high - mid) * (t - 1);
  return Math.round(a * 1000) / 1000;
}

// localStorage rather than the app database: it is readable synchronously
// before the first paint (no flash of the wrong theme) and is shared by the
// main window and the detached chat/dictionary windows.
const STORAGE_KEY = "mm.appearance";
const EVENT = "appearance-changed";

export function loadAppearance(): Appearance {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
    const merged = { ...DEFAULT_APPEARANCE, ...saved };
    if (!THEMES.some((t) => t.id === merged.theme)) merged.theme = DEFAULT_APPEARANCE.theme;
    return merged;
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

const systemDark = () => window.matchMedia("(prefers-color-scheme: dark)").matches;

export function isDark(a: Appearance): boolean {
  return a.mode === "dark" || (a.mode === "system" && systemDark());
}

export function themeById(id: ThemeId): Theme {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

const kebab = (s: string) => s.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);

export function applyAppearance(a: Appearance) {
  const root = document.documentElement;
  const dark = isDark(a);
  const theme = themeById(a.theme);
  for (const [key, value] of Object.entries(theme[dark ? "dark" : "light"])) {
    root.style.setProperty(`--mm-${kebab(key)}`, value);
  }
  for (const [key, value] of Object.entries(posColours(theme, dark))) {
    root.style.setProperty(`--hl-${key}`, value);
  }
  root.classList.toggle("dark", dark);
  root.style.colorScheme = dark ? "dark" : "light";
  root.dataset.highlights = a.highlights ? "on" : "off";
  // A space-separated list, matched in index.css with [data-hl-off~="d"].
  root.dataset.hlOff = a.posOff.join(" ");
  root.dataset.pages = a.darkPages;
  const mode = dark ? "dark" : "light";
  root.style.setProperty("--hl-alpha", String(alphaAt(HL_ALPHA_RANGE.reflow[mode], a.hlIntensity)));
  root.style.setProperty("--hl-overlay-alpha", String(alphaAt(HL_ALPHA_RANGE.overlay[mode], a.hlIntensity)));
  root.style.setProperty("--hl-underline-alpha", String(alphaAt(HL_ALPHA_RANGE.underline[mode], a.hlIntensity)));
}

// Native title bar follows the chosen mode; "system" hands it back to macOS.
// That also drives prefers-color-scheme, so it must be cleared for "system".
function applyWindowTheme(a: Appearance) {
  getCurrentWindow()
    .setTheme(a.mode === "system" ? null : a.mode)
    .catch(() => {});
}

export function initAppearance() {
  const a = loadAppearance();
  applyAppearance(a);
  applyWindowTheme(a);
}

export function useAppearance() {
  const [appearance, setAppearance] = useState<Appearance>(loadAppearance);

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const onSystemChange = () => applyAppearance(loadAppearance());
    media.addEventListener("change", onSystemChange);
    // Another window changed it: adopt its saved value.
    const unlisten = listen(EVENT, () => {
      const next = loadAppearance();
      setAppearance(next);
      applyAppearance(next);
      applyWindowTheme(next);
    });
    return () => {
      media.removeEventListener("change", onSystemChange);
      unlisten.then((f) => f());
    };
  }, []);

  function update(partial: Partial<Appearance>) {
    const next = { ...appearance, ...partial };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    setAppearance(next);
    applyAppearance(next);
    applyWindowTheme(next);
    emit(EVENT).catch(() => {});
  }

  return { appearance, update };
}

// One useAppearance() lives at the app root (so every window, including the
// detached ones, follows changes); screens read it through this context.
export const AppearanceContext = createContext<ReturnType<typeof useAppearance> | null>(null);

export function useAppearanceContext() {
  const ctx = useContext(AppearanceContext);
  if (!ctx) throw new Error("AppearanceContext missing");
  return ctx;
}
