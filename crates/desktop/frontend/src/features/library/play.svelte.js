// Play actions for installed games. One place owns the play/scan commands so
// Library and GameDetail share behaviour and error handling.
import { invoke } from "../../lib/ipc.js";
import { report, toAppError } from "../../lib/errors.js";

/**
 * Launch an installed game. Resolves with the PlayReport on Windows; on
 * macOS the backend returns unsupported-platform, normalised to an AppError
 * the caller renders with ErrorNote. Never a fake success.
 */
export async function playGame({ folder, title }) {
  try {
    return await invoke("play_game", { folder, title });
  } catch (thrown) {
    throw report(toAppError(thrown, "play_game"), "play");
  }
}

/** Scan a folder for an OnlineFix. Null when the game has no fix. */
export async function scanGame(folder) {
  try {
    return await invoke("scan_game", { folder });
  } catch (thrown) {
    throw report(toAppError(thrown, "scan_game"), "scan");
  }
}

/** Is Steam running? False on any failure: the caller offers to start it. */
export async function steamRunning() {
  try {
    return await invoke("steam_status");
  } catch {
    return false;
  }
}

/**
 * Decide whether a Play failure should open the Start Steam dialog rather
 * than a plain error note. Pure so it is testable and so the rule lives in
 * one place: only the backend's steam-not-running code qualifies, and only
 * when it carries its message (a bare code from a corrupt payload is a
 * normal error, never a dialog).
 */
export function steamDialogFor(error) {
  if (!error || typeof error !== "object") return null;
  if (error.code !== "steam-not-running") return null;
  if (typeof error.message !== "string" || error.message.trim() === "") return null;
  return error;
}

/**
 * Start the Steam client through the OS handler. Returns whether it launched;
 * a throw is reported by the caller, never swallowed here.
 */
export async function startSteam() {
  return await invoke("start_steam");
}
