// The Library page's list: Reka downloads and detected installs, as one kind
// of item, plus the game the banner features. Pure, so node --test covers it.

import { bytes } from "../../lib/format.js";

export function sourceLabel(source) {
  if (source === "steam") return "Steam";
  if (source === "reka") return "Reka";
  return "Added";
}

/**
 * One list of games. `saved` are finished downloads (newest first), `detected`
 * are installs found on disk. A detected entry for a downloaded folder lends
 * the download its Steam appId, so its art can load.
 */
export function libraryItems(saved, detected, installedByFolder = new Map()) {
  const fromDownloads = saved.map((job) => {
    const found = installedByFolder.get(job.path);
    return {
      key: job.path,
      title: job.title,
      // The job's own appId comes from the index at download time, so it is
      // there even when no sidecar was written. The scanned record only fills
      // the gap for a job recorded before that was kept.
      appId: job.steamAppId ?? found?.steamAppId ?? null,
      source: "reka",
      folder: job.path,
      // A job with no recorded size is unknown, not a zero-byte game, so the
      // row stays blank instead of reading "0 B".
      size: job.totalBytes ? bytes(job.totalBytes) : "",
      playable: Boolean(job.extracted),
      installed: Boolean(job.extracted),
      catalogId: job.id ?? null,
      onlineFix: Boolean(found?.onlineFix),
      added: job.finishedAt ?? 0,
      play: { folder: job.path, title: job.title, source: "reka" },
    };
  });
  const fromDisk = detected.map((entry) => ({
    key: entry.folder,
    title: entry.title,
    appId: entry.steamAppId ?? null,
    source: entry.source,
    folder: entry.folder,
    size: "",
    playable: entry.source !== "steam" || Boolean(entry.launchUri),
    installed: true,
    catalogId: entry.catalogId || null,
    onlineFix: Boolean(entry.onlineFix),
    added: 0,
    play: entry,
  }));
  return [...fromDownloads, ...fromDisk];
}

/** The banner's game: the newest download that can be played, else the first playable game. */
export function featured(items) {
  return (
    items.filter((i) => i.playable && i.added).sort((a, b) => b.added - a.added)[0] ??
    items.find((i) => i.playable) ??
    null
  );
}
