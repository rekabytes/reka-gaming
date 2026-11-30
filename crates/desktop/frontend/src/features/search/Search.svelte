<script>
  // Search tab. Owns the query, debounce and result grid; the catalog command
  // is the same one Home used before the split.
  import GameCard from "../../lib/ui/GameCard.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { cardsOf } from "../../lib/catalogShape.js";
  import { PAGE_SIZE, hasMore, appendWindow, makeGeneration } from "./paging.js";

  let { onOpenGame } = $props();

  let query = $state("");
  let results = $state([]);
  let searching = $state(false);
  let loadingMore = $state(false);
  let searchError = $state(null);
  let searched = $state(false);
  let matchTotal = $state(0);
  let sentinel = $state(null);

  // Every keystroke starts a new generation; in-flight windows from an old
  // query are dropped instead of appending to the wrong result list.
  const generation = makeGeneration();
  let more = $derived(hasMore(results.length, matchTotal));

  async function runSearch() {
    const q = query.trim();
    const gen = generation.next();
    searched = true;
    searchError = null;
    // No query: browse everything, ranked, same 10-per-window paging.
    searching = true;
    try {
      const page = await invoke("catalog_search", { query: q, offset: 0, limit: PAGE_SIZE });
      if (!generation.isCurrent(gen)) return;
      results = cardsOf(page, "catalog_search");
      matchTotal = page?.total ?? results.length;
    } catch (thrown) {
      if (!generation.isCurrent(gen)) return;
      searchError = report(toAppError(thrown), "search");
      results = [];
      matchTotal = 0;
    } finally {
      if (generation.isCurrent(gen)) searching = false;
    }
  }

  async function loadMore() {
    const q = query.trim();
    if (searching || loadingMore || !more) return;
    const gen = generation.next();
    loadingMore = true;
    try {
      const page = await invoke("catalog_search", {
        query: q, offset: results.length, limit: PAGE_SIZE,
      });
      if (!generation.isCurrent(gen)) return;
      results = appendWindow(results, cardsOf(page, "catalog_search"));
      matchTotal = page?.total ?? matchTotal;
    } catch (thrown) {
      if (!generation.isCurrent(gen)) return;
      searchError = report(toAppError(thrown), "search more");
    } finally {
      if (generation.isCurrent(gen)) loadingMore = false;
    }
  }

  // Load the next window when the sentinel scrolls into view. rootMargin
  // gives a head start so the user rarely sees the spinner.
  $effect(() => {
    if (!sentinel || !more) return;
    const observer = new IntersectionObserver(
      (entries) => { if (entries.some((e) => e.isIntersecting)) loadMore(); },
      { rootMargin: "600px 0px" },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  });

  // Debounced so typing does not fire a command per keystroke.
  $effect(() => {
    query;
    const t = setTimeout(runSearch, 220);
    return () => clearTimeout(t);
  });

  let browsing = $derived(query.trim().length === 0);
</script>

<div class="page">
  <header class="head">
    <h1>Search</h1>
    <div class="search">
      <span class="ico" aria-hidden="true"><Icon name="search" size={16} /></span>
      <input
        class="field"
        type="search"
        placeholder="Search {matchTotal || ''} games"
        aria-label="Search games"
        bind:value={query}
      />
      {#if query}
        <button class="clear" type="button" onclick={() => (query = "")} aria-label="Clear search">
          ×
        </button>
      {/if}
    </div>
  </header>

  {#if searching && results.length === 0}
    <Delayed when={searching}><StatusLine tone="wait">{browsing ? "Loading the catalog…" : "Searching…"}</StatusLine></Delayed>
  {:else if searchError && results.length === 0}
    <ErrorNote error={searchError} onRetry={runSearch} retryLabel="Retry" />
  {:else}
    <section class="block">
      <h2>
        {#if browsing}
          All games <span class="count">{matchTotal}</span>
        {:else}
          {matchTotal} results for "{query.trim()}"
        {/if}
      </h2>
      {#if searchError}
        <ErrorNote error={searchError} onRetry={runSearch} retryLabel="Retry" />
      {:else if results.length === 0 && !searching}
        <p class="empty">{browsing ? "The catalog returned no games." : "Nothing matched. Try a shorter title."}</p>
      {:else}
        <div class="grid">
          {#each results as game (game.id)}
            <GameCard {game} onOpen={onOpenGame} />
          {/each}
        </div>
        {#if more}
          <div class="sentinel" bind:this={sentinel}>
            {#if loadingMore}
              <Delayed when={loadingMore}><StatusLine tone="wait">Loading more…</StatusLine></Delayed>
            {:else}
              <button class="load-more" type="button" onclick={loadMore}>
                Load more ({results.length} of {matchTotal})
              </button>
            {/if}
          </div>
        {:else if results.length > 0}
          <p class="end">All {matchTotal} results shown.</p>
        {/if}
      {/if}
    </section>
  {/if}
</div>

<style>
  .page {
    width: 100%;
    max-width: 78rem;
    margin: 0 auto;
    padding: 0 2rem calc(2rem + var(--nav-h, 4.4rem));
  }

  .head {
    position: sticky;
    top: 0;
    z-index: 3;
    padding: 0.9rem 0 1rem;
    background: linear-gradient(to bottom, var(--bg) 70%, transparent);
  }

  .head h1 {
    margin: 0 0 0.8rem;
    font-size: 1.5rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .search {
    position: relative;
    max-width: 34rem;
  }

  .ico {
    position: absolute;
    top: 50%;
    left: 0.75rem;
    transform: translateY(-50%);
    color: var(--text-faint);
    pointer-events: none;
  }

  .field {
    width: 100%;
    padding: 0.6rem 2rem 0.6rem 2.2rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--bg-raised);
    color: var(--text);
    font-size: 0.88rem;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .field:hover {
    border-color: var(--line-strong);
  }

  .field:focus-visible {
    border-color: var(--accent);
    outline: none;
    box-shadow: 0 0 0 3px var(--accent-glow);
  }

  .field::placeholder {
    color: var(--text-faint);
  }

  .clear {
    position: absolute;
    top: 50%;
    right: 0.6rem;
    transform: translateY(-50%);
    width: 1.3rem;
    height: 1.3rem;
    border: 0;
    border-radius: 50%;
    background: var(--bg-hover);
    color: var(--text-dim);
    font-size: 0.85rem;
    line-height: 1;
    cursor: pointer;
  }

  .block {
    margin-top: 1.2rem;
  }

  .count {
    margin-left: 0.45rem;
    padding: 0.08rem 0.5rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-faint);
    font-size: 0.72rem;
    font-weight: 500;
    vertical-align: middle;
  }

  .block h2 {
    margin: 0 0 0.9rem;
    font-size: 1.02rem;
    font-weight: 600;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(11.5rem, 1fr));
    gap: 1rem;
  }

  .empty {
    color: var(--text-faint);
    font-size: 0.88rem;
  }

  .sentinel {
    display: flex;
    justify-content: center;
    padding: 1.2rem 0 0.4rem;
    min-height: 3rem;
  }

  .load-more {
    padding: 0.45rem 1.1rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--bg-raised);
    color: var(--text-dim);
    font-size: 0.8rem;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .load-more:hover {
    border-color: var(--line-strong);
    color: var(--text);
  }

  .end {
    margin: 1.2rem 0 0;
    text-align: center;
    color: var(--text-faint);
    font-size: 0.78rem;
  }


</style>