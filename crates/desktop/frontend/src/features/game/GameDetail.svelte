<script>
  import GameDownload from "./GameDownload.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { requestCover, coverFor, hasCover, onCovers } from "../../lib/covers.js";

  let { id, libraryFolder, onDownloads, onBack } = $props();

  let detail = $state(null);
  let loading = $state(true);
  let error = $state(null);
  let art = $state(null);
  let logo = $state(null);
  let showAllReviews = $state(false);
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

  // Same appId as the card, but the wide asset for a full-width banner.
  $effect(() => {
    const app = detail?.steamAppId;
    const title = detail?.title ?? "";
    if (!app && !title) {
      art = null;
      logo = null;
      return;
    }
    requestCover(app, "hero", title);
    requestCover(app, "logo", title);
    const read = () => {
      if (hasCover(app, "hero", title)) art = coverFor(app, "hero", title);
      if (hasCover(app, "logo", title)) logo = coverFor(app, "logo", title);
    };
    read();
    return onCovers(read);
  });

  function bytes(n) {
    if (!n) return "";
    const gb = n / 1024 ** 3;
    return gb >= 1 ? `${gb.toFixed(1)} GB` : `${(n / 1024 ** 2).toFixed(0)} MB`;
  }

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
    ].filter(([, v]) => v && v.trim());
  });

  let reviews = $derived(detail?.rating?.reviews ?? []);
  let shownReviews = $derived(showAllReviews ? reviews : reviews.slice(0, 3));
  let withComments = $derived(reviews.filter((r) => r.comments?.trim()).length);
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
    <section class="hero">
      <div class="art" class:ready={!!art}>
        {#if art}<img src={art} alt="" />{/if}
        <span class="scrim" aria-hidden="true"></span>
      </div>
      <div class="head">
        <div class="badges">
          {#if detail.verified}<span class="pill ok">Verified</span>{/if}
          {#if detail.online}<span class="pill net">Online</span>{/if}
          {#if detail.dlc}<span class="pill dlc">Includes DLC</span>{/if}
        </div>
        {#if logo}
          <img class="logo" src={logo} alt={detail.title} />
        {:else}
          <h1>{detail.title}</h1>
        {/if}
        <div class="tags">
          {#each detail.categories as c}<span class="tag">{c}</span>{/each}
        </div>
        {#if detail.rating}
          <p class="score">
            <span class="stars" aria-hidden="true">★</span>
            {detail.rating.score.toFixed(1)}
            <span class="muted">from {detail.rating.count} ratings</span>
          </p>
        {:else}
          <p class="score muted">No ratings yet</p>
        {/if}
      </div>
    </section>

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
            <dl class="specs">
              {#each specs as [label, value] (label)}
                <div class="row"><dt>{label}</dt><dd>{value}</dd></div>
              {/each}
            </dl>
            <p class="foot">As published by the source. Windows specs.</p>
          </section>
        {/if}

        {#if reviews.length}
          <section class="panel">
            <h2>Reviews <span class="count">{reviews.length}</span></h2>
            {#if withComments === 0}
              <p class="note">Ratings only. Nobody left a written review yet.</p>
            {/if}
            <ul class="reviews">
              {#each shownReviews as r (r.username + r.createdAt)}
                <li>
                  <div class="rhead">
                    <span class="rname">{r.username}</span>
                    <span class="rscore">{r.rating}/5</span>
                  </div>
                  {#if r.comments?.trim()}<p class="rbody">{r.comments}</p>{/if}
                </li>
              {/each}
            </ul>
            {#if reviews.length > 3}
              <button class="more" type="button" onclick={() => (showAllReviews = !showAllReviews)}>
                {showAllReviews ? "Show fewer" : `Show all ${reviews.length}`}
              </button>
            {/if}
          </section>
        {/if}
      </div>

      <aside class="side">
        <section class="panel">
          <h2>Release</h2>
          <dl class="specs">
            {#if detail.size}
              <div class="row"><dt>Download size</dt><dd>{detail.size}</dd></div>
            {/if}
            {#if detail.installBytes}
              <div class="row"><dt>Install size</dt><dd>{bytes(detail.installBytes)}</dd></div>
            {/if}
            {#if detail.releasedBy}
              <div class="row"><dt>Released by</dt><dd>{detail.releasedBy}</dd></div>
            {/if}
            {#if detail.updated}
              <div class="row"><dt>Updated</dt><dd>{detail.updated}</dd></div>
            {/if}
            {#if detail.version}
              <div class="row"><dt>Build</dt><dd class="mono">{detail.version}</dd></div>
            {/if}
            <div class="row"><dt>Popularity</dt><dd>#{detail.rank}</dd></div>
          </dl>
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

  .hero {
    position: relative;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .art {
    position: relative;
    aspect-ratio: 21 / 9;
    background: linear-gradient(140deg, var(--bg-hover), var(--bg));
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 260ms ease;
  }

  .art.ready img {
    opacity: 1;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, var(--bg-raised) 2%, rgba(11, 13, 18, 0.55) 45%, transparent);
  }

  .head {
    position: relative;
    margin-top: -5.5rem;
    padding: 0 1.6rem 1.4rem;
  }

  .badges {
    display: flex;
    gap: 0.35rem;
    margin-bottom: 0.5rem;
  }

  .pill {
    padding: 0.12rem 0.5rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: rgba(11, 13, 18, 0.7);
    color: var(--text-dim);
    font-size: 0.7rem;
  }

  .pill.ok {
    border-color: var(--ok-line);
    background: var(--ok-tint);
    color: var(--ok);
  }

  .pill.net {
    border-color: var(--accent-line);
    background: var(--accent-tint);
    color: var(--accent-soft);
  }

  .pill.dlc {
    border-color: var(--dlc-line);
    background: var(--dlc-tint);
    color: var(--dlc);
  }

/* Transparent game logo over the hero backdrop, as Steam composes it. */
  .logo {
    display: block;
    max-width: min(26rem, 60%);
    max-height: 8.5rem;
    width: auto;
    height: auto;
    object-fit: contain;
    object-position: left bottom;
    filter: drop-shadow(0 2px 12px rgba(0, 0, 0, 0.7));
  }

  .head h1 {
    margin: 0;
    font-size: 2rem;
    line-height: 1.15;
    letter-spacing: -0.025em;
    font-weight: 650;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin-top: 0.6rem;
  }

  .tag {
    padding: 0.12rem 0.5rem;
    border-radius: 999px;
    background: var(--bg-hover);
    color: var(--text-dim);
    font-size: 0.72rem;
  }

  .score {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    margin: 0.7rem 0 0;
    font-size: 0.85rem;
  }

  .stars {
    color: var(--warn);
  }

  .muted {
    color: var(--text-faint);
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

  .count {
    padding: 0.05rem 0.4rem;
    border-radius: 999px;
    background: var(--bg-hover);
    color: var(--text-faint);
    font-size: 0.7rem;
    font-weight: 500;
  }

  .note {
    margin: 0 0 0.9rem;
    color: var(--text-dim);
    font-size: 0.82rem;
  }

/* Sticky sidebar: the install panel stays in view while the specs scroll. */
  .side {
    position: sticky;
    top: 3.5rem;
    display: grid;
    gap: 1.25rem;
    min-width: 0;
  }

  .specs {
    margin: 0;
  }

  .specs .row {
    display: flex;
    gap: 0.9rem;
    padding: 0.45rem 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 0.82rem;
  }

  .specs .row:last-child {
    border-bottom: 0;
  }

  .specs dt {
    flex: none;
    width: 7.5rem;
    color: var(--text-faint);
  }

  .specs dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--mono);
    font-size: 0.76rem;
  }

  .foot {
    margin: 0.7rem 0 0;
    color: var(--text-faint);
    font-size: 0.74rem;
  }

  .reviews {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }

  .reviews li {
    padding: 0.6rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .rhead {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.82rem;
  }

  .rname {
    font-weight: 550;
  }

  .rscore {
    margin-left: auto;
    color: var(--warn);
    font-size: 0.76rem;
  }

  .rbody {
    margin: 0.3rem 0 0;
    color: var(--text-dim);
    font-size: 0.82rem;
    overflow-wrap: anywhere;
  }

  .more {
    margin-top: 0.7rem;
    padding: 0.3rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: transparent;
    color: var(--text-dim);
    font-size: 0.78rem;
  }

  .more:hover {
    border-color: var(--accent);
    color: var(--text);
  }

  @media (max-width: 900px) {
    .cols {
      grid-template-columns: minmax(0, 1fr);
    }

    .side {
      position: static;
    }

    .head h1 {
      font-size: 1.6rem;
    }

    .art {
      aspect-ratio: 16 / 9;
    }
  }
</style>
