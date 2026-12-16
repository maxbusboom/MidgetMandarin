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

export interface Theme {
  id: ThemeId;
  name: string;
  zh: string;
  light: Palette;
  dark: Palette;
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
  },
];

export interface Appearance {
  theme: ThemeId;
  mode: Mode;
  // Faint noun/verb/adjective tints in the reader.
  highlights: boolean;
  // How white PDF pages are shown in dark mode.
  darkPages: DarkPages;
}

export const DEFAULT_APPEARANCE: Appearance = { theme: "cinnabar", mode: "system", highlights: true, darkPages: "dim" };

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
  const palette = themeById(a.theme)[dark ? "dark" : "light"];
  for (const [key, value] of Object.entries(palette)) {
    root.style.setProperty(`--mm-${kebab(key)}`, value);
  }
  root.classList.toggle("dark", dark);
  root.style.colorScheme = dark ? "dark" : "light";
  root.dataset.highlights = a.highlights ? "on" : "off";
  root.dataset.pages = a.darkPages;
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
