<script>
  import GameDownload from "./GameDownload.svelte";
  import GameHero from "./GameHero.svelte";
  import GameSpecs from "./GameSpecs.svelte";
  import GameReviews from "./GameReviews.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { bytes } from "../../lib/format.js";

  let { id, libraryFolder, onDownloads, onBack } = $props();

  let detail = $state(null);
  let loading = $state(true);
  let error = $state(null);
  let downloadHeading = $state(null);

  function showDownloadOptions() {
    downloadHeading?.scrollIntoView({ block: "start" });
    downloadHeading?.focus({ preventScroll: true });
  }

  async function load() {
    loading = true;
    error = null;
    try {
      detail = await invoke("game_detail", { id });
    } catch (thrown) {
      error = report(toAppError(thrown), "game_detail");
      detail = null;
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    id;
    load();
  });

  let specs = $derived.by(() => {
    const r = detail?.requirements;
    if (!r) return [];
    return [
      ["OS", r.os],
      ["Processor", r.cpu],
      ["Memory", r.ram],
      ["Graphics", r.gpu],
      ["DirectX", r.directx],
      ["Storage", r.storage],
    ]
      .filter(([, v]) => v && v.trim())
      .map(([label, value]) => ({ label, value }));
  });

  let releaseRows = $derived.by(() => {
    if (!detail) return [];
    const rows = [];
    if (detail.size) rows.push({ label: "Download size", value: detail.size });
    if (detail.installBytes)
      rows.push({ label: "Install size", value: bytes(detail.installBytes) });
    if (detail.releasedBy) rows.push({ label: "Released by", value: detail.releasedBy });
    if (detail.updated) rows.push({ label: "Updated", value: detail.updated });
    if (detail.version) rows.push({ label: "Build", value: detail.version, mono: true });
    rows.push({ label: "Popularity", value: `#${detail.rank}` });
    return rows;
  });
</script>

<div class="page">
  <div class="mb-3 flex items-center justify-between gap-3">
    <button class="back" type="button" onclick={onBack}>
      <span aria-hidden="true">‹</span> Back to catalog
    </button>
    <div class="flex items-center gap-2">
      {#if detail && !loading}
        <Button onclick={showDownloadOptions}>Download options</Button>
      {/if}
      <Button variant="ghost" onclick={onDownloads}>Downloads</Button>
    </div>
  </div>

  {#if loading}
    <Delayed when={loading}><StatusLine tone="wait">Loading game…</StatusLine></Delayed>
  {:else if error}
    <ErrorNote {error} onRetry={load} retryLabel="Retry" />
  {:else if detail}
    <GameHero {detail} />

    <div class="cols">
      <div class="main">
        <section class="panel">
          <h2 bind:this={downloadHeading} tabindex="-1" class="scroll-mt-5">Download</h2>
          {#key detail.id}
            <GameDownload id={detail.id} title={detail.title} steamAppId={detail.steamAppId}
              downloadReady={detail.downloadReady} {libraryFolder} {onDownloads} />
          {/key}
        </section>

        {#if specs.length}
          <section class="panel">
            <h2>Minimum requirements</h2>
            <GameSpecs rows={specs} foot="As published by the source. Windows specs." />
          </section>
        {/if}

        <GameReviews reviews={detail.rating?.reviews ?? []} />
      </div>

      <aside class="side">
        <section class="panel">
          <h2>Release</h2>
          <GameSpecs rows={releaseRows} />
        </section>
      </aside>
    </div>
  {/if}
</div>

<style>
  .page {
    width: 100%;
    max-width: 72rem;
    margin: 0 auto;
    padding: 1.25rem 2rem calc(2.5rem + var(--nav-h, 4.4rem));
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    margin-bottom: 1rem;
    padding: 0.3rem 0.6rem 0.3rem 0.4rem;
    border: 1px solid transparent;
    border-radius: 8px;
    background: transparent;
    color: var(--text-dim);
    font-size: 0.82rem;
  }

  .back:hover {
    border-color: var(--line);
    color: var(--text);
  }

  .back span {
    font-size: 1.1rem;
    line-height: 1;
  }

  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 19rem;
    gap: 1.25rem;
    margin-top: 1.25rem;
    align-items: start;
  }

  .main {
    display: grid;
    gap: 1.25rem;
    min-width: 0;
  }

  .panel {
    padding: 1.2rem 1.3rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .panel h2 {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    margin: 0 0 0.8rem;
    font-size: 0.9rem;
    font-weight: 600;
  }

/* Sticky sidebar: the install panel stays in view while the specs scroll. */
  .side {
    position: sticky;
    top: 3.5rem;
    display: grid;
    gap: 1.25rem;
    min-width: 0;
  }

  @media (max-width: 900px) {
    .cols {
      grid-template-columns: minmax(0, 1fr);
    }

    .side {
      position: static;
    }
  }
</style>
