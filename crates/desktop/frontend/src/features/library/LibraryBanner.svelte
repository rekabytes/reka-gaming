<script>
  // The Library's top banner: one game with its Steam hero art and logo, and
  // Play. Art comes from the shared cover queue; a skeleton holds the space
  // only if the art is slow.
  import Button from "../../lib/ui/Button.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import Skeleton from "../../lib/ui/Skeleton.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { useCover } from "../../lib/covers.svelte.js";
  import { sourceLabel } from "./library.js";

  let { item, busy = false, onPlay, onOpen = null, onUninstall = null } = $props();

  // Steam's own composition: a logo-free backdrop plus a transparent logo over it.
  const art = useCover(() => ({ appId: item.appId, kind: "hero", title: item.title }));
  const logo = useCover(() => ({ appId: item.appId, kind: "logo", title: item.title }));
</script>

<section class="banner">
  <div class="art">
    {#if art.src}
      <img src={art.src} alt="" />
    {:else if !art.settled}
      <Delayed when={!art.settled}><Skeleton fill radius="0" /></Delayed>
    {/if}
    <span class="scrim" aria-hidden="true"></span>
  </div>
  <div class="body">
    <span class="eyebrow">{item.added ? "Recently added" : "In your library"}</span>
    {#if logo.src}
      <img class="logo" src={logo.src} alt={item.title} />
    {:else}
      <h2>{item.title}</h2>
    {/if}
    <div class="tags">
      <span class="tag">{sourceLabel(item.source)}</span>
      {#if item.size}<span class="tag">{item.size}</span>{/if}
      {#if item.onlineFix}<span class="tag">Online-Fix</span>{/if}
    </div>
    <div class="actions">
      <Button onclick={onPlay} disabled={busy || !item.playable}>
        {busy ? "Starting…" : "Play"}
      </Button>
      {#if onOpen}<Button variant="ghost" onclick={onOpen}>Game page</Button>{/if}
      {#if onUninstall}
        <Button variant="ghost" onclick={onUninstall} disabled={busy} title="Delete this game's folder from this PC">
          <Icon name="trash-2" size={14} /> Uninstall
        </Button>
      {/if}
    </div>
  </div>
</section>

<style>
  .banner {
    position: relative;
    display: flex;
    align-items: flex-end;
    overflow: hidden;
    min-height: 17rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .art {
    position: absolute;
    inset: 0;
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(to right, rgba(6, 8, 12, 0.94) 0%, rgba(6, 8, 12, 0.6) 45%, transparent 78%),
      linear-gradient(to top, rgba(6, 8, 12, 0.85) 0%, transparent 55%);
  }

  .body {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.7rem;
    max-width: 32rem;
    padding: 1.8rem 2rem 1.6rem;
  }

  .eyebrow {
    color: var(--accent-soft);
    font-size: 0.72rem;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }

  .logo {
    display: block;
    max-width: min(20rem, 70%);
    max-height: 6.5rem;
    object-fit: contain;
    object-position: left bottom;
    filter: drop-shadow(0 2px 10px rgba(0, 0, 0, 0.65));
  }

  h2 {
    margin: 0;
    font-size: 1.8rem;
    line-height: 1.12;
    letter-spacing: -0.025em;
    font-weight: 650;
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

  .actions {
    display: flex;
    gap: 0.5rem;
    margin-top: 0.2rem;
  }
</style>
