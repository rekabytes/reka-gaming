// The activation gate's steps and the typed-key check.
import test from "node:test";
import assert from "node:assert/strict";
import { stage, validateKey, activationText } from "../src/lib/activation.js";

test("the gate picks the step before the tabs", () => {
  assert.equal(stage(null), "checking");
  assert.equal(stage({ locked: false }), "open");
  assert.equal(stage({ locked: true, stale: true, me: { email: "a" } }), "offline");
  assert.equal(stage({ locked: true, stale: false, me: null }), "sign-in");
  assert.equal(stage({ locked: true, stale: false, me: { email: "a" } }), "key");
  assert.equal(stage({ locked: true, stale: false, blocked: true, me: { email: "a" } }), "blocked");
  assert.equal(stage({ locked: true, banned: "This account is banned: shared", me: { email: "a" } }), "banned");
  // A ban wins over everything else, even offline.
  assert.equal(stage({ locked: true, stale: true, banned: "x", me: null }), "banned");
});

test("keys are accepted however they are typed", () => {
  for (const typed of ["REKA-7KQ2-M9XD-4HTP-W3NB", "reka 7kq2 m9xd 4htp w3nb", "7KQ2M9XD4HTPW3NB"]) {
    assert.equal(validateKey(typed), null, typed);
  }
});

test("a key that is clearly wrong is caught before it is sent", () => {
  const empty = validateKey("  ");
  assert.equal(empty.code, "invalid-input");
  assert.ok(empty.action.includes("REKA-"));
  const short = validateKey("REKA-7KQ2");
  assert.equal(short.code, "invalid-input");
  assert.ok(short.action.length > 0);
  assert.notEqual(validateKey("REKA-7KQ2-M9XD-4HTP-W3N!"), null);
});

test("the account page names the end date or says there is none", () => {
  assert.equal(activationText(null), "");
  assert.equal(activationText({ expires_at: null }), "Activated with no end date");
  assert.match(activationText({ expires_at: 1_795_996_800 }), /^Activated until .*2026/);
});
