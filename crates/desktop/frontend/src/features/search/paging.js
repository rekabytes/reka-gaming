// Infinite-scroll paging for the Search tab. Pure logic, unit-testable;
// Search.svelte owns the DOM and the IntersectionObserver.

export const PAGE_SIZE = 10;

/** Whether another window exists after what is already loaded. */
export function hasMore(loadedCount, total) {
  if (!Number.isFinite(loadedCount) || !Number.isFinite(total)) return false;
  return loadedCount < total;
}

/**
 * Merge a freshly fetched window into the loaded list. A stale response
 * (query changed while it was in flight) must be dropped by the caller via
 * the generation counter; this merge additionally refuses duplicate ids so
 * a double-fired observer can never render a card twice.
 */
export function appendWindow(loaded, incoming) {
  if (!Array.isArray(incoming)) return loaded;
  const seen = new Set(loaded.map((g) => g.id));
  const fresh = incoming.filter((g) => g && !seen.has(g.id));
  return fresh.length ? [...loaded, ...fresh] : loaded;
}

/**
 * A generation counter guards against out-of-order responses: every new
 * query bumps it, and a response only applies if its generation is current.
 */
export function makeGeneration() {
  let n = 0;
  return {
    next() {
      n += 1;
      return n;
    },
    isCurrent(g) {
      return g === n;
    },
  };
}