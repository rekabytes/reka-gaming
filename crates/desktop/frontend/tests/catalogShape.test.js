import test from "node:test";
import assert from "node:assert/strict";

import { cardsOf } from "../src/features/home/catalogShape.js";
import { Code } from "../src/lib/errors.js";

/** assert.throws returns nothing; capture the thrown value instead. */
function thrown(fn) {
  try {
    fn();
  } catch (err) {
    return err;
  }
  assert.fail("expected the call to throw");
}

// Regression: the homepage read `top.games` while Rust sends `cards`. The
// header rendered a correct count and the body stayed empty, with no error.

test("cardsOf reads the cards field the Rust command actually sends", () => {
  const payload = { total: 5086, cards: [{ id: "a", rank: 1 }], updated: "today" };
  assert.deepEqual(cardsOf(payload), [{ id: "a", rank: 1 }]);
});

test("an empty cards array is valid, not an error", () => {
  assert.deepEqual(cardsOf({ total: 0, cards: [], updated: "" }), []);
});

test("a payload with only `games` is rejected, not silently undefined", () => {
  const err = thrown(() => cardsOf({ total: 3, games: [] }, "catalog_page"));
  assert.equal(err.code, Code.badResponse);
  assert.match(err.detail, /catalog_page/);
});

test("null and undefined payloads produce a readable error", () => {
  for (const bad of [null, undefined, 7, "nope"]) {
    const err = thrown(() => cardsOf(bad, "catalog_search"));
    assert.equal(err.code, Code.badResponse);
    assert.ok(err.action.length > 0);
  }
});

test("a non-array cards field is rejected", () => {
  const err = thrown(() => cardsOf({ cards: {} }));
  assert.equal(err.code, Code.badResponse);
});
