import assert from "node:assert/strict";
import test from "node:test";
import { PAGE_SIZE, hasMore, appendWindow, makeGeneration } from "../src/features/search/paging.js";

test("page size is 10 and hasMore tracks loaded vs total", () => {
  assert.equal(PAGE_SIZE, 10);
  assert.equal(hasMore(0, 25), true);
  assert.equal(hasMore(10, 25), true);
  assert.equal(hasMore(25, 25), false);
  assert.equal(hasMore(30, 25), false);
});

test("hasMore refuses non-numeric input instead of looping forever", () => {
  assert.equal(hasMore(NaN, 25), false);
  assert.equal(hasMore(10, undefined), false);
});

test("appendWindow adds only unseen ids, so a double observer fire is safe", () => {
  const a = [{ id: "x" }, { id: "y" }];
  const merged = appendWindow(a, [{ id: "y" }, { id: "z" }]);
  assert.deepEqual(merged.map((g) => g.id), ["x", "y", "z"]);
  // Nothing new: same reference, no needless re-render.
  assert.equal(appendWindow(a, [{ id: "x" }]), a);
  assert.equal(appendWindow(a, null), a);
});

test("a stale generation is never current after the query changes", () => {
  const gen = makeGeneration();
  const first = gen.next();
  assert.ok(gen.isCurrent(first));
  const second = gen.next();
  assert.equal(gen.isCurrent(first), false);
  assert.ok(gen.isCurrent(second));
});