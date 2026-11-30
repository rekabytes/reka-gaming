import assert from "node:assert/strict";
import test from "node:test";
import { TABS, isTabScreen, showsNavbar, activeTab, downloadsBadge, navCollapsed, NAV_COLLAPSE_AT, NAV_EXPAND_AT } from "../src/lib/ui/tabs.js";

test("the five tabs are home, search, library, downloads, account with Feather names", () => {
  assert.deepEqual(TABS.map((t) => t.key), ["home", "search", "library", "downloads", "account"]);
  assert.deepEqual(TABS.map((t) => t.icon), ["home", "search", "folder", "download", "user"]);
});

test("navbar shows on tabs and overlays, never on welcome/onboarding", () => {
  for (const s of ["home", "search", "library", "downloads", "account", "game"]) {
    assert.ok(showsNavbar(s), s);
  }
  for (const s of ["welcome", "onboarding", "", undefined]) {
    assert.equal(showsNavbar(s), false);
  }
});

test("an overlay highlights the tab it was opened from", () => {
  assert.equal(activeTab("search"), "search");
  assert.equal(activeTab("game", "search"), "search");
  // Downloads is a tab now: it lights itself, and a game opened from it
  // keeps Downloads lit.
  assert.equal(activeTab("downloads", "library"), "downloads");
  assert.equal(activeTab("game", "downloads"), "downloads");
  assert.equal(activeTab("game", "nonsense"), "home");
  assert.equal(activeTab("welcome"), null);
});

test("isTabScreen distinguishes tabs from overlays", () => {
  assert.ok(isTabScreen("library"));
  assert.ok(isTabScreen("downloads"));
  assert.equal(isTabScreen("game"), false);
});

test("the downloads badge counts active transfers, caps at 9+, hides at zero", () => {
  assert.equal(downloadsBadge(0), null);
  assert.equal(downloadsBadge(-2), null);
  assert.equal(downloadsBadge(NaN), null);
  assert.equal(downloadsBadge(3), "3");
  assert.equal(downloadsBadge(12), "9+");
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
