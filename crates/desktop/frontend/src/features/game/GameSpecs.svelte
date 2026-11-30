<script>
  // A label/value list. Both the minimum requirements and the Release sidebar
  // use it, so the row styles live here once rather than in two copies.
  let { rows = [], foot = "" } = $props();
</script>

{#if rows.length}
  <dl class="specs">
    {#each rows as row (row.label)}
      <div class="row">
        <dt>{row.label}</dt>
        <dd class:mono={row.mono}>{row.value}</dd>
      </div>
    {/each}
  </dl>
{/if}
{#if foot}<p class="foot">{foot}</p>{/if}

<style>
  .specs {
    margin: 0;
  }

  .specs .row {
    display: flex;
    gap: 0.9rem;
    padding: 0.45rem 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 0.82rem;
  }

  .specs .row:last-child {
    border-bottom: 0;
  }

  .specs dt {
    flex: none;
    width: 7.5rem;
    color: var(--text-faint);
  }

  .specs dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--mono);
    font-size: 0.76rem;
  }

  .foot {
    margin: 0.7rem 0 0;
    color: var(--text-faint);
    font-size: 0.74rem;
  }
</style>
