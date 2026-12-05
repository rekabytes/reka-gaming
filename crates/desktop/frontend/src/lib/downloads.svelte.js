import { SvelteMap } from "svelte/reactivity";
import { Code, appError, report } from "./errors.js";
import { invoke } from "./ipc.js";

export const downloads = new SvelteMap();

// One download per game; the links come from the game index.
export function jobKey(id) {
  return id;
}

export function isActive(job) {
  return (
    job?.state === "connecting" ||
    job?.state === "running" ||
    job?.state === "extracting"
  );
}

// --- speed sampling -------------------------------------------------------
// Samples arrive with progress events (~4/s). Speed = bytes delta over time
// delta between the last two samples, smoothed with EMA so the readout and
// the graph do not jitter on every packet.

const SPEED_ALPHA = 0.35;
const HISTORY_LEN = 60;

export function pushSample(history, bytesWritten, now) {
  const last = history[history.length - 1];
  let speed = 0;
  if (last && now > last.t && bytesWritten >= last.bytes) {
    const instant = ((bytesWritten - last.bytes) * 1000) / (now - last.t);
    speed = last.speed > 0 ? SPEED_ALPHA * instant + (1 - SPEED_ALPHA) * last.speed : instant;
  } else if (last) {
    speed = last.speed;
  }
  const next = [...history, { t: now, bytes: bytesWritten, speed }];
  return next.length > HISTORY_LEN ? next.slice(next.length - HISTORY_LEN) : next;
}

export function formatSpeed(bytesPerSec) {
  if (!bytesPerSec || bytesPerSec < 1) return "0 MB/s";
  if (bytesPerSec < 1024 ** 2) return `${(bytesPerSec / 1024).toFixed(0)} KB/s`;
  return `${(bytesPerSec / 1024 ** 2).toFixed(1)} MB/s`;
}

