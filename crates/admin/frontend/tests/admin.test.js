// Error shaping and the create-form check.
import test from "node:test";
import assert from "node:assert/strict";
import { toError, signedOut } from "../src/lib/api.js";
import { validateCreate, validateReason, alertText, who, expiry } from "../src/lib/format.js";

test("a server failure keeps its message and next step", () => {
  const e = toError(400, { code: "invalid_label", message: "Give the keys a label.", action: "Type one." });
  assert.deepEqual(e, { status: 400, code: "invalid_label", message: "Give the keys a label.", action: "Type one." });
});

test("an unreadable or missing reply still names a next step", () => {
  const gateway = toError(502, null);
  assert.match(gateway.message, /502/);
  assert.ok(gateway.action.length > 0);
  const offline = toError(0, null);
  assert.equal(offline.code, "offline");
  assert.ok(offline.action.includes("reka-admin"));
  assert.ok(signedOut(toError(401, {})));
});

test("the create form catches bad numbers before sending", () => {
  const ok = { label: "Discord", count: "5", days: "", devices: "3" };
  assert.equal(validateCreate(ok), null);
  assert.equal(validateCreate({ ...ok, days: "365" }), null);
  assert.match(validateCreate({ ...ok, label: "  " }).message, /label/);
  assert.match(validateCreate({ ...ok, count: "0" }).message, /Count/);
  assert.match(validateCreate({ ...ok, count: "2.5" }).message, /Count/);
  assert.match(validateCreate({ ...ok, days: "-1" }).message, /Days/);
  assert.match(validateCreate({ ...ok, devices: "51" }).message, /PCs/);
});

test("tables name the account and the end date", () => {
  assert.equal(who({ name: "Player", email: "p@example.com" }), "Player <p@example.com>");
  assert.equal(who({ email: "p@example.com" }), "p@example.com");
  assert.equal(who({}), "-");
  assert.equal(expiry({ valid_days: 30, redeemed_at: null }), "30 days after use");
  assert.equal(expiry({}), "Never");
});

test("a ban needs a short reason the user can read", () => {
  assert.equal(validateReason("Key shared with other players"), null);
  assert.match(validateReason("   ").message, /reason/);
  assert.match(validateReason("x".repeat(201)).message, /too long/);
});

test("alerts read as plain words", () => {
  assert.equal(alertText("second_pc"), "Used on a second PC");
  assert.equal(alertText("copied_session"), "Sign-in copied to another PC");
});
