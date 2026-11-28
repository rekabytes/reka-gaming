<script>
  // Shared numbered badge, used by the welcome steps and the onboarding pills.
  let { children } = $props();
</script>

<span class="num">{@render children?.()}</span>

<style>
  .num {
    display: grid;
    place-items: center;
    flex: none;
    width: 1.4rem;
    height: 1.4rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    color: var(--accent-soft);
    font-family: var(--mono);
    font-size: 0.7rem;
  }
</style>
