// Which installer to offer. Pure, so node --test covers it.

const REPO = "rekabytes/reka-gaming";
const LATEST = `https://github.com/${REPO}/releases/latest/download`;

export const DOWNLOADS = {
  windows: {
    label: "Download for Windows",
    detail: "Windows 10 and 11, 64-bit · setup .exe",
    file: "reka-gaming-x86_64-pc-windows-msvc-setup.exe",
    url: `${LATEST}/reka-gaming-x86_64-pc-windows-msvc-setup.exe`,
  },
  mac: {
    label: "Download for macOS",
    detail: "Apple Silicon and Intel Macs · .dmg",
    file: "reka-gaming-universal-apple-darwin.dmg",
    url: `${LATEST}/reka-gaming-universal-apple-darwin.dmg`,
  },
};

export const RELEASES_URL = `https://github.com/${REPO}/releases/latest`;
export const LATEST_API = `https://api.github.com/repos/${REPO}/releases/latest`;

/**
 * "windows", "mac" or "other" for this browser. `platform` is
 * navigator.userAgentData.platform when the browser has it.
 */
export function detectOs({ platform = "", userAgent = "", maxTouchPoints = 0 } = {}) {
  const p = platform.toLowerCase();
  if (p === "windows") return "windows";
  if (p === "macos") return "mac";
  if (p) return "other";
  if (/iphone|ipad|ipod|android/i.test(userAgent)) return "other";
  if (/windows nt/i.test(userAgent)) return "windows";
  // iPadOS asks for desktop sites with a Mac user agent; touch gives it away.
  if (/macintosh|mac os x/i.test(userAgent)) return maxTouchPoints > 1 ? "other" : "mac";
  return "other";
}

/** "1.2 MB"-style size, or "" when unknown. */
export function size(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "";
  return bytes >= 1024 ** 2 ? `${(bytes / 1024 ** 2).toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`;
}

/** Version and size for one file from the GitHub latest-release reply. */
export function releaseInfo(release, file) {
  if (!release || typeof release.tag_name !== "string") return null;
  const asset = (release.assets || []).find((a) => a.name === file);
  return {
    version: release.tag_name.replace(/^v/, ""),
    date: typeof release.published_at === "string" ? release.published_at.slice(0, 10) : "",
    size: size(asset?.size),
  };
}

/** The line under the download button: what the file is, plus its size once known. */
export function downloadDetail(pick, info) {
  if (!pick) return "";
  return [pick.detail, info?.size].filter(Boolean).join(" · ");
}
