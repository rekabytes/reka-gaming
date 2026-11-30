// The cover queue's two decisions that need no timing and no Tauri: which key an
// asset is stored under, and whether a request is worth making at all. Both are
// shared with useCover in covers.svelte.js, so a card and the queue can never
// disagree about what a game's art is called.
import test from "node:test";
import assert from "node:assert/strict";
import { coverKey, shouldAsk } from "../src/lib/covers.js";

test("an appId keys the asset on its own", () => {
  assert.equal(coverKey(1085660, "header", "Persona 5"), "1085660:header");
  assert.equal(coverKey(1085660, "hero", "Persona 5"), "1085660:hero");
  assert.equal(coverKey(1085660, "logo", "Persona 5"), "1085660:logo");
});

test("the title is ignored once there is an appId", () => {
  // This is why a renamed or decorated folder cannot fetch the wrong game's art:
  // the id alone decides the key.
  assert.equal(coverKey(440, "header", "Team Fortress 2"), coverKey(440, "header", "whatever"));
});

test("without an appId the trimmed lowercase title carries the key", () => {
  assert.equal(coverKey(0, "header", "  Persona 5 "), "t:persona 5:header");
  assert.equal(coverKey(null, "header", "Persona 5"), coverKey(undefined, "header", "persona 5"));
});

test("the two key kinds never collide", () => {
  // The t: prefix is what keeps these apart: a title that reads like a number
  // must never be taken for that Steam app id.
  assert.notEqual(coverKey(0, "header", "1"), coverKey(1, "header", ""));
  assert.notEqual(coverKey(0, "header", "t:0"), coverKey(0, "header", "0"));
});

test("a different kind is a different asset", () => {
  // The hero is a wide backdrop and the header a card; caching one as the other
  // is what made a full-width banner show a square image.
  const kinds = ["header", "hero", "logo"].map((kind) => coverKey(1, kind, "X"));
  assert.equal(new Set(kinds).size, 3);
});

test("there is something to ask for when an id or a title is present", () => {
  assert.equal(shouldAsk(1, "header", "Portal 2"), true);
  assert.equal(shouldAsk(0, "header", "Portal 2"), true);
  assert.equal(shouldAsk(1, "header", ""), true);
  assert.equal(shouldAsk(null, "header", "   "), false);
  assert.equal(shouldAsk(0, "header", ""), false);
  assert.equal(shouldAsk(undefined, "header", undefined), false);
});

test("an unknown kind is never asked for", () => {
  // hasCover and coverFor key on the kind, so a name the queue does not know
  // would request an asset nothing can read back, and the skeleton never settles.
  assert.equal(shouldAsk(1, "bogus", "Portal 2"), false);
  assert.equal(shouldAsk(1, "", "Portal 2"), false);
  // Kinds are matched exactly, not case-insensitively: "HERO" is a typo here.
  assert.equal(shouldAsk(1, "HERO", "Portal 2"), false);
  for (const kind of ["header", "hero", "logo"]) {
    assert.equal(shouldAsk(1, kind, "Portal 2"), true, kind);
  }
});

test("a non-string title is treated as no title", () => {
  // Items reach here straight off the wire; an object must not become "t:[object
  // object]:header" and answer for every game that has one.
  assert.equal(shouldAsk(0, "header", { name: "x" }), false);
  assert.equal(shouldAsk(0, "header", 42), false);
  assert.equal(shouldAsk(1, "header", 42), true);
});
