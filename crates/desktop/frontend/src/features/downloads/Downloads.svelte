<script>
  import Button from "../../lib/ui/Button.svelte";
  import DownloadStatus from "../../lib/DownloadStatus.svelte";
  import { downloads, downloadGame, cancelGame, isActive, formatSpeed } from "../../lib/downloads.svelte.js";

  let { onBack } = $props();
  let jobs = $derived(Array.from(downloads.values()).reverse());
  let active = $derived(jobs.filter(isActive));
  let recent = $derived(jobs.filter((job) => !isActive(job)));
  let totalSpeed = $derived(
    active.reduce((sum, j) => sum + (j.state === "running" ? (j.speed ?? 0) : 0), 0),
  );

  const stateLabel = {
    connecting: "Connecting",
    running: "Downloading",
    extracting: "Extracting",
    saved: "Complete",
    failed: "Failed",
    cancelled: "Cancelled",
  };

  function formatBytes(bytes) {
    if (!bytes) return "";
    if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
    return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  }

  function finishedLabel(job) {
    if (!job.finishedAt) return "";
    const d = new Date(job.finishedAt);
    const today = new Date();
    const sameDay = d.toDateString() === today.toDateString();
    const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return sameDay ? time : `${d.toLocaleDateString([], { month: "short", day: "numeric" })}, ${time}`;
  }
</script>

