<script>
  // A thin bar at the top when a newer Reka is out. Restart installs it.
  // The check runs in Rust (updater.rs); a failed check stays quiet, because
  // Reka keeps working on the current version.
  import Button from "../../lib/ui/Button.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { CHECK_EVERY_MS, updateText } from "./update.js";

  let info = $state(null);
  let installing = $state(false);
  let error = $state(null);

  async function check() {
    try {
      info = await invoke("update_check");
    } catch (thrown) {
      report(toAppError(thrown), "update-check");
    }
  }

  $effect(() => {
    check();
    const timer = setInterval(check, CHECK_EVERY_MS);
    return () => clearInterval(timer);
  });

  async function install() {
    installing = true;
    error = null;
    try {
      // On success Reka restarts into the new version and this never returns.
      const installed = await invoke("update_install");
      if (!installed) info = null;
    } catch (thrown) {
      error = report(toAppError(thrown), "update-install");
    } finally {
      installing = false;
    }
  }
</script>

{#if info}
  <div class="bar" role="status">
    <span>{updateText(info)}</span>
    <Button disabled={installing} onclick={install}>
      {installing ? "Updating…" : "Restart to update"}
    </Button>
  </div>
  {#if error}
    <div class="note"><ErrorNote {error} onRetry={install} retryLabel="Try the update again" /></div>
  {/if}
{/if}

<style>
  .bar {
    position: fixed;
    top: 0.75rem;
    left: 50%;
    z-index: 50;
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.45rem 0.5rem 0.45rem 1rem;
    transform: translateX(-50%);
    border: 1px solid var(--accent-line);
    border-radius: 999px;
    background: var(--bg-raised);
    font-size: 0.85rem;
  }

  .note {
    position: fixed;
    top: 4rem;
    left: 50%;
    z-index: 50;
    transform: translateX(-50%);
  }
</style>
