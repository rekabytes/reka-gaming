<script>
  // Status pill for a key: unused, active, expired or revoked.
  let { status } = $props();
</script>

<span class="badge {status}">{status}</span>

<style>
  .badge {
    display: inline-block;
    padding: 0.1rem 0.5rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-dim);
    font-size: 0.74rem;
    text-transform: capitalize;
  }

  .active {
    border-color: var(--ok-line);
    background: var(--ok-tint);
    color: var(--ok);
  }

  .expired {
    border-color: var(--warn-line);
    background: var(--warn-tint);
    color: var(--warn);
  }

  .revoked {
    border-color: var(--err-line);
    background: var(--err-tint);
    color: var(--err);
  }
</style>
