<script>
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import SpeedGraph from "./SpeedGraph.svelte";
  import { formatSpeed, etaOf } from "./jobs.svelte.js";

  let { job, compact = false } = $props();

  function formatBytes(bytes) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
    return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  }

  let percent = $derived.by(() => {
    const p = job?.progress;
    if (!p?.totalBytes) return null;
    return Math.min(100, (p.bytesWritten / p.totalBytes) * 100);
  });
  let extractPercent = $derived.by(() => {
    const p = job?.extractProgress;
    if (!p?.total) return null;
    return Math.min(100, (p.done / p.total) * 100);
  });
</script>

{#if job?.state === "running"}
  {@const p = job.progress}
  <div class="live-block" class:live-fill={!compact}>
  <div class="meter" role="progressbar" aria-label="Download progress"
    aria-valuenow={percent ?? 0} aria-valuemin="0" aria-valuemax="100">
    <div class="meter-fill" class:unknown={percent === null}
      style="width: {percent ?? 30}%"></div>
  </div>
  <div class="stats">
    <span class="stat-main">
      {#if percent !== null}<span class="pct">{percent.toFixed(0)}%</span>{/if}
      {formatBytes(p.bytesWritten)}{p.totalBytes ? ` of ${formatBytes(p.totalBytes)}` : ""}
    </span>
    <span class="stat-speed">{formatSpeed(job.speed)}</span>
    {#if etaOf(job)}<span class="stat-eta">{etaOf(job)}</span>{/if}
  </div>
  {#if !compact}
    <SpeedGraph history={job.history ?? []} height="fill" />
  {/if}
  </div>
{:else if job?.state === "extracting"}
  <div class="meter extract" role="progressbar" aria-label="Extraction progress"
    aria-valuenow={extractPercent ?? 0} aria-valuemin="0" aria-valuemax="100">
    <div class="meter-fill extract-fill" class:unknown={extractPercent === null}
      style="width: {extractPercent ?? 30}%"></div>
  </div>
  <div class="stats">
    <span class="stat-main">
      {#if extractPercent !== null}<span class="pct">{extractPercent.toFixed(0)}%</span>{/if}
      Extracting files…
    </span>
    <span class="stat-speed ok-text">archive will be removed</span>
  </div>
{:else if job?.state === "connecting"}
  <StatusLine>Connecting to the download server…</StatusLine>
{:else if job?.state === "saved"}
  <StatusLine tone="good">
    {job.extracted ? "Installed to" : "Saved to"} {job.path}
  </StatusLine>
{:else if job?.state === "failed"}
  <ErrorNote error={job.error} />
{/if}

<style>
  .live-block.live-fill {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }

  .meter {
    height: 6px;
    margin-top: 0.95rem;
    border-radius: 999px;
    background: var(--line-soft);
    overflow: hidden;
  }

  .meter-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, var(--accent), var(--accent-soft));
    box-shadow: 0 0 12px var(--accent-glow);
    transition: width 300ms ease;
  }

  .meter-fill.unknown {
    animation: sweep var(--motion-sweep) ease-in-out infinite alternate;
  }

  .extract-fill {
    background: linear-gradient(90deg, var(--ok), #7ce7bb);
    box-shadow: 0 0 12px var(--ok-glow);
  }

  @keyframes sweep {
    from { margin-left: 0; }
    to { margin-left: 70%; }
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.35rem 0.9rem;
    margin-top: 0.55rem;
    font-size: 0.82rem;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }

  .stat-main { overflow-wrap: anywhere; }

  .pct {
    color: var(--text);
    font-weight: 650;
    margin-right: 0.5rem;
  }

  .stat-speed {
    color: var(--accent-soft);
    font-weight: 600;
    font-family: var(--mono);
    font-size: 0.78rem;
  }

  .ok-text { color: var(--ok); }

  .stat-eta {
    color: var(--text-faint);
    margin-left: auto;
  }
</style>