<main class="page" class:page-live={active.length > 0}>
  <header class="header">
    <div>
      <h1>Downloads</h1>
      <p class="sub">
        {#if active.length}
          {active.length} active
          {#if totalSpeed > 0}
            <span class="live-speed">· {formatSpeed(totalSpeed)}</span>
          {/if}
        {:else}
          Queue is clear
        {/if}
      </p>
    </div>
    <Button variant="ghost" onclick={onBack}>Back</Button>
  </header>

  {#if active.length}
    <section class="active-section" aria-labelledby="active-downloads">
      <h2 id="active-downloads">Active</h2>
      {#each active as job (job.key)}
        <article class="entry entry-active">
          <div class="entry-heading">
            <div class="entry-title">
              <h3>{job.title}</h3>
              <span class="chip chip-{job.state}">{stateLabel[job.state] ?? job.state}</span>
            </div>
            <Button
              variant="ghost"
              disabled={job.cancelling}
              onclick={() => cancelGame(job.id)}
            >{job.cancelling ? "Cancelling…" : "Cancel"}</Button>
          </div>
          <p class="source">{job.folder}</p>
          <DownloadStatus {job} />
        </article>
      {/each}
    </section>
  {/if}

  <section class="history-section" aria-labelledby="download-history">
    <h2 id="download-history">History</h2>
    {#if recent.length === 0}
      <div class="empty-state">
        <div class="empty-glyph" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="28" height="28" fill="none" stroke="currentColor"
            stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3v12m0 0 4-4m-4 4-4-4" />
            <path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
          </svg>
        </div>
        <p class="empty-title">No downloads yet</p>
        <p class="empty">Open a game in the catalog and press Download. Finished downloads are kept here.</p>
      </div>
    {:else}
      <div class="history-list">
        {#each recent as job (job.key)}
          <article class="history-row">
            <span class="history-dot dot-{job.state}" aria-hidden="true"></span>
            <div class="history-main">
              <div class="history-title">
                <h3>{job.title}</h3>
                <span class="chip chip-{job.state}">{stateLabel[job.state] ?? job.state}</span>
              </div>
              <p class="history-meta">
                {#if job.state === "saved"}
                  {job.extracted ? "Installed" : "Saved"}
                  {#if job.totalBytes}· {formatBytes(job.totalBytes)}{/if}
                  · <span class="history-path">{job.path}</span>
                {:else if job.state === "cancelled"}
                  You cancelled this download. Partial files were removed.
                {:else}
                  {job.error?.message ?? "Download failed."}
                {/if}
              </p>
            </div>
            <span class="history-time">{finishedLabel(job)}</span>
            {#if job.state === "failed"}
              <Button variant="ghost" onclick={() => downloadGame(job)}>Retry</Button>
            {:else if job.state === "cancelled"}
              <Button variant="ghost" onclick={() => downloadGame(job)}>Download</Button>
            {/if}
          </article>
        {/each}
      </div>
    {/if}
  </section>
</main>

<style>
  .page {
    max-width: 62rem;
    margin: 0 auto;
    padding: 1.5rem 2rem calc(2.5rem + var(--nav-h, 4.4rem));
  }

  /* While something is downloading the page becomes a column: the active
     card takes most of the viewport, history sits below the fold. */
  .page-live {
    display: flex;
    flex-direction: column;
    min-height: calc(100vh - 3rem);
  }

  .header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: 1.6rem;
  }

  h1 { margin: 0; }

  .sub {
    margin: 0.3rem 0 0;
    color: var(--text-dim);
    font-size: 0.88rem;
  }

  .live-speed {
    color: var(--accent-soft);
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
  }

  h2 {
    margin-bottom: 0.7rem;
    font-size: 0.8rem;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-faint);
  }

  .active-section {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 55vh;
  }

  .entry {
    display: flex;
    flex-direction: column;
    padding: 1.25rem 1.4rem 1.4rem;
    margin-bottom: 0.7rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: linear-gradient(180deg, var(--bg-raised), rgba(18, 21, 29, 0.5));
  }

  .entry-active {
    flex: 1;
    min-height: 0;
    border-color: var(--accent-line);
    box-shadow: 0 0 0 1px var(--accent-tint), 0 8px 28px -18px var(--accent-glow);
  }

  .entry-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .entry-title {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
  }

  h3 {
    margin: 0;
    font-size: 1rem;
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chip {
    flex: none;
    padding: 0.14rem 0.55rem;
    border-radius: 999px;
    font-size: 0.68rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    border: 1px solid var(--line);
    color: var(--text-dim);
  }

  .chip-running, .chip-connecting {
    color: var(--accent-soft);
    border-color: var(--accent-line);
    background: var(--accent-tint);
  }

  .chip-extracting {
    color: var(--warn);
    border-color: var(--warn-line);
    background: var(--warn-tint);
  }

  .chip-saved {
    color: var(--ok);
    border-color: var(--ok-line);
    background: var(--ok-tint);
  }

  .chip-failed {
    color: var(--err);
    border-color: var(--err-line);
    background: var(--err-tint);
  }

  .chip-cancelled {
    color: var(--text-dim);
    border-color: var(--line-strong);
    background: var(--bg-hover);
  }

  .source {
    margin: 0.25rem 0 0;
    font-size: 0.8rem;
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }

  .history-section { margin-top: 1.8rem; }

  .history-list {
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: linear-gradient(180deg, var(--bg-raised), rgba(18, 21, 29, 0.5));
    overflow: hidden;
  }

  .history-row {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    padding: 0.85rem 1.2rem;
  }

  .history-row + .history-row { border-top: 1px solid var(--line-soft); }

  .history-dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .dot-saved { background: var(--ok); box-shadow: 0 0 0 3px var(--ok-glow); }
  .dot-failed { background: var(--err); box-shadow: 0 0 0 3px var(--err-glow); }
  .dot-cancelled { background: var(--text-faint); }

  .history-main { flex: 1; min-width: 0; }

  .history-title {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-width: 0;
  }

  .history-meta {
    margin: 0.2rem 0 0;
    font-size: 0.8rem;
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .history-path { overflow-wrap: anywhere; }

  .history-time {
    flex: none;
    font-size: 0.78rem;
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
  }

  .empty-state {
    display: grid;
    justify-items: center;
    gap: 0.4rem;
    padding: 3rem 1rem;
    border: 1px dashed var(--line);
    border-radius: var(--radius-card);
    text-align: center;
  }

  .empty-glyph {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 16px;
    background: var(--accent-tint);
    color: var(--accent-soft);
    margin-bottom: 0.4rem;
  }

  .empty-title {
    margin: 0;
    font-weight: 650;
    color: var(--text);
  }

  .empty {
    margin: 0;
    font-size: 0.88rem;
    color: var(--text-dim);
  }
</style>
