// The size and initials text every screen shares. Pure functions, so the
// numbers below are the whole contract: no bridge, no timing.
import test from "node:test";
import assert from "node:assert/strict";
import { bytes, initials, GB } from "../src/lib/format.js";

test("a gigabyte is 1024 cubed", () => {
  assert.equal(GB, 1073741824);
});

test("bytes() rounds whole units below a gigabyte", () => {
  assert.equal(bytes(0), "0 B");
  assert.equal(bytes(512), "512 B");
  assert.equal(bytes(1024), "1 KB");
  assert.equal(bytes(1536), "2 KB");
  assert.equal(bytes(80 * 1024 ** 2), "80 MB");
  assert.equal(bytes(500 * 1024 ** 2), "500 MB");
});

test("bytes() gives one decimal from a gigabyte up", () => {
  assert.equal(bytes(GB), "1.0 GB");
  assert.equal(bytes(2 * GB), "2.0 GB");
  assert.equal(bytes(GB + GB / 2), "1.5 GB");
  assert.equal(bytes(47.44 * GB), "47.4 GB");
});

test("bytes() leaves a missing size blank", () => {
  // "" is what tells a caller "no idea" apart from a real zero-byte file.
  for (const missing of [null, undefined, NaN, Infinity, -1, "500", {}]) {
    assert.equal(bytes(missing), "", `not a size: ${String(missing)}`);
  }
});

test("the same number reads the same everywhere", () => {
  // The bug this file exists for: the Library called this "2.0 GB" while the
  // Downloads page said "2.00 GB" for the identical game.
  const size = 2 * GB;
  assert.equal(bytes(size), bytes(size));
  assert.equal(bytes(size), "2.0 GB");
});

test("initials() takes the first two words", () => {
  assert.equal(initials("Portal"), "P");
  assert.equal(initials("Portal 2"), "P2");
  assert.equal(initials("Grand Theft Auto V"), "GT");
});

test("initials() ignores leading, trailing and repeated spaces", () => {
  assert.equal(initials("  Super   Mario  "), "SM");
  assert.equal(initials(""), "");
  assert.equal(initials("   "), "");
});

test("initials() keeps punctuation as it stands", () => {
  // The letter shown is the word's first character, so a title that opens with
  // a symbol or a digit falls back to that. Better than dropping the row.
  assert.equal(initials("R.E.P.O."), "R");
  assert.equal(initials("14 Days"), "1D");
  assert.equal(initials("*NIX"), "*");
});

test("initials() survives a title that is not there", () => {
  for (const missing of [null, undefined, 0, {}, []]) {
    assert.equal(initials(missing), "", `not a title: ${String(missing)}`);
  }
});
