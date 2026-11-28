<script>
  // Shared dropdown. Takes {value,label,note} options; the feature owns the data.
  let { id, label, value = $bindable(""), options = [], hint = "" } = $props();
</script>

<div class="wrap">
  <label class="label" for={id}>{label}</label>
  <div class="shell">
    <select class="select" {id} bind:value>
      {#each options as option (option.value)}
        <option value={option.value}>
          {option.label}{option.note ? ` (${option.note})` : ""}
        </option>
      {/each}
    </select>
    <span class="caret" aria-hidden="true">⌄</span>
  </div>
  {#if hint}<p class="hint">{hint}</p>{/if}
</div>

<style>
  .wrap {
    display: block;
  }

  .label {
    display: block;
    margin-bottom: 0.45rem;
    color: var(--text);
    font-size: 0.86rem;
    font-weight: 550;
  }

  .shell {
    position: relative;
    display: block;
  }

  .select {
    width: 100%;
    appearance: none;
    padding: 0.62rem 2rem 0.62rem 0.8rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text);
    font-family: var(--mono);
    font-size: 0.82rem;
    cursor: pointer;
    transition:
      border-color 140ms ease,
      box-shadow 140ms ease;
  }

  .select:hover {
    border-color: var(--line-strong);
  }

  .select:focus-visible {
    border-color: var(--accent);
    outline: none;
    box-shadow: 0 0 0 3px var(--accent-glow);
  }

  .caret {
    position: absolute;
    top: 50%;
    right: 0.75rem;
    transform: translateY(-60%);
    color: var(--text-faint);
    font-size: 0.9rem;
    pointer-events: none;
  }

  .hint {
    margin: 0.45rem 0 0;
    color: var(--text-faint);
    font-size: 0.8rem;
  }
</style>
