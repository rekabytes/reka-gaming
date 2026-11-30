import { test } from "node:test";
import assert from "node:assert/strict";
import {
  EXCLUDED_KEY,
  normalizePath,
  covers,
  loadExcluded,
  exclude,
  checkExclusion,
} from "../src/lib/exclusion.js";
import { stepsFor, describeExclusion } from "../src/features/onboarding/steps.js";

function memoryStorage(initial = {}) {
  const data = new Map(Object.entries(initial));
  return {
    getItem: (k) => (data.has(k) ? data.get(k) : null),
    setItem: (k, v) => data.set(k, String(v)),
    removeItem: (k) => data.delete(k),
    data,
  };
}

test("paths compare the way Windows compares them", () => {
  assert.equal(normalizePath("D:\\Games\\"), normalizePath("d:/games"));
  assert.notEqual(normalizePath("D:\\Games"), normalizePath("D:\\Games2"));
  assert.equal(normalizePath(null), "");
});

test("an exclusion covers its own folder and everything inside it", () => {
  assert.equal(covers("D:\\Games", "d:\\games\\"), true);
  assert.equal(covers("D:\\", "D:\\Games\\Reka"), true);
  assert.equal(covers("C:\\Users\\me\\Games", "C:\\Users\\me\\Games\\Reka"), true);
});

test("a sibling, a child or nothing does not cover the folder", () => {
  assert.equal(covers("D:\\Games", "D:\\Games2"), false);
  assert.equal(covers("D:\\Games\\Steam", "D:\\Games"), false);
  assert.equal(covers("", "D:\\Games"), false);
  assert.equal(covers("D:\\Games", ""), false);
});

test("the remembered exclusion survives blocked storage", () => {
  assert.equal(loadExcluded(memoryStorage({ [EXCLUDED_KEY]: "D:\\Games" })), "D:\\Games");
  assert.equal(loadExcluded(memoryStorage()), "");
  const blocked = {
    getItem() {
      throw new Error("blocked");
    },
  };
  assert.equal(loadExcluded(blocked), "");
});

test("a failed exclude or check remembers nothing", async () => {
  // No Tauri bridge in node, so invoke rejects like a declined prompt would.
  const storage = memoryStorage();
  await assert.rejects(exclude("D:\\Games", storage));
  await assert.rejects(checkExclusion("D:\\Games", storage));
  assert.equal(storage.data.size, 0);
});

test("only Windows shows the antivirus step, right after the folder", () => {
  assert.deepEqual(
    stepsFor("windows").map((s) => s.key),
    ["deps", "folder", "antivirus", "review"],
  );
  assert.deepEqual(stepsFor("macos").map((s) => s.key), ["deps", "folder", "review"]);
  assert.deepEqual(stepsFor(undefined).map((s) => s.key), ["deps", "folder", "review"]);
});

test("the review names the exclusion only when it covers the chosen folder", () => {
  assert.equal(describeExclusion("", "D:\\Games"), "Not excluded");
  assert.match(describeExclusion("D:\\", "D:\\Games"), /Excluded \(D:\\\)/);
  assert.equal(describeExclusion("C:\\Old", "D:\\Games"), "Not excluded");
});
