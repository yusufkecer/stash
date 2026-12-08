import type { ThemeId } from "./types";

export interface NoteTheme {
  id: ThemeId;
  label: string;
  isDark: boolean;
  /** RGB triplet for base translucent surface (combined with user opacity) */
  surfaceRgb: string;
  /** Subtle top header tint RGB */
  headerRgb: string;
  /** Crisp primary accent hex */
  accent: string;
  /** Swatch preview color */
  swatch: string;
  /** Primary text color */
  text: string;
  /** Muted secondary text & icon color */
  muted: string;
  /** Subtle hairline border */
  border: string;
  /** Hover surface for icon buttons */
  hoverBg: string;
  /** Active icon pill background */
  activeBg: string;
  /** Popover surface (solid enough for legibility, no heavy blur) */
  popoverBg: string;
}

export const NOTE_THEMES: Record<ThemeId, NoteTheme> = {
  amber: {
    id: "amber",
    label: "Kehribar",
    isDark: false,
    surfaceRgb: "254, 249, 232",
    headerRgb: "251, 240, 206",
    accent: "#D98A16",
    swatch: "#F5C869",
    text: "#2A2216",
    muted: "#7A6A52",
    border: "rgba(180, 134, 48, 0.22)",
    hoverBg: "rgba(120, 86, 24, 0.08)",
    activeBg: "rgba(217, 138, 22, 0.16)",
    popoverBg: "#FFFDF6",
  },
  sage: {
    id: "sage",
    label: "Adaçayı",
    isDark: false,
    surfaceRgb: "238, 247, 241",
    headerRgb: "221, 239, 227",
    accent: "#2E8B57",
    swatch: "#8CCFA6",
    text: "#18281F",
    muted: "#567062",
    border: "rgba(46, 139, 87, 0.2)",
    hoverBg: "rgba(28, 92, 58, 0.08)",
    activeBg: "rgba(46, 139, 87, 0.15)",
    popoverBg: "#F7FCF9",
  },
  sky: {
    id: "sky",
    label: "Buz Mavisi",
    isDark: false,
    surfaceRgb: "238, 246, 253",
    headerRgb: "220, 236, 250",
    accent: "#2B7BD6",
    swatch: "#8BC2F7",
    text: "#172433",
    muted: "#566C84",
    border: "rgba(43, 123, 214, 0.2)",
    hoverBg: "rgba(28, 84, 150, 0.08)",
    activeBg: "rgba(43, 123, 214, 0.15)",
    popoverBg: "#F7FBFF",
  },
  lavender: {
    id: "lavender",
    label: "Lavanta",
    isDark: false,
    surfaceRgb: "245, 242, 253",
    headerRgb: "233, 227, 250",
    accent: "#7C5CE0",
    swatch: "#B9A5F5",
    text: "#221C33",
    muted: "#6B6187",
    border: "rgba(124, 92, 224, 0.2)",
    hoverBg: "rgba(86, 60, 168, 0.08)",
    activeBg: "rgba(124, 92, 224, 0.15)",
    popoverBg: "#FBF9FF",
  },
  rose: {
    id: "rose",
    label: "Gül Kurusu",
    isDark: false,
    surfaceRgb: "253, 242, 245",
    headerRgb: "249, 227, 234",
    accent: "#D45276",
    swatch: "#F2A2B8",
    text: "#311B22",
    muted: "#845A67",
    border: "rgba(212, 82, 118, 0.2)",
    hoverBg: "rgba(160, 48, 82, 0.08)",
    activeBg: "rgba(212, 82, 118, 0.15)",
    popoverBg: "#FFF9FB",
  },
  pearl: {
    id: "pearl",
    label: "İnci",
    isDark: false,
    surfaceRgb: "249, 249, 250",
    headerRgb: "240, 241, 244",
    accent: "#525866",
    swatch: "#E4E6EB",
    text: "#181A1F",
    muted: "#686E7C",
    border: "rgba(24, 26, 31, 0.12)",
    hoverBg: "rgba(24, 26, 31, 0.06)",
    activeBg: "rgba(24, 26, 31, 0.11)",
    popoverBg: "#FFFFFF",
  },
  graphite: {
    id: "graphite",
    label: "Grafit",
    isDark: true,
    surfaceRgb: "30, 32, 38",
    headerRgb: "38, 41, 49",
    accent: "#8EA4C8",
    swatch: "#3A3F4B",
    text: "#ECEFF4",
    muted: "#959DAC",
    border: "rgba(255, 255, 255, 0.1)",
    hoverBg: "rgba(255, 255, 255, 0.08)",
    activeBg: "rgba(142, 164, 200, 0.2)",
    popoverBg: "#252830",
  },
  midnight: {
    id: "midnight",
    label: "Gece",
    isDark: true,
    surfaceRgb: "20, 22, 30",
    headerRgb: "27, 30, 42",
    accent: "#F0B44C",
    swatch: "#1B1E2A",
    text: "#F3F4F8",
    muted: "#8E95A9",
    border: "rgba(255, 255, 255, 0.09)",
    hoverBg: "rgba(255, 255, 255, 0.08)",
    activeBg: "rgba(240, 180, 76, 0.18)",
    popoverBg: "#1A1D28",
  },
};

export const THEME_LIST: NoteTheme[] = Object.values(NOTE_THEMES);

export function getTheme(color: string): NoteTheme {
  return NOTE_THEMES[color as ThemeId] ?? NOTE_THEMES.graphite;
}
