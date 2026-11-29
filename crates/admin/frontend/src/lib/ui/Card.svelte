<script>
  // Shared surface. Feature code adds its own class for anything specific.
  let { children, class: extra = "" } = $props();
</script>

<div class="card {extra}">
  {@render children?.()}
</div>

<style>
  .card {
    padding: 1.6rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: linear-gradient(180deg, var(--bg-raised), rgba(18, 21, 29, 0.4));
  }
</style>
