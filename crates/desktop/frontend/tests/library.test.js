// The Library list and the banner's pick.
import test from "node:test";
import assert from "node:assert/strict";
import { libraryItems, featured, formatBytes } from "../src/features/library/library.js";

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

test("sizes read in MB or GB", () => {
  assert.equal(formatBytes(0), "");
  assert.equal(formatBytes(2 * 1024 ** 3), "2.0 GB");
});
