// Tests for the shared error layer and onboarding validation.
// Run with: node --test tests/
// Node 22 strips types and runs .js directly, so no test framework is needed.

import test from "node:test";
import assert from "node:assert/strict";
import {
  Code,
  appError,
  isAppError,
  toAppError,
  report,
  recentErrors,
  clearErrors,
} from "../src/lib/errors.js";
import { validateStep, depChoice, describeDeps, stepsFor } from "../src/features/onboarding/steps.js";

test("every code has a default action", () => {
  for (const code of Object.values(Code)) {
    const err = appError(code, "Something failed.");
    assert.ok(err.action.length > 0, `${code} has no action`);
  }
});

test("appError keeps an explicit action", () => {
  const err = appError(Code.invalidInput, "Bad path.", "raw", "Use a real folder.");
  assert.equal(err.action, "Use a real folder.");
  assert.equal(err.detail, "raw");
});

test("detail falls back to the message", () => {
  const err = appError(Code.unknown, "Broke.");
  assert.equal(err.detail, "Broke.");
});

test("toAppError passes an AppError through unchanged", () => {
  const original = appError(Code.command, "Nope.");
  assert.equal(toAppError(original), original);
});

test("toAppError treats a string rejection as a command failure", () => {
  const err = toAppError("disk full", "Command save failed");
  assert.equal(err.code, Code.command);
  assert.match(err.message, /^Command save failed: disk full$/);
});

test("toAppError reads a structured Rust error and keeps its code", () => {
  const err = toAppError({
    code: "storage",
    message: "Index is locked.",
    action: "Restart Reka.",
    detail: "lock held by pid 42",
  });
  assert.equal(err.code, Code.storage);
  assert.equal(err.message, "Index is locked.");
  assert.equal(err.action, "Restart Reka.");
  assert.equal(err.detail, "lock held by pid 42");
});

test("an unrecognised Rust code falls back to command", () => {
  const err = toAppError({ code: "from-the-future", message: "Huh." });
  assert.equal(err.code, Code.command);
  assert.ok(err.action.length > 0);
});

test("toAppError handles an Error instance", () => {
  const err = toAppError(new Error("boom"), "startup");
  assert.equal(err.code, Code.unknown);
  assert.match(err.message, /startup: boom/);
});

test("toAppError survives null and undefined", () => {
  for (const value of [null, undefined, 0, false, {}]) {
    const err = toAppError(value);
    assert.ok(isAppError(err), `${String(value)} did not normalise`);
    assert.ok(err.message.length > 0);
    assert.ok(err.action.length > 0);
  }
});

test("report logs once and returns a shaped error", () => {
  clearErrors();
  const err = report(appError(Code.command, "Cannot read."), "library");
  assert.ok(isAppError(err));
  assert.equal(recentErrors().length, 1);
  assert.equal(recentErrors()[0].where, "library");
});

test("the log is bounded so a repeating failure cannot grow forever", () => {
  clearErrors();
  for (let i = 0; i < 80; i += 1) report(appError(Code.unknown, `fail ${i}`), "loop");
  const log = recentErrors();
  assert.equal(log.length, 50);
  assert.equal(log.at(-1).message, "fail 79");
});

test("deps step refuses an unmade choice", () => {
  const err = validateStep("deps", { deps: "", folder: "" });
  assert.equal(err.code, Code.invalidInput);
  assert.match(err.action, /Install or Skip/);
});

test("deps step accepts agree", () => {
  assert.equal(validateStep("deps", { deps: depChoice.agree, folder: "" }), null);
});

test("deps step accepts skip", () => {
  assert.equal(validateStep("deps", { deps: depChoice.skip, folder: "" }), null);
});

test("deps step refuses an unknown value", () => {
  const err = validateStep("deps", { deps: "maybe", folder: "" });
  assert.equal(err.code, Code.invalidInput);
});

test("folder step refuses an empty path", () => {
  const err = validateStep("folder", { deps: depChoice.agree, folder: "   " });
  assert.equal(err.code, Code.invalidInput);
  assert.match(err.action, /browse/i);
});

test("folder step accepts a macOS path", () => {
  assert.equal(
    validateStep("folder", { deps: depChoice.agree, folder: "/Users/me/Games/Reka" }),
    null,
  );
});

test("folder step accepts a Windows drive path", () => {
  assert.equal(
    validateStep("folder", { deps: depChoice.skip, folder: "C:\\Games\\Reka" }),
    null,
  );
});

test("review step has nothing to validate", () => {
  assert.equal(validateStep("review", { deps: "", folder: "" }), null);
});

test("describeDeps names each decision", () => {
  assert.match(describeDeps(depChoice.agree), /Install/);
  assert.match(describeDeps(depChoice.skip), /Skipped/);
  assert.match(describeDeps(""), /Not chosen/);
});

test("a rate-limited Rust error keeps its code and tells the user to wait", () => {
  const err = toAppError({ code: "rate-limited", message: "Too many image requests." });
  assert.equal(err.code, Code.rateLimited);
  assert.match(err.action, /Wait/);
});
