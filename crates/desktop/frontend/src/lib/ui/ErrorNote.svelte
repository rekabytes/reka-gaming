<script>
  // The one way to show a failure. Takes an AppError from lib/errors.js and
  // renders what failed plus what to do. Optional retry for recoverable cases.
  import Button from "./Button.svelte";

  let { error, onRetry = null, retryLabel = "Try again" } = $props();
</script>

{#if error}
  <div class="failure" role="alert">
    <span class="dot" aria-hidden="true"></span>
    <div class="body">
      <p class="message">{error.message}</p>
      {#if error.action}<p class="action">{error.action}</p>{/if}
      {#if onRetry}
        <div class="mt-2.5">
          <Button variant="ghost" onclick={onRetry}>{retryLabel}</Button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .failure {
    display: flex;
    gap: 0.6rem;
    margin-top: 1.4rem;
    padding: 0.75rem 0.9rem;
    max-width: 32rem;
    border: 1px solid var(--err-line);
    border-radius: var(--radius);
    background: var(--err-tint);
  }

  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    margin-top: 0.45rem;
    border-radius: 50%;
    background: var(--err);
    box-shadow: 0 0 0 3px var(--err-glow);
  }

  .body {
    min-width: 0;
  }

  .message {
    margin: 0;
    color: var(--text);
    font-size: 0.86rem;
    overflow-wrap: anywhere;
  }

  .action {
    margin: 0.25rem 0 0;
    color: var(--text-dim);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }
</style>
