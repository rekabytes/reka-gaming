import assert from "node:assert/strict";
import test from "node:test";
import { SvelteMap } from "svelte/reactivity";
import { mergeScans, steamEntry, isSteamOwned } from "../src/features/library/installed.svelte.js";

const entry = (folder, source = "manual", extra = {}) => ({
  title: folder,
  folder,
  catalogId: "",
  steamAppId: null,
  source,
  ...extra,
});

test("mergeScans adds new folders and keeps reka records over guesses", () => {
  const store = new SvelteMap();
  mergeScans(store, [entry("/games/A", "reka", { catalogId: "id1" })]);
  mergeScans(store, [entry("/games/A", "manual"), entry("/games/B", "manual")]);
  assert.equal(store.get("/games/A").source, "reka");
  assert.equal(store.get("/games/A").catalogId, "id1");
  assert.equal(store.get("/games/B").source, "manual");
});

test("a newer reka record does replace an older reka record", () => {
  const store = new SvelteMap([["/g", entry("/g", "reka", { catalogId: "old" })]]);
  mergeScans(store, [entry("/g", "reka", { catalogId: "new" })]);
  assert.equal(store.get("/g").catalogId, "new");
});

test("malformed scan entries are dropped, never thrown", () => {
  const store = new SvelteMap();
  mergeScans(store, [null, undefined, { title: "no folder" }, "string", entry("/ok")]);
  assert.equal(store.size, 1);
});

test("steam entries normalize and refuse malformed payloads", () => {
  const ok = steamEntry({ title: "Counter", folder: "/steamapps/common/Counter", appId: 730, sizeBytes: 1, launchUri: "steam://rungameid/730" });
  assert.equal(ok.source, "steam");
  assert.equal(ok.steamAppId, 730);
  assert.equal(steamEntry({ title: "x", folder: "/y" }), null); // appId missing
  assert.equal(steamEntry(null), null);
});

test("isSteamOwned needs both source and a launch URI", () => {
  assert.equal(isSteamOwned({ source: "steam", launchUri: "steam://rungameid/1" }), true);
  assert.equal(isSteamOwned({ source: "steam" }), false);
  assert.equal(isSteamOwned({ source: "reka", launchUri: "steam://rungameid/1" }), false);
});
