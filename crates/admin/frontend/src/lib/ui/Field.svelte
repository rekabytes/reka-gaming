<script>
  // Labelled input. The page decides what counts as valid.
  let {
    id,
    label,
    hint = "",
    value = $bindable(""),
    type = "text",
    placeholder = "",
    autocomplete = "off",
  } = $props();
</script>

<label class="field" for={id}>
  <span class="label">{label}</span>
  <input class="input" {id} {type} {placeholder} {autocomplete} bind:value />
  {#if hint}<span class="hint">{hint}</span>{/if}
</label>

<style>
  .field {
    display: block;
  }

  .label {
    display: block;
    margin-bottom: 0.35rem;
    font-size: 0.82rem;
    font-weight: 550;
  }

  .hint {
    display: block;
    margin-top: 0.3rem;
    color: var(--text-faint);
    font-size: 0.76rem;
  }

  .input {
    width: 100%;
    box-sizing: border-box;
    padding: 0.55rem 0.75rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text);
  }

  .input:focus-visible {
    border-color: var(--accent);
    outline: none;
    box-shadow: 0 0 0 3px var(--accent-glow);
  }
</style>
