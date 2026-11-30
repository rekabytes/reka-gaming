// The Library list and the banner's pick.
import test from "node:test";
import assert from "node:assert/strict";
import { libraryItems, featured } from "../src/features/library/library.js";

const saved = [
  { path: "/g/Old", title: "Old", totalBytes: 2 * 1024 ** 3, extracted: true, id: "old", finishedAt: 100 },
  { path: "/g/New", title: "New", totalBytes: 500 * 1024 ** 2, extracted: true, id: "new", finishedAt: 200 },
  { path: "/g/Zip", title: "Zip", extracted: false, id: "zip", finishedAt: 300 },
];
const detected = [
  { folder: "/s/Hades", title: "Hades", source: "steam", steamAppId: 1145360, launchUri: "steam://run/1145360" },
  { folder: "/s/NoUri", title: "No Uri", source: "steam", steamAppId: 1 },
  { folder: "/g/Found", title: "Found", source: "folder", catalogId: "found" },
];

test("downloads and detected games become one list", () => {
  const byFolder = new Map([["/g/New", { steamAppId: 42, onlineFix: true }]]);
  const items = libraryItems(saved, detected, byFolder);
  assert.equal(items.length, 6);
  const fresh = items.find((i) => i.key === "/g/New");
  assert.equal(fresh.appId, 42, "a download borrows the appId of its detected folder");
  assert.equal(fresh.onlineFix, true);
  assert.equal(fresh.size, "500 MB");
  assert.equal(items.find((i) => i.key === "/g/Zip").playable, false, "an unextracted archive cannot play");
  assert.equal(items.find((i) => i.key === "/s/NoUri").playable, false, "a Steam game without a launch link cannot play");
  assert.equal(items.find((i) => i.key === "/s/Hades").play.launchUri, "steam://run/1145360");
});

test("the banner shows the newest playable download", () => {
  const items = libraryItems(saved, detected);
  assert.equal(featured(items).title, "New", "Zip is newer but cannot play");
  assert.equal(featured(libraryItems([], detected)).title, "Hades");
  assert.equal(featured([]), null);
});

test("a listed game carries its size, and none when the job has no size", () => {
  // The formatter itself is tested in format.test.js. What this page owns is
  // the choice to leave an unknown size blank rather than print "0 B".
  const items = libraryItems([{ path: "/g/Z", title: "Z", id: "z", totalBytes: 2 * 1024 ** 3 }], [], new Map());
  assert.equal(items[0].size, "2.0 GB");
  const unknown = libraryItems([{ path: "/g/U", title: "U", id: "u" }], [], new Map());
  assert.equal(unknown[0].size, "");
});

// --- where a download's appId comes from (issue #15) ------------------------

test("a job's own appId wins over a scanned record's", () => {
  const jobs = [{ path: "/g/A", title: "A", id: "a", extracted: true, steamAppId: 111 }];
  const byFolder = new Map([["/g/A", { steamAppId: 222 }]]);
  const items = libraryItems(jobs, [], byFolder);
  assert.equal(items[0].appId, 111, "the job knew the id at download time");
});

test("an unextracted download still gets art from its job", () => {
  // No sidecar is written unless extraction succeeds, so the scan finds
  // nothing for this folder. The job alone has to answer.
  const jobs = [{ path: "/g/Zip", title: "Zip", id: "zip", extracted: false, steamAppId: 333 }];
  const items = libraryItems(jobs, [], new Map());
  assert.equal(items[0].appId, 333);
});

test("a job stored before the appId existed still borrows from the scan", () => {
  const jobs = [{ path: "/g/Old", title: "Old", id: "old", extracted: true }];
  const byFolder = new Map([["/g/Old", { steamAppId: 444 }]]);
  const items = libraryItems(jobs, [], byFolder);
  assert.equal(items[0].appId, 444);
});

test("with no appId anywhere the item reports none", () => {
  const jobs = [{ path: "/g/None", title: "None", id: "none", extracted: true, steamAppId: null }];
  const items = libraryItems(jobs, [], new Map());
  assert.equal(items[0].appId, null);
});
