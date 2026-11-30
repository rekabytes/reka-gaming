// The bottom navbar's tab model. Pure data + logic so it is unit-testable;
// BottomNav.svelte only renders what this returns.

export const TABS = [
  { key: "home", label: "Home", icon: "home" },
  { key: "search", label: "Search", icon: "search" },
  { key: "library", label: "Library", icon: "folder" },
  { key: "downloads", label: "Downloads", icon: "download" },
  { key: "account", label: "Account", icon: "user" },
];

/** Screens that live inside the tab frame (navbar stays visible). */
const TAB_SCREENS = new Set(TABS.map((t) => t.key));

/** Detail keeps the navbar; the tab shown is the one it came from. */
const OVERLAY_SCREENS = new Set(["game"]);

export function isTabScreen(screen) {
  return TAB_SCREENS.has(screen);
}

export function showsNavbar(screen) {
  return TAB_SCREENS.has(screen) || OVERLAY_SCREENS.has(screen);
}

/**
 * Which tab is highlighted for a screen. Overlays highlight their origin tab
 * so opening a game from Search keeps Search lit.
 */
export function activeTab(screen, origin = "home") {
  if (TAB_SCREENS.has(screen)) return screen;
  if (OVERLAY_SCREENS.has(screen)) return TAB_SCREENS.has(origin) ? origin : "home";
  return null;
}

/** The little count bubble on the Downloads tab: active transfers right now. */
export function downloadsBadge(activeCount) {
  if (!Number.isFinite(activeCount) || activeCount <= 0) return null;
  return activeCount > 9 ? "9+" : String(activeCount);
}
/**
 * Floating navbar collapse rule. Scrolling down past the threshold collapses
 * the pill to dots; returning near the top expands it again. The gap between
 * the two thresholds is hysteresis so a slow scroll cannot flicker the bar.
 * Returns the next state; unknown input keeps the current one.
 */
export const NAV_COLLAPSE_AT = 96;
export const NAV_EXPAND_AT = 24;

export function navCollapsed(prev, scrollTop) {
  if (!Number.isFinite(scrollTop)) return prev;
  if (scrollTop > NAV_COLLAPSE_AT) return true;
  if (scrollTop < NAV_EXPAND_AT) return false;
  return prev;
}
