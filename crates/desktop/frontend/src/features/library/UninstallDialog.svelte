<script>
  // The Library's uninstall confirmation. Deleting a game folder is the one
  // destructive action in the app, so it asks first and says exactly what
  // goes: the whole folder on disk. Same scrim pattern as the Steam dialog:
  // Escape or a backdrop click cancels, never confirms.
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
    <span class="glyph" aria-hidden="true"><Icon name="trash-2" size={22} /></span>
    <h2 id="uninstall-dialog-title">Uninstall {item.title}?</h2>
    <p class="body">
      Reka deletes the whole folder and every file in it from this PC. The game
      stays in the catalog, so you can download it again later.
    </p>
    <p class="path" title={item.folder}>{item.folder}</p>

    {#if error}
      <div class="bad"><ErrorNote {error} /></div>
    {/if}

    <div class="actions">
      <Button variant="ghost" onclick={() => onClose?.()} disabled={busy}>Keep it</Button>
      <Button onclick={() => onConfirm?.()} disabled={busy}>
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
  }

  .panel {
    width: min(30rem, 100%);
    padding: 1.6rem 1.7rem 1.4rem;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
  }

  .glyph {
    display: inline-grid;
    place-items: center;
    width: 2.4rem;
    height: 2.4rem;
    margin-bottom: 0.9rem;
    border-radius: 50%;
    color: var(--err);
    background: var(--err-tint);
  }

  h2 {
    margin: 0;
    font-size: 1.15rem;
    font-weight: 650;
  }

  .body {
    margin: 0.6rem 0 0;
    color: var(--text-dim);
    font-size: 0.88rem;
  }

  .path {
    margin: 0.6rem 0 0;
    padding: 0.4rem 0.6rem;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    color: var(--text-faint);
    font-family: ui-monospace, monospace;
    font-size: 0.74rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bad {
    margin-top: 1rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.7rem;
    margin-top: 1.5rem;
  }
</style>
