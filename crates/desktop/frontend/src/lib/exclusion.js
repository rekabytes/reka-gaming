// The Windows Security exclusion for the library folder, shared by onboarding
// and Account.
//
// Windows shows its exclusion list only to an administrator, so Reka cannot
// look at it on every visit. It remembers the exclusion instead: the one its
// own Exclude button made, or the one a check found after the user added it in
// Windows Security. Each Exclude, Remove or Check raises one admin prompt.

import { invoke } from "./ipc.js";

export const EXCLUDED_KEY = "reka.excludedFolder";

/** Compare folders the way Windows does: no case, either slash, no trailing slash. */
export function normalizePath(path) {
  if (typeof path !== "string") return "";
  return path.trim().replaceAll("/", "\\").replace(/\\+$/, "").toLowerCase();
}

/**
 * Does the remembered exclusion cover `folder`? It does when it is the folder
 * itself or a folder above it, since Windows skips everything inside.
 */
export function covers(excluded, folder) {
  const outer = normalizePath(excluded);
  const inner = normalizePath(folder);
  if (!outer || !inner) return false;
  return inner === outer || inner.startsWith(`${outer}\\`);
}

/** The remembered exclusion, or "". */
export function loadExcluded(storage = globalThis.localStorage) {
  try {
    return storage?.getItem(EXCLUDED_KEY) ?? "";
  } catch {
    return "";
  }
}

function remember(folder, storage) {
  try {
    if (folder) storage?.setItem(EXCLUDED_KEY, folder);
    else storage?.removeItem(EXCLUDED_KEY);
  } catch {
    // Full or blocked storage: the exclusion still works, Reka just forgets it.
  }
}

/** Exclude `folder`, creating it if needed. Resolves with the folder to remember. */
export async function exclude(folder, storage = globalThis.localStorage) {
  await invoke("set_folder_exclusion", { folder, exclude: true });
  remember(folder, storage);
  return folder;
}

/** Remove the exclusion on `folder`. Resolves with "" once it is gone. */
export async function removeExclusion(folder, storage = globalThis.localStorage) {
  await invoke("set_folder_exclusion", { folder, exclude: false });
  remember("", storage);
  return "";
}

/**
 * Ask Windows whether `folder` is already excluded. Resolves with the
 * exclusion that covers it, which is remembered, or "" when there is none.
 */
export async function checkExclusion(folder, storage = globalThis.localStorage) {
  const found = await invoke("check_folder_exclusion", { folder });
  if (!found) return "";
  remember(found, storage);
  return found;
}