export function formatEta(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "";
  const s = Math.round(seconds);
  if (s < 60) return `${s}s left`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s left`;
  return `${Math.floor(m / 60)}h ${m % 60}m left`;
}

export function etaOf(job) {
  const p = job?.progress;
  const speed = job?.speed ?? 0;
  if (!p?.totalBytes || speed < 1 || p.bytesWritten >= p.totalBytes) return "";
  return formatEta((p.totalBytes - p.bytesWritten) / speed);
}

// --- persisted history -----------------------------------------------------
// Finished jobs (saved or failed) survive app restarts in localStorage.
// Active jobs are never persisted: a half-downloaded file cannot resume.

const HISTORY_KEY = "reka.downloadHistory";
const HISTORY_MAX = 50;

export function loadHistory(storage = globalThis.localStorage) {
  try {
    const raw = storage?.getItem(HISTORY_KEY);
    if (!raw) return [];
    const list = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    return list
      .filter((j) => j && typeof j.id === "string" && typeof j.title === "string"
        && ["saved", "failed", "cancelled"].includes(j.state))
      .map((j) => ({ ...j, steamAppId: Number.isFinite(j.steamAppId) ? j.steamAppId : null }))
      .slice(0, HISTORY_MAX);
  } catch {
    return [];
  }
}

export function saveHistory(jobs, storage = globalThis.localStorage) {
  try {
    const finished = jobs
      .filter((j) => ["saved", "failed", "cancelled"].includes(j.state))
      .map((j) => ({
        key: j.key, id: j.id, title: j.title, folder: j.folder,
        steamAppId: Number.isFinite(j.steamAppId) ? j.steamAppId : null,
        state: j.state, path: j.path ?? "", extracted: j.extracted === true,
        totalBytes: j.progress?.totalBytes ?? j.totalBytes ?? 0,
        finishedAt: j.finishedAt ?? Date.now(),
        error: j.state !== "saved"
          ? { code: j.error?.code ?? "internal", message: j.error?.message ?? "Download failed.",
              action: j.error?.action ?? "", detail: "" }
          : undefined,
      }))
      .slice(0, HISTORY_MAX);
    storage?.setItem(HISTORY_KEY, JSON.stringify(finished));
  } catch {
    // Storage full or unavailable: history is a nicety, never a failure.
  }
}

// Seed the in-memory map from persisted history at module load.
for (const j of loadHistory()) {
  if (!downloads.has(j.key)) downloads.set(j.key, j);
}

// --- job lifecycle ---------------------------------------------------------

export async function downloadGame({ id, title, folder, steamAppId = null }) {
  const key = jobKey(id);
  if (isActive(downloads.get(key))) return;
  // The appId rides on the job so the Library can fetch art for a download that
  // never produced a sidecar: an archive left unpacked, or an extract that
  // failed after the bytes landed.
  const job = { key, id, title, folder, steamAppId };
  downloads.delete(key);
  downloads.set(key, { ...job, state: "connecting", history: [], speed: 0 });
  const bridge = window.__TAURI_INTERNALS__;
  let callback;
  try {
    if (typeof bridge?.transformCallback !== "function") {
      throw report(appError(Code.noBridge, "Download progress is unavailable."), "downloads");
    }
    let lastIndex = -1;
    callback = bridge.transformCallback(({ message, index }) => {
      if (!message || index <= lastIndex || !isActive(downloads.get(key))) return;
      lastIndex = index;
      const current = downloads.get(key) ?? job;
      if (message.stage === "extract") {
        downloads.set(key, {
          ...current,
          state: "extracting",
          extractProgress: message,
        });
        return;
      }
      const now = Date.now();
      const history = pushSample(current.history ?? [], message.bytesWritten, now);
      downloads.set(key, {
        ...current,
        state: "running",
        progress: message,
        history,
        speed: history[history.length - 1]?.speed ?? 0,
      });
    });
    const command = "download_game";
    const receipt = await invoke(command, {
      id, folder,
      progress: `__CHANNEL__:${callback}`,
    });
    if (typeof receipt?.path !== "string" || !receipt.path) {
      throw report(appError(Code.badResponse, "Reka received no saved path."), command);
    }
    const prior = downloads.get(key);
    downloads.set(key, {
      ...job,
      state: "saved",
      path: receipt.path,
      extracted: receipt.extracted === true,
      history: prior?.history ?? [],
      progress: prior?.progress,
      finishedAt: Date.now(),
      speed: 0,
    });
    saveHistory(Array.from(downloads.values()));
  } catch (error) {
    const prior = downloads.get(key);
    // A cancel request makes the worker fail with code `cancelled`. That is the
    // user's choice, not a fault, so it gets its own state and no Retry button.
    const state = error?.code === Code.cancelled ? "cancelled" : "failed";
    downloads.set(key, {
      ...job, state, error,
      progress: prior?.progress, finishedAt: Date.now(),
    });
    saveHistory(Array.from(downloads.values()));
  } finally {
    if (callback !== undefined) bridge.unregisterCallback(callback);
  }
}

/// Drop the saved-download job for one folder after an uninstall, so the
/// Library stops listing it and the history never offers a dead path.
/// Cancelling or retrying is never needed here: the files are gone.
export function removeSavedAt(path) {
  let removed = 0;
  for (const [key, job] of downloads) {
    if (job.state === "saved" && job.path === path) {
      downloads.delete(key);
      removed += 1;
    }
  }
  if (removed) saveHistory(Array.from(downloads.values()));
  return removed;
}

/// Ask the worker to stop a running download. Resolves true when the transfer
/// was live and got the stop signal; the job then settles into "cancelled"
/// once the command rejects. Cancelling nothing is a no-op, not an error.
export async function cancelGame(id) {
  const key = jobKey(id);
  const job = downloads.get(key);
  if (!isActive(job)) return false;
  try {
    await invoke("cancel_download", { id });
    // Optimistic marker so the button stops the spinner before the worker ends.
    downloads.set(key, { ...job, cancelling: true });
    return true;
  } catch {
    // The command is best-effort: if it fails the transfer still runs, so
    // clear the marker rather than pretending anything stopped.
    downloads.set(key, { ...job, cancelling: false });
    return false;
  }
}
