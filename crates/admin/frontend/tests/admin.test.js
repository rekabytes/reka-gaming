// Error shaping and the create-form check.
import test from "node:test";
import assert from "node:assert/strict";
import { toError, signedOut, isSellerPath } from "../src/lib/api.js";
import { contentHash, stampAssets } from "../stamp.mjs";
import { validatePasswordChange, validateCreate, validateReason, alertText, who, expiry } from "../src/lib/format.js";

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

test("prices read and print in ringgit", async () => {
  const { rm, toSen } = await import("../src/lib/format.js");
  assert.equal(rm(2000), "RM 20");
  assert.equal(rm(2050), "RM 20.50");
  assert.equal(rm(0), "RM 0");
  assert.equal(toSen("20"), 2000);
  assert.equal(toSen("20.5"), 2050);
  assert.equal(toSen("0"), 0);
  assert.equal(toSen("-1"), null);
  assert.equal(toSen("abc"), null);
});

test("the seller forms catch mistakes before sending", async () => {
  const { validateSeller, validateTopup, validateMake } = await import("../src/lib/format.js");
  const ok = { username: "ali_store", name: "Ali", password: "a long password", price: "20", cap: "" };
  assert.equal(validateSeller(ok), null);
  assert.match(validateSeller({ ...ok, username: "a b" }).message, /username/);
  assert.match(validateSeller({ ...ok, password: "short" }).message, /password/);
  assert.equal(validateSeller({ ...ok, password: "" }, { editing: true }), null);
  assert.match(validateSeller({ ...ok, price: "twenty" }).message, /price/);
  assert.match(validateSeller({ ...ok, cap: "0" }).message, /cap/);
  assert.equal(validateTopup({ keys: "10", paid: "200" }), null);
  assert.match(validateTopup({ keys: "0", paid: "200" }).message, /1 to 1000/);
  assert.equal(validateMake({ label: "buyer", count: "1" }), null);
  assert.match(validateMake({ label: " ", count: "1" }).message, /who/);
  assert.match(validateMake({ label: "b", count: "11" }).message, /1 to 10/);
});

test("a seller's limit reads plainly", async () => {
  const { limitText } = await import("../src/lib/format.js");
  assert.equal(limitText({ free: false, balance: 3, monthly_cap: null, made_this_month: 0 }), "3 keys paid for");
  assert.equal(limitText({ free: true, balance: 0, monthly_cap: 20, made_this_month: 4 }), "4 of 20 made this month");
  assert.equal(limitText({ free: true, balance: 0, monthly_cap: null, made_this_month: 4 }), "No limit");
});

test("the admin's Sellers page is not the seller side (issue #17)", () => {
  assert.equal(isSellerPath("/sellers"), false);
  assert.equal(isSellerPath("/sellers/12"), false);
  assert.equal(isSellerPath("/keys"), false);
  assert.equal(isSellerPath("/seller"), true);
  assert.equal(isSellerPath("/seller/login"), true);
  assert.equal(isSellerPath("/seller/signed-out"), true);
});

test("each asset link gets the hash of its file, so a new build is a new URL", () => {
  const html = '<link href="/assets/app.css" /><script src="/assets/main.js"></script><img src="/assets/logo.png">';
  const out = stampAssets(html, { "app.css": "aaa111", "main.js": "bbb222" });
  assert.equal(out, '<link href="/assets/app.css?v=aaa111" /><script src="/assets/main.js?v=bbb222"></script><img src="/assets/logo.png">');
});

test("the hash changes with the content and nothing else", () => {
  assert.equal(contentHash("a"), contentHash("a"));
  assert.notEqual(contentHash("a"), contentHash("b"));
  assert.match(contentHash("a"), /^[0-9a-f]{12}$/);
});

test("a seller's new password must be long, new and typed twice the same", () => {
  const ok = { current: "from the admin", next: "my own password", again: "my own password" };
  assert.equal(validatePasswordChange(ok), null);
  assert.ok(validatePasswordChange({ ...ok, current: "" }));
  assert.ok(validatePasswordChange({ ...ok, next: "short", again: "short" }));
  assert.ok(validatePasswordChange({ ...ok, next: "x".repeat(201), again: "x".repeat(201) }));
  assert.ok(validatePasswordChange({ ...ok, next: "from the admin", again: "from the admin" }));
  assert.match(validatePasswordChange({ ...ok, again: "my own passwor" }).message, /different/);
});
