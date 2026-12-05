import assert from "node:assert/strict";
import test from "node:test";
import { SvelteMap } from "svelte/reactivity";
import { mergeScans, steamEntry, isSteamOwned, installed, uninstallGame } from "../src/features/library/installed.svelte.js";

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

test("a rescan that forgets an appId keeps the one already known", () => {
  const store = new SvelteMap();
  mergeScans(store, [entry("/games/A", "reka", { steamAppId: 1234 })]);
  // The same folder, now seen without an id: an offline index read returns the
  // bare folder record. It must not wipe the id the first scan resolved.
  mergeScans(store, [entry("/games/A", "manual", { steamAppId: null })]);
  assert.equal(store.get("/games/A").steamAppId, 1234);
});

test("a rescan that learns a real appId takes the new one", () => {
  const store = new SvelteMap([["/g", entry("/g", "reka", { steamAppId: 1 })]]);
  mergeScans(store, [entry("/g", "reka", { steamAppId: 2 })]);
  assert.equal(store.get("/g").steamAppId, 2);
});

test("uninstallGame calls the command and removes the record on success", async () => {
  const seen = [];
  installed.set("/library/Downloads/Done", entry("/library/Downloads/Done", "reka"));
  globalThis.window = {
    __TAURI_INTERNALS__: {
      async invoke(command, args) {
        seen.push({ command, args });
        return true;
      },
    },
  };
  const ok = await uninstallGame("/library/Downloads/Done", "/library");
  assert.equal(ok, true);
  assert.equal(seen[0].command, "uninstall_game");
  assert.deepEqual(seen[0].args, { folder: "/library/Downloads/Done", library: "/library" });
  assert.equal(installed.has("/library/Downloads/Done"), false, "the card leaves the store");
});

test("a failed uninstall keeps the record so the card stays", async () => {
  installed.set("/busy/Game", entry("/busy/Game", "manual"));
  globalThis.window = {
    __TAURI_INTERNALS__: {
      async invoke() {
        throw { code: "io", message: "The game folder is busy.", action: "Close the game." };
      },
    },
  };
  await assert.rejects(() => uninstallGame("/busy/Game", ""));
  assert.equal(installed.has("/busy/Game"), true, "a refused delete must not hide the card");
  installed.delete("/busy/Game");
});
