<script>
  // The Library's uninstall confirmation. Deleting a game folder is the one
  // destructive action in the app, so the dialog wears the danger colour from
  // the first pixel: a red hairline across the top, a trash glyph, a red
  // confirm button. It states what goes (folder, size), what stays (the
  // catalog entry), and asks before doing anything. Same scrim rules as the
  // Steam dialog: Escape or a backdrop click cancels, never confirms.
  import Button from "../../lib/ui/Button.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";

  let { item, busy = false, error = null, onConfirm, onClose } = $props();

  function onKeydown(event) {
    if (event.key === "Escape") onClose?.();
  }

  function onScrimClick(event) {
    if (event.target === event.currentTarget) onClose?.();
  }
</script>

<div class="scrim" role="presentation" onclick={onScrimClick} onkeydown={onKeydown}>
  <div
    class="panel"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="uninstall-dialog-title"
    tabindex="-1"
  >
    <span class="bar" aria-hidden="true"></span>

    <header>
      <span class="glyph" aria-hidden="true"><Icon name="trash-2" size={20} /></span>
      <div>
        <h2 id="uninstall-dialog-title">{item.title}</h2>
        <p class="ask">Uninstall this game?</p>
      </div>
    </header>

    <p class="body">
      Reka deletes the folder and every file in it from this PC.
    </p>

    <dl class="facts">
      <div class="fact">
        <dt>Folder</dt>
        <dd title={item.folder}>{item.folder}</dd>
      </div>
      {#if item.size}
        <div class="fact">
          <dt>Size</dt>
          <dd>{item.size}</dd>
        </div>
      {/if}
    </dl>

    <p class="keep">
      <Icon name="download" size={13} />
      The catalog entry stays, so you can download it again any time.
    </p>

    {#if error}
      <div class="bad"><ErrorNote {error} /></div>
    {/if}

    <div class="actions">
      <Button variant="ghost" onclick={() => onClose?.()} disabled={busy}>Keep it</Button>
      <Button variant="danger" onclick={() => onConfirm?.()} disabled={busy}>
        {busy ? "Deleting…" : "Uninstall"}
      </Button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    padding: 1.5rem;
    background: rgba(4, 6, 10, 0.66);
    backdrop-filter: blur(4px);
    animation: uninstall-fade 160ms ease-out;
  }

  .panel {
    position: relative;
    overflow: hidden;
    width: min(32rem, 100%);
    padding: 1.7rem 1.8rem 1.5rem;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
    animation: uninstall-pop 160ms ease-out;
  }

  .bar {
    position: absolute;
    inset: 0 0 auto 0;
    height: 3px;
    background: linear-gradient(90deg, var(--err) 0%, var(--err-glow) 70%, transparent 100%);
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.9rem;
  }

  .glyph {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: 2.6rem;
    height: 2.6rem;
    border: 1px solid var(--err-line);
    border-radius: 50%;
    color: var(--err);
    background: var(--err-tint);
  }

  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 1.2rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ask {
    margin: 0.1rem 0 0;
    color: var(--err);
    font-size: 0.8rem;
    font-weight: 600;
  }

  .body {
    margin: 1.1rem 0 0;
    color: var(--text-dim);
    font-size: 0.88rem;
  }

  .facts {
    display: grid;
    gap: 0.55rem;
    margin: 1rem 0 0;
    padding: 0.85rem 1rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .fact {
    display: grid;
    grid-template-columns: 3.6rem minmax(0, 1fr);
    gap: 0.8rem;
    align-items: baseline;
  }

  .fact dt {
    color: var(--text-faint);
    font-size: 0.72rem;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .fact dd {
    margin: 0;
    overflow: hidden;
    color: var(--text-dim);
    font-family: var(--mono);
    font-size: 0.76rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .keep {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    margin: 0.9rem 0 0;
    color: var(--text-faint);
    font-size: 0.78rem;
  }

  .bad {
    margin-top: 1rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.7rem;
    margin-top: 1.6rem;
  }

  @keyframes uninstall-fade {
    from {
      opacity: 0;
    }
  }

  @keyframes uninstall-pop {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.98);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .scrim,
    .panel {
      animation: none;
    }
  }
</style>
