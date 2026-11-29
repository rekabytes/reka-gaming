<script>
  // The Steam-not-running dialog, modelled on Ascendara's SteamNotRunningDialog:
  // the launch was blocked because an online-fix game needs a running Steam
  // client, so offer to start it rather than failing. Deliberately WITHOUT
  // their "don't show again" switch: that skips the check and launches into a
  // guaranteed failure. The backend gate is authoritative here.
  import Button from "../../lib/ui/Button.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import { startSteam } from "../library/play.svelte.js";
  import { report, toAppError } from "../../lib/errors.js";

  let { error, onClose } = $props();

  let starting = $state(false);
  let started = $state(false);
  let failed = $state(null);

  async function start() {
    if (starting) return;
    starting = true;
    failed = null;
    try {
      await startSteam();
      started = true;
      // Ascendara waits ~2s for the client to come up, then closes. We keep
      // the panel open showing "Steam is starting" so the user knows the
      // Steam window may still be loading before they press Play again.
      setTimeout(() => onClose?.(), 2200);
    } catch (thrown) {
      failed = report(toAppError(thrown, "start_steam"), "start_steam");
    } finally {
      starting = false;
    }
  }

  function onKeydown(event) {
    if (event.key === "Escape") onClose?.();
  }

  // Close only on a click that lands on the backdrop itself. Checking the
  // target here (instead of stopPropagation on the panel) keeps the panel
  // non-interactive markup free of click handlers, which the a11y checker
  // wants.
  function onScrimClick(event) {
    if (event.target === event.currentTarget) onClose?.();
  }
</script>

<div class="scrim" role="presentation" onclick={onScrimClick} onkeydown={onKeydown}>
  <div
    class="panel"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="steam-dialog-title"
    tabindex="-1"
  >
    <span class="glyph" aria-hidden="true"><Icon name="alert-triangle" size={22} /></span>
    <h2 id="steam-dialog-title">Steam is not running</h2>
    <p class="body">{error?.message ?? "This game's online fix needs the Steam client open."}</p>
    {#if error?.action}<p class="hint">{error.action}</p>{/if}

    {#if started}
      <p class="ok" role="status">Steam is starting. Press Play again once it is open.</p>
    {/if}
    {#if failed}
      <p class="bad" role="alert">{failed.message}</p>
    {/if}

    <div class="actions">
      <Button variant="ghost" onclick={() => onClose?.()}>Not now</Button>
      <Button onclick={start} disabled={starting || started}>
        {#if starting}
          <span class="spin" aria-hidden="true"></span>
          Starting…
        {:else}
          {started ? "Steam started" : "Start Steam"}
        {/if}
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
    color: var(--warn);
    background: var(--warn-tint, var(--accent-tint));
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

  .hint {
    margin: 0.45rem 0 0;
    color: var(--text-faint);
    font-size: 0.8rem;
  }

  .ok {
    margin: 1rem 0 0;
    color: var(--ok);
    font-size: 0.84rem;
  }

  .bad {
    margin: 1rem 0 0;
    color: var(--err);
    font-size: 0.84rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.7rem;
    margin-top: 1.5rem;
  }

  .spin {
    width: 0.85rem;
    height: 0.85rem;
    border: 2px solid rgba(255, 255, 255, 0.35);
    border-top-color: #fff;
    border-radius: 50%;
    animation: steam-spin var(--motion-spin) linear infinite;
  }

  @keyframes steam-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>