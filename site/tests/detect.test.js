// The download page offers exactly one installer, for the visitor's OS.
import test from "node:test";
import assert from "node:assert/strict";
import { detectOs, releaseInfo, DOWNLOADS, size, downloadDetail } from "../public/detect.js";

const ua = {
  windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
  mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15",
  iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
  android: "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36",
  linux: "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
};

test("Windows and Mac each get their own installer", () => {
  assert.equal(detectOs({ userAgent: ua.windows }), "windows");
  assert.equal(detectOs({ userAgent: ua.mac }), "mac");
  // Chromium reports the platform directly; Apple Silicon Macs still say macOS.
  assert.equal(detectOs({ platform: "macOS", userAgent: ua.mac }), "mac");
  assert.equal(detectOs({ platform: "Windows", userAgent: ua.windows }), "windows");
});

test("phones, tablets and Linux get no installer", () => {
  assert.equal(detectOs({ userAgent: ua.iphone }), "other");
  assert.equal(detectOs({ userAgent: ua.android }), "other");
  assert.equal(detectOs({ userAgent: ua.linux }), "other");
  assert.equal(detectOs({ platform: "Linux", userAgent: ua.linux }), "other");
  // An iPad asking for the desktop site looks like a Mac, but has touch.
  assert.equal(detectOs({ userAgent: ua.mac, maxTouchPoints: 5 }), "other");
  assert.equal(detectOs({}), "other");
});

test("links point at the latest release's files", () => {
  assert.match(DOWNLOADS.windows.url, /releases\/latest\/download\/reka-gaming-x86_64-pc-windows-msvc-setup\.exe$/);
  assert.match(DOWNLOADS.mac.url, /releases\/latest\/download\/reka-gaming-universal-apple-darwin\.dmg$/);
});

test("version and size come from the release", () => {
  const release = {
    tag_name: "v0.1.7",
    published_at: "2026-11-29T08:59:00Z",
    assets: [{ name: DOWNLOADS.mac.file, size: 9776056 }],
  };
  assert.deepEqual(releaseInfo(release, DOWNLOADS.mac.file), { version: "0.1.7", date: "2026-11-29", size: "9.3 MB" });
  assert.equal(releaseInfo(release, DOWNLOADS.windows.file).size, "");
  assert.equal(releaseInfo(null, DOWNLOADS.mac.file), null);
  assert.equal(size(0), "");
});

test("the line under the button adds the size once the release is known", () => {
  assert.equal(downloadDetail(DOWNLOADS.windows, null), DOWNLOADS.windows.detail);
  assert.equal(downloadDetail(DOWNLOADS.mac, { size: "9.3 MB" }), `${DOWNLOADS.mac.detail} · 9.3 MB`);
  assert.equal(downloadDetail(DOWNLOADS.mac, { size: "" }), DOWNLOADS.mac.detail);
  assert.equal(downloadDetail(undefined, null), "");
});
