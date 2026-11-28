import assert from "node:assert/strict";
import test from "node:test";
import { steamDialogFor } from "../src/features/library/play.svelte.js";

test("only the steam-not-running code opens the dialog", () => {
  const err = {
    code: "steam-not-running",
    message: "Steam is not running, but this game's online fix needs it.",
    action: "Start Steam, sign in, then press Play again.",
    detail: "x",
  };
  assert.equal(steamDialogFor(err), err);
});

test("every other failure stays a plain error note", () => {
  for (const code of ["io", "unsupported-platform", "cancelled", undefined, null]) {
    assert.equal(steamDialogFor({ code, message: "x" }), null, code);
  }
  assert.equal(steamDialogFor(null), null);
  assert.equal(steamDialogFor("steam-not-running"), null, "a bare string is not an error");
});

test("a steam-not-running code with no message is not a dialog", () => {
  // A corrupt payload must never present the dialog with an empty reason.
  assert.equal(steamDialogFor({ code: "steam-not-running", message: "  " }), null);
  assert.equal(steamDialogFor({ code: "steam-not-running" }), null);
});