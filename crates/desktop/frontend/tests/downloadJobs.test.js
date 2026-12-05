import assert from "node:assert/strict";
import test from "node:test";
import { downloadGame, downloads, jobKey, removeSavedAt } from "../src/lib/downloads.svelte.js";

test("a game download shares its state with the Downloads page", async () => {
  const id = "fixture-game";
  const calls = [];
  let channel;
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback(listener) { channel = listener; return 7; },
      unregisterCallback() {},
      async invoke(command, args) {
        calls.push({ command, args });
        channel({ index: 1, message: { bytesWritten: 4, totalBytes: 8 } });
        return { path: "/library/Fixture/game.zip" };
      },
    },
  };

  await downloadGame({ id, title: "Fixture", folder: "/library" });

  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "download_game");
  assert.deepEqual(
    { id: calls[0].args.id, folder: calls[0].args.folder },
    { id, folder: "/library" },
  );
  assert.equal(calls[0].args.provider, undefined);
  assert.equal(calls[0].args.pastedLink, undefined);
  const job = downloads.get(jobKey(id));
  assert.equal(job.state, "saved");
  assert.equal(job.path, "/library/Fixture/game.zip");
  downloads.delete(jobKey(id));
});

test("a failed download keeps its error and can be retried", async () => {
  const id = "fixture-fail";
  let attempts = 0;
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback() { return 9; },
      unregisterCallback() {},
      async invoke() {
        attempts += 1;
        if (attempts === 1) {
          throw { code: "invalidInput", message: "No download link has been added for this game yet.", action: "", detail: "" };
        }
        return { path: "/library/Fixture/game.zip" };
      },
    },
  };

  await downloadGame({ id, title: "Fixture", folder: "/library" });
  const failed = downloads.get(jobKey(id));
  assert.equal(failed.state, "failed");
  assert.equal(failed.error.code, "invalidInput");

  await downloadGame(failed);
  assert.equal(downloads.get(jobKey(id)).state, "saved");
  downloads.delete(jobKey(id));
});

test("an active download cannot be started twice", async () => {
  const id = "fixture-active";
  downloads.set(jobKey(id), { key: id, id, title: "Fixture", folder: "/library", state: "running" });
  let invoked = false;
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback() { return 1; },
      unregisterCallback() {},
      async invoke() { invoked = true; return { path: "/x" }; },
    },
  };
  await downloadGame({ id, title: "Fixture", folder: "/library" });
  assert.equal(invoked, false);
  downloads.delete(jobKey(id));
});

test("speed sampling smooths and history is bounded", async () => {
  const { pushSample, formatSpeed, formatEta, etaOf } = await import("../src/lib/downloads.svelte.js");
  let h = [];
  h = pushSample(h, 0, 1000);
  h = pushSample(h, 1024 * 1024, 2000); // 1 MB/s instant
  assert.equal(h[1].speed, 1024 * 1024);
  h = pushSample(h, 1024 * 1024 + 512 * 1024, 3000); // 0.5 MB/s instant
  assert.ok(h[2].speed < 1024 * 1024 && h[2].speed > 512 * 1024, "EMA between the two");
  for (let i = 0; i < 100; i++) h = pushSample(h, i * 1000, 4000 + i * 250);
  assert.ok(h.length <= 60, "history bounded");
  assert.equal(formatSpeed(1024 * 1024), "1.0 MB/s");
  assert.equal(formatSpeed(0), "0 MB/s");
  assert.equal(formatEta(45), "45s left");
  assert.equal(formatEta(125), "2m 5s left");
  assert.equal(formatEta(NaN), "");
  assert.equal(etaOf({ progress: { bytesWritten: 5, totalBytes: 10 }, speed: 1 }), "5s left");
  assert.equal(etaOf({ progress: { bytesWritten: 5, totalBytes: 10 }, speed: 0 }), "");
});

