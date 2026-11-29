// When a loader should appear and disappear. Pure, so node --test covers it;
// `delayed.svelte.js` wires it to runes.
//
// A load that finishes within SHOW_AFTER_MS shows no loader at all. Once a
// loader is on screen it stays at least HOLD_MS, so it never blinks.

export const SHOW_AFTER_MS = 300;
export const HOLD_MS = 500;

/**
 * What to do next for one loader.
 * @param {boolean} loading  whether the work is still running
 * @param {boolean} visible  whether the loader is on screen now
 * @param {number} shownAt   when it appeared (ms), when visible
 * @param {number} now       the current time (ms)
 * @returns {{ visible: boolean, wait: number }} the state to switch to after `wait` ms,
 *   or the same state with wait 0 when nothing changes.
 */
export function nextLoader(loading, visible, shownAt, now, after = SHOW_AFTER_MS, hold = HOLD_MS) {
  if (loading && !visible) return { visible: true, wait: after };
  if (!loading && visible) return { visible: false, wait: Math.max(0, hold - (now - shownAt)) };
  return { visible, wait: 0 };
}
