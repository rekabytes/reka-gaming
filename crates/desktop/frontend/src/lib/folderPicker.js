// The native folder picker. Uses the dialog plugin through the same bridge as
// every other command, so no @tauri-apps JS package is needed.
//
// The plugin resolves with a path string, or null when the user cancels.
// A cancel is not an error.

import { Code, appError, toAppError, report } from "./errors.js";

/**
 * Open Finder on macOS or the folder dialog on Windows.
 * Resolves with the chosen path, or null if the user closed the dialog.
 *
 * @param {string} [startAt] Absolute path to open at.
 * @returns {Promise<string|null>}
 */
export async function pickFolder(startAt = "") {
  const bridge = typeof window !== "undefined" ? window.__TAURI_INTERNALS__ : null;
  if (!bridge || typeof bridge.invoke !== "function") {
    throw report(appError(Code.noBridge, "Not running inside Tauri."), "pickFolder");
  }

  let raw;
  try {
    raw = await bridge.invoke("plugin:dialog|open", {
      options: {
        directory: true,
        multiple: false,
        title: "Choose a library folder",
        ...(startAt ? { defaultPath: startAt } : {}),
      },
    });
  } catch (thrown) {
    throw report(toAppError(thrown, "Folder picker failed"), "pickFolder");
  }

  // Cancelling is a normal outcome, not a failure.
  if (raw === null || raw === undefined) return null;
  if (typeof raw !== "string" || raw.trim() === "") {
    throw report(
      appError(Code.badResponse, "The folder picker returned no path."),
      "pickFolder",
    );
  }
  return raw;
}
