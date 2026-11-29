// Shows the one installer for this computer, then fills in the version and
// size from GitHub. The download link works even if that lookup fails.
import { DOWNLOADS, RELEASES_URL, LATEST_API, detectOs, releaseInfo } from "./detect.js";

const os = detectOs({
  platform: navigator.userAgentData?.platform ?? "",
  userAgent: navigator.userAgent,
  maxTouchPoints: navigator.maxTouchPoints ?? 0,
});
document.documentElement.dataset.os = os;

const pick = DOWNLOADS[os];
if (pick) {
  const button = document.getElementById("download");
  button.href = pick.url;
  document.getElementById("download-label").textContent = pick.label;
  document.getElementById("download-detail").textContent = pick.detail;

  fetch(LATEST_API, { headers: { Accept: "application/vnd.github+json" } })
    .then((r) => (r.ok ? r.json() : null))
    .then((release) => {
      const info = releaseInfo(release, pick.file);
      if (!info) return;
      const parts = [`Version ${info.version}`, info.size, info.date && `released ${info.date}`].filter(Boolean);
      document.getElementById("version").textContent = parts.join(" · ");
    })
    .catch(() => {});
} else {
  document.getElementById("other-link").href = RELEASES_URL;
}
