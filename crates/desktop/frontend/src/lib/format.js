// Size and title text, so the same number reads the same on every screen.
//
// Before this file, six copies of the byte rule disagreed: the Library showed
// "2.0 GB" for a game the Downloads page called "2.00 GB". One rule lives here:
// whole units below a gigabyte, one decimal from a gigabyte up.
//
// Pure functions, so node --test covers them without a Tauri bridge.

const KB = 1024;
const MB = 1024 ** 2;

/** One gibibyte, for callers comparing a size against a fixed limit. */
export const GB = 1024 ** 3;

/**
 * A byte count as short human text: "0 B", "800 KB", "500 MB", "2.0 GB".
 * Returns "" for anything that is not a real size, so a caller can skip the
 * row instead of printing a zero. `0` itself is a size and prints "0 B".
 *
 * @param {unknown} n
 * @returns {string}
 */
export function bytes(n) {
  if (typeof n !== "number" || !Number.isFinite(n) || n < 0) return "";
  if (n < KB) return `${Math.round(n)} B`;
  if (n < MB) return `${(n / KB).toFixed(0)} KB`;
  if (n < GB) return `${(n / MB).toFixed(0)} MB`;
  return `${(n / GB).toFixed(1)} GB`;
}

/**
 * Up to two letters for a card with no art yet, from the first two words.
 * "Portal 2" gives "P2", "Grand Theft Auto V" gives "GT". Words are split on
 * whitespace, so a leading space does not cost a letter.
 *
 * @param {unknown} title
 * @returns {string}
 */
export function initials(title) {
  if (typeof title !== "string") return "";
  return title
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0])
    .join("")
    .toUpperCase();
}
