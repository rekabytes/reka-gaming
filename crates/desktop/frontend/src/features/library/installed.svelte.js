// Installed-game detection store: folder scans, manual adds and Steam
// imports. Only SvelteMap here (no $state) so node --test can import it
// directly, same rule as the downloads jobs store. Transient status
// (scanning, error, counts) is owned by the component that shows it.
import { SvelteMap } from "svelte/reactivity";
import { invoke } from "../../lib/ipc.js";
import { report, toAppError } from "../../lib/errors.js";

/** Detected installs by folder. */
export const installed = new SvelteMap();

/** Stable key: the folder path, unique per install. */
export function installKey(entry) {
  return entry.folder;
}

/**
 * Merge a scan result into the store. A "reka" record (written by our own
 * download) wins over a heuristic guess, because it carries the catalog id
 * and the real Steam appId. Malformed entries are dropped, not thrown.
 */
export function mergeScans(target, incoming) {
  for (const entry of incoming || []) {
    if (!entry || typeof entry.folder !== "string" || typeof entry.title !== "string") {
      continue;
    }
    const key = installKey(entry);
    const current = target.get(key);
    if (current && current.source === "reka" && entry.source !== "reka") continue;
    // A scan can miss what an earlier one knew: the same folder may come back
    // with no appId, or as "manual" when it is really a Reka download. Fill the
    // record's gaps instead of replacing it.
    if (current) {
      target.set(key, {
        ...entry,
        steamAppId: entry.steamAppId ?? current.steamAppId ?? null,
        catalogId: entry.catalogId || current.catalogId || "",
        launchUri: entry.launchUri ?? current.launchUri,
        source: entry.source === "reka" ? "reka" : current.source,
      });
      continue;
    }
    target.set(key, entry);
  }
  return target;
}

/** Scan library roots for installed games. Rejects with an AppError. */
export async function scanLibrary(roots) {
  try {
    const list = await invoke("scan_library", { roots: (roots || []).filter(Boolean) });
    mergeScans(installed, list);
    return list;
  } catch (thrown) {
    throw report(toAppError(thrown, "scan_library"), "scan_library");
  }
}

/** Add one folder the user picked. Resolves with the new record. */
export async function importFolder(folder, title = "") {
  try {
    const entry = await invoke("import_folder", { folder, title });
    installed.set(installKey(entry), entry);
    return entry;
  } catch (thrown) {
    throw report(toAppError(thrown, "import_folder"), "import_folder");
  }
}

/**
 * Delete one game folder from disk. On success the record leaves the store
 * so the card disappears without a rescan. Rejects with an AppError; the
 * caller shows it and keeps the card.
 */
export async function uninstallGame(folder, library = "") {
  try {
    await invoke("uninstall_game", { folder, library: library || null });
    installed.delete(folder);
    return true;
  } catch (thrown) {
    throw report(toAppError(thrown, "uninstall_game"), "uninstall_game");
  }
}

/** SteamGame payloads normalized into installed-shaped entries. */
export function steamEntry(g) {
  if (!g || typeof g.folder !== "string" || typeof g.appId !== "number") return null;
  return {
    title: g.title,
    folder: g.folder,
    catalogId: "",
    steamAppId: g.appId,
    source: "steam",
    exe: null,
    onlineFix: false,
    launchUri: g.launchUri,
    sizeBytes: g.sizeBytes,
  };
}

/** Import fully-installed Steam games into the store. */
export async function importSteam() {
  try {
    const games = await invoke("import_steam");
    const entries = [];
    for (const g of games || []) {
      const entry = steamEntry(g);
      if (!entry) continue;
      // Never downgrade a reka record to "steam".
      const current = installed.get(installKey(entry));
      if (current && current.source === "reka") continue;
      installed.set(installKey(entry), entry);
      entries.push(entry);
    }
    return entries;
  } catch (thrown) {
    throw report(toAppError(thrown, "import_steam"), "import_steam");
  }
}

/** Ask Steam to launch one of its games. URI re-validated in Rust. */
export async function playSteamGame(uri) {
  try {
    await invoke("play_steam_uri", { uri });
    return true;
  } catch (thrown) {
    throw report(toAppError(thrown, "play_steam_uri"), "play_steam_uri");
  }
}

/** True when a launch should go through Steam instead of Wine. */
export function isSteamOwned(entry) {
  return entry?.source === "steam" && typeof entry.launchUri === "string";
}
