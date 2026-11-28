<script>
  // Shared pill. `mono` is for versions and other machine values.
  let { mono = false, push = false, children } = $props();
</script>

<span class="chip" class:mono class:push>
  {@render children?.()}
</span>

<style>
  .chip {
    padding: 0.15rem 0.55rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-faint);
    font-size: 0.72rem;
    white-space: nowrap;
  }

  .mono {
    font-family: var(--mono);
  }

  .push {
    margin-left: auto;
  }
</style>
