<script>
  // Shared text input with label and hint. Owns no validation policy; the
  // feature decides what counts as valid.
  let { id, label, hint = "", value = $bindable(""), placeholder = "", autocomplete } = $props();
</script>

<label class="field" for={id}>
  <span class="field-label">{label}</span>
  <input class="input" {id} type="text" {placeholder} {autocomplete} bind:value />
  {#if hint}<span class="field-hint">{hint}</span>{/if}
</label>

<style>
  .field {
    display: block;
  }

  .field-label {
    display: block;
    margin-bottom: 0.45rem;
    color: var(--text);
    font-size: 0.86rem;
    font-weight: 550;
  }

  .field-hint {
    display: block;
    margin: 0.45rem 0 0;
    color: var(--text-faint);
    font-size: 0.8rem;
  }

  .input {
    width: 100%;
    padding: 0.62rem 0.8rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text);
    font-family: var(--mono);
    font-size: 0.85rem;
    transition:
      border-color 140ms ease,
      box-shadow 140ms ease;
  }

  .input:hover {
    border-color: var(--line-strong);
  }

  .input:focus-visible {
    border-color: var(--accent);
    outline: none;
    box-shadow: 0 0 0 3px var(--accent-glow);
  }

  .input::placeholder {
    color: var(--text-faint);
  }
</style>
