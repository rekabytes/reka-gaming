<script>
  // One game in the Library grid: its Steam header art, where it came from,
  // and Play. The art loads through the shared cover queue.
  import Button from "../../lib/ui/Button.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import Skeleton from "../../lib/ui/Skeleton.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { useCover } from "../../lib/covers.svelte.js";
  import { initials as initialsOf } from "../../lib/format.js";
  import { sourceLabel } from "./library.js";

  let { item, status = {}, onPlay, onOpen = null, onUninstall = null } = $props();

  const cover = useCover(() => ({
    appId: item.appId,
    kind: "header",
    title: item.title,
  }));

  let initials = $derived(initialsOf(item.title));
</script>

<article class="card">
  <div class="art">
    {#if cover.src}
      <img src={cover.src} alt="" loading="lazy" decoding="async" />
    {:else}
      <span class="fallback" aria-hidden="true">{initials}</span>
      {#if !cover.settled}<Delayed when={!cover.settled}><Skeleton fill radius="0" /></Delayed>{/if}
    {/if}
    <span class="scrim" aria-hidden="true"></span>
    <span class="title">{item.title}</span>
  </div>

  <div class="meta">
    <div class="facts">
      <Badge>{sourceLabel(item.source)}</Badge>
      {#if item.onlineFix}<Badge>Online-Fix</Badge>{/if}
      {#if item.size}<span>{item.size}</span>{/if}
      {#if !item.installed}<span>archive</span>{/if}
    </div>
    <p class="path" title={item.folder}>{item.folder}</p>
  </div>

  <div class="actions">
    {#if item.playable}
      <Button onclick={onPlay} disabled={status.busy}>{status.busy ? "Starting…" : "Play"}</Button>
    {/if}
    {#if onOpen}<Button variant="ghost" onclick={onOpen}>Game page</Button>{/if}
    {#if onUninstall}
      <Button
        variant="ghost"
        onclick={onUninstall}
        disabled={status.busy}
        title="Delete this game's folder from this PC"
      >
        <Icon name="trash-2" size={14} /> Uninstall
      </Button>
    {/if}
  </div>

  {#if status.launched || status.error}
    <div class="outcome">
      {#if status.launched}
        <StatusLine tone="good">{item.source === "steam" ? "Steam is launching it." : "Game started. Have fun."}</StatusLine>
      {:else}
        <ErrorNote error={status.error} />
      {/if}
    </div>
  {/if}
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: linear-gradient(180deg, var(--bg-raised), rgba(18, 21, 29, 0.4));
    transition: border-color 140ms ease, transform 140ms ease;
  }

  .card:hover {
    border-color: var(--line-strong);
    transform: translateY(-2px);
  }

  .art {
    position: relative;
    aspect-ratio: 460 / 215;
    overflow: hidden;
    background: var(--bg-raised);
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

  .scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, rgba(6, 8, 12, 0.9) 0%, rgba(6, 8, 12, 0.4) 35%, transparent 65%);
  }

  .title {
    position: absolute;
    right: 0.9rem;
    bottom: 0.7rem;
    left: 0.9rem;
    overflow: hidden;
    font-size: 0.95rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    padding: 0.8rem 1rem 0;
  }

  .facts {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    color: var(--text-dim);
    font-size: 0.78rem;
  }

  .path {
    margin: 0.35rem 0 0;
    overflow: hidden;
    color: var(--text-faint);
    font-size: 0.72rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
    padding: 0.8rem 1rem 1rem;
  }

  .outcome {
    padding: 0 1rem 1rem;
  }
</style>
