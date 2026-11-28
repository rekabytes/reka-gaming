// One error shape for the whole frontend. Every failure becomes an AppError
// before a component sees it, so features never parse strings or guess.
//
// Two layers:
//   toAppError()  normalises anything thrown into { code, message, action, detail }
//   report()      records it once and returns it, so callers can render it
//
// A feature renders the message and the action. It does not invent its own
// error format and it does not swallow the failure.

/** Codes the UI branches on. Keep this list small and stable.
 *  The last seven mirror `Code` in crates/backend/src/error.rs, so a Rust failure
 *  keeps its classification instead of collapsing into one generic bucket. */
export const Code = {
  /** The Tauri bridge is absent, so the app is running in a plain browser. */
  noBridge: "no-bridge",
  /** A Rust command failed with no code we recognise. */
  command: "command",
  /** A command returned something we could not read. */
  badResponse: "bad-response",
  /** Anything we did not classify. */
  unknown: "unknown",
  // Mirrored from Rust.
  invalidInput: "invalid-input",
  io: "io",
  storage: "storage",
  rateLimited: "rate-limited",
  unsupportedPlatform: "unsupported-platform",
  cancelled: "cancelled",
  steamNotRunning: "steam-not-running",
  internal: "internal",
};

/** Codes that arrive from the Rust layer. */
const RUST_CODES = new Set([
  Code.invalidInput,
  Code.io,
  Code.storage,
  Code.rateLimited,
  Code.unsupportedPlatform,
  Code.cancelled,
  Code.steamNotRunning,
  Code.internal,
]);

const DEFAULT_ACTION = {
  [Code.noBridge]: "Start the app with `cargo tauri dev`.",
  [Code.command]: "Try again. If it keeps failing, restart Reka.",
  [Code.badResponse]: "Restart Reka. If it persists, the build and the shell disagree.",
  [Code.invalidInput]: "Fix the highlighted field and continue.",
  [Code.io]: "Check the folder exists and that Reka can write to it.",
  [Code.storage]: "Restart Reka. If it persists, the library index may be damaged.",
  [Code.rateLimited]: "Wait a few seconds. Reka will load the rest as the limit clears.",
  [Code.unsupportedPlatform]: "Reka ships for Windows and macOS only.",
  [Code.cancelled]: "Start the download again when you are ready.",
  [Code.steamNotRunning]: "Start Steam, sign in, then press Play again.",
  [Code.internal]: "Try again. If it keeps failing, restart Reka.",
  [Code.unknown]: "Try again.",
};

/**
 * @typedef {object} AppError
 * @property {string} code    One of Code.
 * @property {string} message What failed, in one sentence.
 * @property {string} action  What the user can do next.
 * @property {string} detail  Raw text for the log, never the only thing shown.
 */

/** Build an AppError. `action` defaults per code so no failure is a dead end. */
export function appError(code, message, detail = "", action = "") {
  return {
    code,
    message,
    action: action || DEFAULT_ACTION[code] || DEFAULT_ACTION[Code.unknown],
    detail: detail || message,
  };
}

/** True when the value already has the AppError shape. */
export function isAppError(value) {
  return (
    !!value &&
    typeof value === "object" &&
    typeof value.code === "string" &&
    typeof value.message === "string" &&
    typeof value.action === "string"
  );
}

/**
 * Normalise anything thrown into an AppError. Rust commands reject with a string
 * or a {code,message} object, the bridge rejects with an Error, and a bad payload
 * can be anything at all.
 */
export function toAppError(thrown, context = "") {
  if (isAppError(thrown)) return thrown;

  const prefix = context ? `${context}: ` : "";

  if (typeof thrown === "string") {
    return appError(Code.command, `${prefix}${thrown}`, thrown);
  }

  if (thrown && typeof thrown === "object") {
    // A structured error from our own Rust layer. Keep its code when we know it,
    // so a screen can branch on storage vs io instead of guessing from the text.
    if (typeof thrown.message === "string" && typeof thrown.code === "string") {
      return appError(
        RUST_CODES.has(thrown.code) ? thrown.code : Code.command,
        `${prefix}${thrown.message}`,
        thrown.detail || thrown.message,
        typeof thrown.action === "string" ? thrown.action : "",
      );
    }
    if (thrown instanceof Error) {
      return appError(Code.unknown, `${prefix}${thrown.message}`, thrown.stack || thrown.message);
    }
  }

  const raw = String(thrown ?? "unknown failure");
  return appError(Code.unknown, `${prefix}${raw}`, raw);
}

// Bounded so a repeating failure cannot grow without limit.
const LIMIT = 50;
const entries = [];

/** Record an error once and hand it back for rendering. */
export function report(error, where = "") {
  const normalised = isAppError(error) ? error : toAppError(error, where);
  entries.push({ at: Date.now(), where, ...normalised });
  if (entries.length > LIMIT) entries.shift();
  // The log is for diagnosis. The user sees message and action in the UI.
  console.error(`[${normalised.code}] ${where || "app"}: ${normalised.detail}`);
  return normalised;
}

/** Recent errors, newest last. For a future diagnostics view. */
export function recentErrors() {
  return entries.slice();
}

/** Test seam. Clears the log so one case cannot leak into the next. */
export function clearErrors() {
  entries.length = 0;
}
