<script>
  // A catalog card. Art arrives from the rate-limited cover queue; until then a
  // neutral placeholder holds the exact space so the row never reflows.
  import { requestCover, coverFor, hasCover, onCovers } from "../covers.js";

  let { game, onOpen = null } = $props();

  let src = $state(null);
  let settled = $state(false);

  $effect(() => {
    const app = game.steamAppId;
    const title = game.title;
    if (!app && !title) {
      settled = true;
      return;
    }
    requestCover(app, "header", title);
    const read = () => {
      if (hasCover(app, "header", title)) {
        src = coverFor(app, "header", title);
        settled = true;
      }
    };
    read();
    return onCovers(read);
  });

  let initials = $derived(
    game.title
      .split(/\s+/)
      .slice(0, 2)
      .map((w) => w[0] ?? "")
      .join("")
      .toUpperCase(),
  );
</script>

<button class="card" type="button" onclick={() => onOpen?.(game)}>
  <div class="art" class:ready={!!src}>
    {#if src}
      <img {src} alt="" loading="lazy" decoding="async" />
    {:else}
      <span class="fallback" aria-hidden="true">{initials}</span>
      {#if !settled}<span class="shimmer" aria-hidden="true"></span>{/if}
    {/if}
    <span class="scrim" aria-hidden="true"></span>

    {#if game.online}
      <span class="badge">Online</span>
    {/if}

    <span class="meta">
      <span class="title">{game.title}</span>
      {#if game.size}<span class="size">{game.size}</span>{/if}
    </span>
  </div>
</button>

<style>
  .card {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  /* Fixed 16:9 box. Art loads into it, so nothing jumps. */
  .art {
    position: relative;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg-raised);
    transition:
      border-color 160ms ease,
      transform 160ms ease;
  }

  .card:hover .art,
  .card:focus-visible .art {
    border-color: var(--accent-dim);
    transform: translateY(-2px);
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .fallback {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--line-strong);
    font-size: 1.6rem;
    font-weight: 700;
    letter-spacing: 0.04em;
  }

  .shimmer {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      transparent 20%,
      var(--bg-hover) 45%,
      transparent 70%
    );
    animation: sweep 1.6s ease-in-out infinite;
  }

  @keyframes sweep {
    from {
      transform: translateX(-60%);
    }
    to {
      transform: translateX(60%);
    }
  }

  /* One gradient carries the text; no second overlay box. */
  .scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to top,
      rgba(6, 8, 12, 0.92) 0%,
      rgba(6, 8, 12, 0.55) 32%,
      transparent 62%
    );
  }

  .badge {
    position: absolute;
    top: 0.5rem;
    left: 0.5rem;
    padding: 0.1rem 0.4rem;
    border-radius: 5px;
    border: 1px solid var(--accent-line);
    background: rgba(6, 8, 12, 0.72);
    color: var(--accent-soft);
    font-size: 0.65rem;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .meta {
    position: absolute;
    right: 0.6rem;
    bottom: 0.5rem;
    left: 0.6rem;
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }

  .title {
    color: var(--text);
    font-size: 0.82rem;
    font-weight: 600;
    line-height: 1.25;
    /* Two lines max, so a long title cannot push the size out of the card. */
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .size {
    color: var(--text-faint);
    font-size: 0.68rem;
  }
</style>
