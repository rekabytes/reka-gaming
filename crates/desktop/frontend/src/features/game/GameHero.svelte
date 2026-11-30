<script>
  import { useCover } from "../../lib/covers.svelte.js";

  let { detail } = $props();

  // Same appId as the card, but the wide asset for a full-width banner.
  const art = useCover(() => ({
    appId: detail.steamAppId,
    kind: "hero",
    title: detail.title ?? "",
  }));
  const logo = useCover(() => ({
    appId: detail.steamAppId,
    kind: "logo",
    title: detail.title ?? "",
  }));
</script>

<section class="hero">
  <div class="art" class:ready={!!art.src}>
    {#if art.src}<img src={art.src} alt="" />{/if}
    <span class="scrim" aria-hidden="true"></span>
  </div>
  <div class="head">
    <div class="badges">
      {#if detail.verified}<span class="pill ok">Verified</span>{/if}
      {#if detail.online}<span class="pill net">Online</span>{/if}
      {#if detail.dlc}<span class="pill dlc">Includes DLC</span>{/if}
    </div>
    {#if logo.src}
      <img class="logo" src={logo.src} alt={detail.title} />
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

<style>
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

  @media (max-width: 900px) {
    .head h1 {
      font-size: 1.6rem;
    }

    .art {
      aspect-ratio: 16 / 9;
    }
  }
</style>