test("extract stage keeps the job active and receipt marks extracted", async () => {
  const { downloadGame, downloads, jobKey, isActive } = await import("../src/lib/downloads.svelte.js");
  const id = "fixture-extract";
  let channel;
  let seenStates = [];
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback(listener) { channel = listener; return 11; },
      unregisterCallback() {},
      async invoke() {
        channel({ index: 1, message: { bytesWritten: 8, totalBytes: 8, stage: "download" } });
        channel({ index: 2, message: { bytesWritten: 1, totalBytes: 2, stage: "extract" } });
        seenStates.push(downloads.get(jobKey(id)).state);
        return { path: "/library/Fixture", extracted: true };
      },
    },
  };
  await downloadGame({ id, title: "Fixture", folder: "/library" });
  assert.deepEqual(seenStates, ["extracting"]);
  assert.ok(isActive({ state: "extracting" }));
  const job = downloads.get(jobKey(id));
  assert.equal(job.state, "saved");
  assert.equal(job.extracted, true);
  downloads.delete(jobKey(id));
});

// --- persisted history ------------------------------------------------------
import { loadHistory, saveHistory } from "../src/lib/downloads.svelte.js";

function fakeStorage() {
  const map = new Map();
  return {
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => map.set(k, v),
  };
}

test("finished jobs round-trip through storage; active jobs never persist", () => {
  const storage = fakeStorage();
  const jobs = [
    { key: "a", id: "a", title: "A", folder: "/games", state: "saved", path: "/games/A",
      extracted: true, progress: { totalBytes: 123 }, finishedAt: 1000 },
    { key: "b", id: "b", title: "B", folder: "/games", state: "running" },
    { key: "c", id: "c", title: "C", folder: "/games", state: "failed",
      error: { code: "io", message: "disk full", action: "free space", detail: "secret-detail" } },
  ];
  saveHistory(jobs, storage);
  const loaded = loadHistory(storage);
  assert.equal(loaded.length, 2);
  assert.equal(loaded[0].state, "saved");
  assert.equal(loaded[0].totalBytes, 123);
  assert.equal(loaded[0].extracted, true);
  assert.equal(loaded[1].error.message, "disk full");
  assert.equal(loaded[1].error.detail, "", "raw details are not persisted");
});

test("corrupt or hostile storage content is ignored, not thrown", () => {
  const storage = fakeStorage();
  storage.setItem("reka.downloadHistory", "{not json");
  assert.deepEqual(loadHistory(storage), []);
  storage.setItem("reka.downloadHistory", JSON.stringify([{ state: "running", id: "x", title: "X" }, null, 5]));
  assert.deepEqual(loadHistory(storage), []);
  storage.setItem("reka.downloadHistory", JSON.stringify({ nope: true }));
  assert.deepEqual(loadHistory(storage), []);
});

test("history is capped at 50 entries", () => {
  const storage = fakeStorage();
  const jobs = Array.from({ length: 80 }, (_, i) => ({
    key: `g${i}`, id: `g${i}`, title: `G${i}`, folder: "/games", state: "saved", path: "/p",
  }));
  saveHistory(jobs, storage);
  assert.equal(loadHistory(storage).length, 50);
});

test("cancel marks the live job and settles it as cancelled, not failed", async () => {
  const id = "cancel-game";
  let channel;
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback(listener) { channel = listener; return 1; },
      unregisterCallback() {},
    },
  };
  globalThis.localStorage = fakeStorage();
  const { cancelGame } = await import("../src/lib/downloads.svelte.js");
  window.__TAURI_INTERNALS__.invoke = async (command, args) => {
    if (command === "download_game") {
      return new Promise((_, reject) => {
        setTimeout(() => reject({ code: "cancelled", message: "You stopped the download.", action: "Start it again.", detail: "" }), 5);
      });
    }
    if (command === "cancel_download") { args.__cancelled = true; return true; }
    throw new Error(`unexpected ${command}`);
  };
  const { downloadGame, downloads, isActive } = await import("../src/lib/downloads.svelte.js");
  downloadGame({ id, title: "Cancelling Game", folder: "/tmp/lib" });
  const stopped = await cancelGame(id);
  assert.equal(stopped, true);
  assert.equal(downloads.get(id).cancelling, true, "button shows Cancelling… while the worker winds down");
  await new Promise((r) => setTimeout(r, 30));
  const job = downloads.get(id);
  assert.equal(job.state, "cancelled");
  assert.equal(isActive(job), false);
  const history = JSON.parse(localStorage.getItem("reka.downloadHistory"));
  assert.equal(history[0].state, "cancelled", "cancelled rows persist in history");
  delete globalThis.window;
});

