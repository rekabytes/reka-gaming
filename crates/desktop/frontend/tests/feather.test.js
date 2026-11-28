import assert from "node:assert/strict";
import test from "node:test";
import { FEATHER, hasIcon, iconBody } from "../src/lib/ui/feather.js";

test("the navbar icons all exist as Feather paths", () => {
  for (const name of ["home", "search", "folder", "user", "download"]) {
    assert.ok(hasIcon(name), `${name} missing`);
    assert.match(iconBody(name), /^<(path|circle|line|polyline|polygon)/);
  }
});

test("every icon body is balanced SVG markup, not arbitrary text", () => {
  for (const [name, body] of Object.entries(FEATHER)) {
    const opens = (body.match(/<(path|circle|line|polyline|polygon)\b/g) ?? []).length;
    const closes = (body.match(/<\/(path|circle|line|polyline|polygon)>/g) ?? []).length;
    assert.equal(opens, closes, `${name} unbalanced`);
    assert.ok(!body.includes("script"), `${name} must not carry script`);
  }
});

test("an unknown icon name renders nothing instead of throwing", () => {
  assert.equal(hasIcon("nope"), false);
  assert.equal(iconBody("nope"), "");
  assert.equal(iconBody("__proto__"), "");
  assert.equal(iconBody(undefined), "");
});