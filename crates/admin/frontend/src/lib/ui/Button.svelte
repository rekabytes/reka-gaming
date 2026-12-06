<script>
  // Shared button, copied from the desktop app. Takes props, renders, forwards clicks.
  let {
    variant = "primary",
    type = "button",
    disabled = false,
    onclick,
    children,
  } = $props();
</script>

<button class="btn btn-{variant}" {type} {disabled} {onclick}>
  {@render children?.()}
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.45rem;
    padding: 0.6rem 1.15rem;
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    font-size: 0.88rem;
    font-weight: 550;
    transition:
      background 140ms ease,
      border-color 140ms ease,
      color 140ms ease,
      opacity 140ms ease;
  }

  .btn-primary {
    background: var(--accent);
    color: #fff;
  }

  .btn-primary:hover:not(:disabled) {
    background: var(--accent-soft);
  }

  .btn-ghost {
    background: transparent;
    border-color: var(--line);
    color: var(--text-dim);
  }

  .btn-ghost:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text);
  }

  .btn-danger {
    background: var(--err);
    color: var(--bg);
  }

  .btn-danger:hover:not(:disabled) {
    background: color-mix(in srgb, var(--err) 85%, white);
  }

  .btn:disabled {
    opacity: 0.55;
    cursor: default;
  }
</style>
