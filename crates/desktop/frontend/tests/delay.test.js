// Loader timing: fast loads show nothing; a shown loader never blinks.
import test from "node:test";
import assert from "node:assert/strict";
import { nextLoader, SHOW_AFTER_MS, HOLD_MS } from "../src/lib/delay.js";

test("a load waits 300 ms before its loader appears", () => {
  assert.deepEqual(nextLoader(true, false, 0, 1000), { visible: true, wait: SHOW_AFTER_MS });
});

test("a load that ends before then never shows a loader", () => {
  // Not visible and not loading: nothing to do.
  assert.deepEqual(nextLoader(false, false, 0, 1000), { visible: false, wait: 0 });
});

test("a shown loader stays at least 500 ms", () => {
  assert.deepEqual(nextLoader(false, true, 1000, 1100), { visible: false, wait: HOLD_MS - 100 });
  assert.deepEqual(nextLoader(false, true, 1000, 2000), { visible: false, wait: 0 });
});

test("a loader that is already right needs no change", () => {
  assert.deepEqual(nextLoader(true, true, 1000, 5000), { visible: true, wait: 0 });
});
