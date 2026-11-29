// Points every download button at the one installer for this computer, then
// fills in the version and size from GitHub. The links work even if that
// lookup fails.
import { DOWNLOADS, LATEST_API, detectOs, releaseInfo, downloadDetail } from "./detect.js";

const root = document.documentElement;
root.classList.add("js");

const os = detectOs({
  platform: navigator.userAgentData?.platform ?? "",
  userAgent: navigator.userAgent,
  maxTouchPoints: navigator.maxTouchPoints ?? 0,
});
root.dataset.os = os;

const pick = DOWNLOADS[os];
if (pick) {
  for (const link of document.querySelectorAll(".js-download")) link.href = pick.url;
  for (const label of document.querySelectorAll("#download-label, .js-download-label")) {
    label.textContent = pick.label;
  }
  const detail = document.getElementById("download-detail");
  detail.textContent = downloadDetail(pick, null);

  fetch(LATEST_API, { headers: { Accept: "application/vnd.github+json" } })
    .then((r) => (r.ok ? r.json() : null))
    .then((release) => {
      const info = releaseInfo(release, pick.file);
      if (!info) return;
      detail.textContent = downloadDetail(pick, info);
      document.getElementById("version-chip").textContent = `v${info.version}`;
    })
    .catch(() => {});
}

// Show the drawn window when the screenshot is missing or fails to load. The
// image may have failed before this module ran, so check both ways.
const shot = document.getElementById("shot");
if (shot) {
  const drawn = () => shot.closest(".window")?.classList.add("no-shot");
  if (shot.complete && shot.naturalWidth === 0) drawn();
  else shot.addEventListener("error", drawn, { once: true });
}

// Copy the macOS Terminal command. A browser without clipboard access keeps
// the command visible to select by hand.
const copy = document.getElementById("copy-command");
copy?.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(document.getElementById("mac-command").textContent);
    copy.textContent = "Copied";
  } catch {
    copy.textContent = "Select and copy";
  }
  setTimeout(() => (copy.textContent = "Copy"), 2000);
});

// Fade sections in as they scroll into view. Without IntersectionObserver,
// show them all at once.
const sections = document.querySelectorAll(".reveal");
if ("IntersectionObserver" in window) {
  const seen = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        entry.target.classList.add("seen");
        seen.unobserve(entry.target);
      }
    },
    { rootMargin: "0px 0px -10% 0px" },
  );
  sections.forEach((s) => seen.observe(s));
} else {
  sections.forEach((s) => s.classList.add("seen"));
}