test("cancelling a game with no live download is a no-op", async () => {
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async () => { throw new Error("must not be called"); } } };
  const { cancelGame } = await import("../src/lib/downloads.svelte.js");
  assert.equal(await cancelGame("not-running"), false);
});

// --- the Steam appId rides on the job (issue #15) ---------------------------

test("a job keeps its steamAppId through a finished download and in history", async () => {
  const id = "fixture-appid";
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback() { return 3; },
      unregisterCallback() {},
      async invoke() {
        return { path: "/library/Fixture", extracted: false };
      },
    },
  };
  globalThis.localStorage = fakeStorage();
  const { downloadGame, downloads, jobKey } = await import("../src/lib/downloads.svelte.js");

  await downloadGame({ id, title: "Fixture", folder: "/library", steamAppId: 1234 });

  const job = downloads.get(jobKey(id));
  // extracted: false matters. No sidecar gets written for an unextracted
  // download, so the job is the only place the appId can come from.
  assert.equal(job.steamAppId, 1234);
  assert.equal(job.extracted, false);
  const history = JSON.parse(localStorage.getItem("reka.downloadHistory"));
  const row = history.find((j) => j.id === id);
  assert.equal(row.steamAppId, 1234, "the appId survives a restart");
  downloads.delete(jobKey(id));
});

test("a job with no appId in the index stores null, not undefined", async () => {
  const id = "fixture-no-appid";
  globalThis.window = {
    __TAURI_INTERNALS__: {
      transformCallback() { return 4; },
      unregisterCallback() {},
      async invoke() { return { path: "/library/X" }; },
    },
  };
  globalThis.localStorage = fakeStorage();
  const { downloadGame, downloads } = await import("../src/lib/downloads.svelte.js");
  await downloadGame({ id, title: "X", folder: "/library" });
  assert.equal(downloads.get(id).steamAppId, null);
  const history = JSON.parse(localStorage.getItem("reka.downloadHistory"));
  assert.equal(history.find((j) => j.id === id).steamAppId, null);
  downloads.delete(id);
});

test("saveHistory and loadHistory round-trip steamAppId and reject a hostile one", () => {
  const storage = fakeStorage();
  saveHistory(
    [
      { key: "a", id: "a", title: "A", folder: "/g", state: "saved", steamAppId: 99 },
      { key: "b", id: "b", title: "B", folder: "/g", state: "saved", steamAppId: "99; DROP" },
      { key: "c", id: "c", title: "C", folder: "/g", state: "saved" },
    ],
    storage,
  );
  const loaded = loadHistory(storage);
  assert.equal(loaded[0].steamAppId, 99);
  assert.equal(loaded[1].steamAppId, null, "a non-number appId is dropped, not trusted");
  assert.equal(loaded[2].steamAppId, null, "an old row without the field reads as null");
});

test("removeSavedAt drops the saved job for a deleted folder only", () => {
  const folder = "/library/Downloads/Uninstalled";
  downloads.set("gone", { key: "gone", id: "gone", title: "Gone", state: "saved", path: folder });
  downloads.set("other", { key: "other", id: "other", title: "Other", state: "saved", path: "/library/Downloads/Other" });
  downloads.set("live", { key: "live", id: "live", title: "Live", state: "running", path: folder });

  assert.equal(removeSavedAt(folder), 1, "only the saved job for that folder goes");
  assert.equal(downloads.has("gone"), false);
  assert.equal(downloads.has("other"), true, "another game's job is untouched");
  assert.equal(downloads.has("live"), true, "a running download is never removed here");

  downloads.delete("other");
  downloads.delete("live");
  assert.equal(removeSavedAt("/never/there"), 0, "removing nothing reports 0");
});
