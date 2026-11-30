<script>
  // One line per runtime the installer touched. The list is its own component
  // because the rows, their state colours and the per-item retry belong to the
  // result, not to the step that asked for it. A failure stays retryable on its
  // own: the batch keeps going and the user never re-runs a step that worked.
  let { outcomes = [], installing = false, retryOne } = $props();
</script>

{#if outcomes.length > 0}
  <ul class="results" aria-label="Install results">
    {#each outcomes as o (o.key)}
      <li>
        <span class="res-dot {o.state}" aria-hidden="true"></span>
        <span class="res-name">{o.name}</span>
        <span class="res-state">{o.message}</span>
        {#if o.state === "failed"}
          <button class="res-retry" type="button" onclick={() => retryOne(o.key)} disabled={installing}>
            Retry
          </button>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  /* Install results. One row per runtime, hairline separated. */
  .results {
    margin: 1rem 0 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }

  .results li {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 0.8rem;
  }

  .res-dot {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-faint);
  }

  .res-dot.installed, .res-dot.already {
    background: var(--ok);
  }

  .res-dot.reboot, .res-dot.skipped {
    background: var(--warn);
  }

  .res-dot.failed {
    background: var(--err);
  }

  .res-name {
    font-weight: 550;
  }

  .res-state {
    margin-left: auto;
    color: var(--text-faint);
    text-align: right;
    overflow-wrap: anywhere;
  }

  .res-retry {
    flex: none;
    padding: 0.15rem 0.5rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    color: var(--text-dim);
    font-size: 0.72rem;
  }

  .res-retry:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--text);
  }

  .res-retry:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
