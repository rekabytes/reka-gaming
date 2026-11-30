<script>
  // Title row shared by the four onboarding steps. A step supplies the words; an
  // optional tag sits at the right edge, and turns amber when it counts something
  // the user still has to deal with.
  let { title, tag = "", warn = false } = $props();
</script>

<header class="head">
  <h2>{title}</h2>
  {#if tag}<span class="tag" class:warn={warn}>{tag}</span>{/if}
</header>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin-bottom: 1rem;
  }

  .head h2 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .tag {
    margin-left: auto;
    padding: 0.1rem 0.45rem;
    border-radius: 5px;
    background: var(--bg-hover);
    color: var(--text-faint);
    font-size: 0.7rem;
    white-space: nowrap;
  }

  .tag.warn {
    background: var(--warn-tint);
    color: var(--warn);
  }
</style>
