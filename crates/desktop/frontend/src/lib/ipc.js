// Tauri IPC without @tauri-apps/api. The shell injects __TAURI_INTERNALS__.invoke;
// we read it directly so no JS dependency is needed.
//
// This is the boundary. Every failure from Rust is normalised into an AppError
// here, so no feature has to parse a rejection.

import { Code, appError, toAppError, report } from "./errors.js";

/**
 * Call a Rust command. Resolves with its value, rejects with an AppError.
 *
 * @template T
 * @param {string} command
 * @param {Record<string, unknown>} [args]
 * @returns {Promise<T>}
 */
export async function invoke(command, args = {}) {
  const bridge = typeof window !== "undefined" ? window.__TAURI_INTERNALS__ : null;

  if (!bridge || typeof bridge.invoke !== "function") {
    throw report(
      appError(Code.noBridge, "Not running inside Tauri."),
      command,
    );
  }

  let raw;
  try {
    raw = await bridge.invoke(command, args);
  } catch (thrown) {
    throw report(toAppError(thrown, `Command ${command} failed`), command);
  }

  // A command that resolves with nothing is a broken contract, not a success.
  if (raw === null || raw === undefined) {
    throw report(
      appError(Code.badResponse, `Command ${command} returned no data.`),
      command,
    );
  }

  return raw;
}
