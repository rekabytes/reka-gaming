// Single owner of theme state. Components read tokens from here instead of
// inventing colours. The values themselves live in app.css so Tailwind can see
// them as utilities; this hook is the JS-side view of the same set.
//
// Only one theme ships today. The hook is the seam for a future one, not a
// promise of a light mode.

const TOKENS = {
  dark: {
    name: "dark",
    bg: "--bg",
    bgRaised: "--bg-raised",
    bgHover: "--bg-hover",
    line: "--line",
    lineStrong: "--line-strong",
    lineSoft: "--line-soft",
    text: "--text",
    textDim: "--text-dim",
    textFaint: "--text-faint",
    accent: "--accent",
    accentSoft: "--accent-soft",
    accentGlow: "--accent-glow",
    accentTint: "--accent-tint",
    ok: "--ok",
    warn: "--warn",
    err: "--err",
  },
};

let active = $state("dark");

/** Read a token's current value. Returns "" outside a document. */
function readToken(name) {
  if (typeof document === "undefined") return "";
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

/**
 * The theme hook. Returns the active theme name, its token map, and helpers.
 * Safe to call from any component; there is one shared theme, not one per call.
 */
export function useTheme() {
  return {
    get name() {
      return active;
    },
    get tokens() {
      return TOKENS[active];
    },
    /** CSS var reference for use in a style attribute or a CSS file. */
    ref(key) {
      const token = TOKENS[active][key];
      return token ? `var(${token})` : "";
    },
    /** Resolved colour, for the rare case that needs a real value. */
    value(key) {
      const token = TOKENS[active][key];
      return token ? readToken(token) : "";
    },
  };
}

export const themeNames = Object.keys(TOKENS);
