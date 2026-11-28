import assert from "node:assert/strict";
import test from "node:test";
import { TABS, isTabScreen, showsNavbar, activeTab, libraryBadge, navCollapsed, NAV_COLLAPSE_AT, NAV_EXPAND_AT } from "../src/lib/ui/tabs.js";

test("the four tabs are home, search, library, account with Feather names", () => {
  assert.deepEqual(TABS.map((t) => t.key), ["home", "search", "library", "account"]);
  assert.deepEqual(TABS.map((t) => t.icon), ["home", "search", "folder", "user"]);
});

test("navbar shows on tabs and overlays, never on welcome/onboarding", () => {
  for (const s of ["home", "search", "library", "account", "game", "downloads"]) {
    assert.ok(showsNavbar(s), s);
  }
  for (const s of ["welcome", "onboarding", "", undefined]) {
    assert.equal(showsNavbar(s), false);
  }
});

test("an overlay highlights the tab it was opened from", () => {
  assert.equal(activeTab("search"), "search");
  assert.equal(activeTab("game", "search"), "search");
  assert.equal(activeTab("downloads", "library"), "library");
  assert.equal(activeTab("game", "nonsense"), "home");
  assert.equal(activeTab("welcome"), null);
});

test("isTabScreen distinguishes tabs from overlays", () => {
  assert.ok(isTabScreen("library"));
  assert.equal(isTabScreen("game"), false);
});

test("library badge counts active transfers, caps at 9+, hides at zero", () => {
  assert.equal(libraryBadge(0), null);
  assert.equal(libraryBadge(-2), null);
  assert.equal(libraryBadge(NaN), null);
  assert.equal(libraryBadge(3), "3");
  assert.equal(libraryBadge(12), "9+");
});
test("scrolling down collapses the floating pill, near-top expands it", () => {
  assert.equal(navCollapsed(false, NAV_COLLAPSE_AT + 1), true);
  assert.equal(navCollapsed(true, NAV_EXPAND_AT - 1), false);
  assert.equal(navCollapsed(false, 0), false);
});

test("the hysteresis band keeps the current shape instead of flickering", () => {
  const mid = (NAV_COLLAPSE_AT + NAV_EXPAND_AT) / 2;
  assert.equal(navCollapsed(true, mid), true);
  assert.equal(navCollapsed(false, mid), false);
  // Exactly on a threshold is inside the band: no change.
  assert.equal(navCollapsed(false, NAV_COLLAPSE_AT), false);
  assert.equal(navCollapsed(true, NAV_EXPAND_AT), true);
});

test("a non-numeric scroll position never changes the shape", () => {
  assert.equal(navCollapsed(true, NaN), true);
  assert.equal(navCollapsed(false, undefined), false);
});
