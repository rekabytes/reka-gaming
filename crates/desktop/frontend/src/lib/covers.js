// Cover art queue, keyed on Steam appId.
//
// Previously keyed on our popularity rank via Ascendara's ?place=N. That
// endpoint is ordered by something other than `weight`, so it served the WRONG
// game's artwork (Elden Ring showed GTA V). appId is unambiguous.
//
// Steam's CDN is not throttled like Ascendara's image endpoint, but the queue
// still bounds concurrency so a page of cards cannot open 30 sockets at once.

import { invoke } from "./ipc.js";
import { toAppError, Code } from "./errors.js";

/** "appId:kind" -> data URL, or null when Steam has no asset. */
const done = new Map();
let queue = [];
let running = 0;
let pausedUntil = 0;

const MAX_CONCURRENT = 4;
const PAUSE_MS = 15_000;
const listeners = new Set();

const KINDS = new Set(["header", "hero", "logo"]);

/**
 * The queue's entry for one asset. appId is unambiguous; a title key is the
 * fallback for index entries with no appId (the backend resolves it via official
 * Steam search). Exported because getting this wrong shows another game's art,
 * which this queue has done before.
 */
export function coverKey(appId, kind, title) {
  return appId ? `${appId}:${kind}` : `t:${String(title).trim().toLowerCase()}:${kind}`;
}

function notify() {
  for (const fn of listeners) fn();
}

export function onCovers(fn) {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export function coverFor(appId, kind = "header", title = "") {
  return done.get(coverKey(appId, kind, title));
}

export function hasCover(appId, kind = "header", title = "") {
  return done.has(coverKey(appId, kind, title));
}

/**
 * True when there is anything worth asking for: an id or a title, and a kind the
 * queue knows. The single owner of that rule, so covers.svelte.js can fall back
 * at the right moment without repeating it and drifting. A wrong kind answers
 * false rather than queueing a request that could never be read back.
 */
export function shouldAsk(appId, kind, title) {
  const name = typeof title === "string" ? title.trim() : "";
  return Boolean((appId || name) && KINDS.has(kind));
}

/** Ask for a game's art by appId, or by title when the index has no appId. */
export function requestCover(appId, kind = "header", title = "") {
  const name = typeof title === "string" ? title.trim() : "";
  if (!shouldAsk(appId, kind, name)) return;
  const k = coverKey(appId, kind, name);
  if (done.has(k) || queue.some((job) => job.k === k)) return;
  queue.push({ k, appId: appId || 0, kind, title: name });
  drain();
}

async function drain() {
  if (running >= MAX_CONCURRENT) return;
  if (Date.now() < pausedUntil) {
    setTimeout(drain, pausedUntil - Date.now());
    return;
  }
  const job = queue.shift();
  if (!job) return;

  running += 1;
  try {
    const url = await invoke("catalog_cover", {
      appId: job.appId,
      title: job.title || null,
      kind: job.kind,
    });
    done.set(job.k, url ?? null);
  } catch (thrown) {
    const err = toAppError(thrown);
    // A missing asset is normal. Only throttling should stop the queue.
    done.set(job.k, null);
    if (err.code === Code.rateLimited) {
      pausedUntil = Date.now() + PAUSE_MS;
      queue.length = 0;
    }
  } finally {
    running -= 1;
    notify();
    setTimeout(drain, 60);
  }
}
