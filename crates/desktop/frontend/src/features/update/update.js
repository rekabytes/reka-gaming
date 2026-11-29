// When to check for an update, and the banner text. Pure, so it is tested.

/** Check at launch, then every 6 hours while Reka stays open. */
export const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

/** The banner line for an available update. */
export function updateText(info) {
  if (!info?.version) return "";
  return `Reka ${info.version} is ready. You have ${info.current || "an older version"}.`;
}
