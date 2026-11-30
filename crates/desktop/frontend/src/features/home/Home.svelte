<script module>
  // The catalog from the last load, kept while Reka runs so returning to Home
  // shows it at once instead of loading it again. Reload and Retry refresh it.
  let cached = null;
</script>

<script>
  import GameCard from "../../lib/ui/GameCard.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import Skeleton from "../../lib/ui/Skeleton.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { requestCover, coverFor, hasCover, onCovers } from "../../lib/covers.js";
  import { rows, PAGE_SIZE } from "./rows.js";
  import { cardsOf } from "../../lib/catalogShape.js";

  let { onOpenGame, onDownloads, onSearch } = $props();

  let loading = $state(!cached);
  let error = $state(null);
  let total = $state(cached?.total ?? 0);
  let updated = $state(cached?.updated ?? "");
  let sections = $state(cached?.sections ?? []);

  let heroIndex = $state(0);
  let heroSrc = $state(null);
  let heroLogo = $state(null);

  async function load() {
    loading = true;
    error = null;
    try {
      const top = await invoke("catalog_page", { offset: 0, limit: PAGE_SIZE });
      total = top.total;
      updated = top.updated;
      const built = [{ key: "top", label: "Top games", games: cardsOf(top, "catalog_page") }];
      // Rows are independent: one failing category must not blank the page.
      for (const row of rows.filter((r) => r.category)) {
        try {
          const page = await invoke("catalog_category", {
            category: row.category,
            limit: 12,
          });
          const cards = cardsOf(page, `catalog_category:${row.category}`);
          if (cards.length) built.push({ ...row, games: cards });
        } catch (thrown) {
          // Skip the row, but log it. A silent catch here once turned a field
          // name mismatch into an empty page with no clue why.
          report(toAppError(thrown), `row:${row.key}`);
        }
      }
      sections = built;
      cached = { sections: built, total, updated };
    } catch (thrown) {
      error = report(toAppError(thrown), "catalog");
      sections = [];
    } finally {
      loading = false;
    }
  }

  // Load once per run; later visits reuse the cached catalog.
  $effect(() => {
    if (!cached) load();
  });

  let hero = $derived(sections[0]?.games?.[heroIndex] ?? null);
  let heroCount = $derived(Math.min(sections[0]?.games?.length ?? 0, 8));

  $effect(() => {
    const app = hero?.steamAppId;
    const title = hero?.title ?? "";
    if (!app && !title) {
      heroSrc = null;
      heroLogo = null;
      return;
    }
    // Steam's own composition: a logo-free backdrop plus a transparent logo.
    // The 2x hero keeps a full-width banner sharp.
    requestCover(app, "hero", title);
    requestCover(app, "logo", title);
    const read = () => {
      heroSrc = hasCover(app, "hero", title) ? coverFor(app, "hero", title) : null;
      heroLogo = hasCover(app, "logo", title) ? coverFor(app, "logo", title) : null;
    };
    read();
    return onCovers(read);
  });

  function step(delta) {
    if (heroCount === 0) return;
    heroIndex = (heroIndex + delta + heroCount) % heroCount;
  }

