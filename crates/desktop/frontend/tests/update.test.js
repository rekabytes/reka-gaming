// The update banner's text and check interval.
import test from "node:test";
import assert from "node:assert/strict";
import { CHECK_EVERY_MS, updateText } from "../src/features/update/update.js";

test("the banner names the new and the current version", () => {
  assert.equal(updateText({ version: "0.1.6", current: "0.1.5" }), "Reka 0.1.6 is ready. You have 0.1.5.");
  assert.equal(updateText(null), "");
});

test("updates are checked every six hours", () => {
  assert.equal(CHECK_EVERY_MS, 21_600_000);
});