</script>
<div class="page">
  <header class="top">
    <h1 class="brand">Reka</h1>
    {#if updated}<p class="stamp">Updated {updated}</p>{/if}
    <span class="spacer"></span>
    <Button variant="ghost" onclick={onSearch}>Search</Button>
    <Button variant="ghost" onclick={onDownloads}>Downloads</Button>
  </header>

  {#if loading}
    <!-- The page's own shape while the catalog loads: banner, then rows. -->
    <Delayed when={loading}>
      <div class="loading" aria-label="Loading the catalog">
        <Skeleton height="22rem" radius="var(--radius-card)" />
        {#each [0, 1] as row (row)}
          <section class="block">
            <Skeleton width="9rem" height="1.1rem" radius="6px" />
            <div class="rail mt-3.5">
              {#each [0, 1, 2, 3, 4, 5] as slot (slot)}
                <div class="slot"><Skeleton ratio="16 / 9" /></div>
              {/each}
            </div>
          </section>
        {/each}
      </div>
    </Delayed>
  {:else if error}
    <ErrorNote {error} onRetry={load} retryLabel="Retry" />
  {:else if sections.length === 0}
    <section class="block">
      <p class="empty">The catalog loaded but returned no games.</p>
      <div class="mt-3.5"><Button variant="ghost" onclick={load}>Reload</Button></div>
    </section>
  {:else}
    {#if hero}
      <section class="hero">
        <div class="hero-art" class:ready={!!heroSrc}>
          {#if heroSrc}<img src={heroSrc} alt="" />{/if}
          <span class="hero-scrim" aria-hidden="true"></span>
        </div>
        <div class="hero-body">
          {#if hero.online}<span class="pill">Online</span>{/if}
          {#if heroLogo}
            <img class="hero-logo" src={heroLogo} alt={hero.title} />
          {:else}
            <h1>{hero.title}</h1>
          {/if}
          <div class="tags">
            {#each hero.categories.slice(0, 3) as c}<span class="tag">{c}</span>{/each}
            {#if hero.size}<span class="tag">{hero.size}</span>{/if}
          </div>
          <Button onclick={() => onOpenGame?.(hero)}>View game</Button>
        </div>
        <div class="hero-nav">
          <button class="round" type="button" onclick={() => step(-1)} aria-label="Previous">‹</button>
          <div class="dots">
            {#each Array(heroCount) as _, i}
              <button
                class="dot"
                class:on={i === heroIndex}
                type="button"
                onclick={() => (heroIndex = i)}
                aria-label={`Show item ${i + 1}`}
              ></button>
            {/each}
          </div>
          <button class="round" type="button" onclick={() => step(1)} aria-label="Next">›</button>
        </div>
      </section>
    {/if}

    {#each sections as section (section.key)}
      <section class="block">
        <h2>{section.label}<span class="count">{section.games.length}</span></h2>
        <div class="rail">
          {#each section.games as game (game.id)}
            <div class="slot"><GameCard {game} onOpen={onOpenGame} /></div>
          {/each}
        </div>
      </section>
    {/each}
  {/if}
</div>

<style>
  .page {
    width: 100%;
    max-width: 78rem;
    margin: 0 auto;
    padding: 0 2rem calc(2rem + var(--nav-h, 4.4rem));
  }

  .top {
    position: sticky;
    top: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.9rem 0 1rem;
    background: linear-gradient(to bottom, var(--bg) 70%, transparent);
  }

  .brand {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .spacer {
    flex: 1;
  }








  .stamp {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
    white-space: nowrap;
  }

  .block {
    margin-top: 1.9rem;
  }

  .block h2 {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin: 0 0 0.8rem;
    font-size: 0.95rem;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .count {
    padding: 0.05rem 0.4rem;
    border-radius: 999px;
    background: var(--bg-hover);
    color: var(--text-faint);
    font-size: 0.7rem;
    font-weight: 500;
  }

  .empty {
    margin: 0;
    color: var(--text-dim);
    font-size: 0.86rem;
  }
  /* Horizontal rows. Scroll-snap keeps cards aligned; no arrow chrome needed. */
  .rail {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 15.5rem;
    gap: 0.85rem;
    overflow-x: auto;
    scroll-snap-type: x proximity;
    padding-bottom: 0.5rem;
    scrollbar-width: thin;
    scrollbar-color: var(--line-strong) transparent;
  }

  .rail::-webkit-scrollbar {
    height: 7px;
  }

  .rail::-webkit-scrollbar-track {
    background: transparent;
  }

  .rail::-webkit-scrollbar-thumb {
    border-radius: 999px;
    background: var(--line-strong);
  }

  .slot {
    scroll-snap-align: start;
  }


  /* Hero: art fills the box, one gradient carries the text. */
  .hero {
    position: relative;
    display: flex;
    align-items: flex-end;
    overflow: hidden;
    min-height: 22rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .hero-art {
    position: absolute;
    inset: 0;
  }

  .hero-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .hero-scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(to right, rgba(6, 8, 12, 0.94) 0%, rgba(6, 8, 12, 0.6) 45%, transparent 78%),
      linear-gradient(to top, rgba(6, 8, 12, 0.85) 0%, transparent 55%);
  }

  /* Sits at the lower left, over the scrim, clear of the pager on the right. */
  .hero-body {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.7rem;
    max-width: 34rem;
    padding: 2rem 2rem 1.6rem;
  }

/* The game's own logo, transparent PNG. Bounded so a wide logo cannot
     push the tags and button off the bottom of the frame. */
  .hero-logo {
    display: block;
    max-width: min(22rem, 70%);
    max-height: 7.5rem;
    width: auto;
    height: auto;
    object-fit: contain;
    object-position: left bottom;
    filter: drop-shadow(0 2px 10px rgba(0, 0, 0, 0.65));
  }

  .hero-body h1 {
    margin: 0;
    font-size: 2rem;
    line-height: 1.12;
    letter-spacing: -0.025em;
    font-weight: 650;
  }

  .pill {
    padding: 0.15rem 0.5rem;
    border-radius: 999px;
    background: var(--accent-tint);
    border: 1px solid var(--accent-line);
    color: var(--accent-soft);
    font-size: 0.7rem;
    font-weight: 600;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .tag {
    padding: 0.15rem 0.5rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-dim);
    font-size: 0.72rem;
  }

  .hero-nav {
    position: absolute;
    right: 1.1rem;
    bottom: 1.1rem;
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .round {
    display: grid;
    place-items: center;
    width: 1.8rem;
    height: 1.8rem;
    border: 1px solid var(--line);
    border-radius: 50%;
    background: rgba(6, 8, 12, 0.6);
    color: var(--text-dim);
    font-size: 1rem;
    line-height: 1;
  }

  .round:hover {
    border-color: var(--accent);
    color: var(--text);
  }

  .dots {
    display: flex;
    gap: 0.3rem;
  }

  .dot {
    width: 6px;
    height: 6px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--line-strong);
    transition: width 160ms ease, background 160ms ease;
  }

  .dot.on {
    width: 16px;
    background: var(--accent);
  }

  @media (max-width: 900px) {
    .hero-body {
      padding: 1.6rem 1.2rem;
      max-width: none;
    }

    .hero-body h1 {
      font-size: 1.5rem;
    }

    .rail {
      grid-auto-columns: 13rem;
    }

    .stamp {
      display: none;
    }
  }
</style>
