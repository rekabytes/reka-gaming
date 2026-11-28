<script>
  // Shared screen frame: the glow, the scroll area, the centring rule.
  // Every screen uses this so they cannot drift apart.
  let { children } = $props();
</script>

<div class="shell">
  <div class="glow" aria-hidden="true"></div>
  <main class="body">
    {@render children?.()}
  </main>
</div>

<style>
  .shell {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .glow {
    position: absolute;
    top: -18rem;
    left: 50%;
    width: 52rem;
    height: 38rem;
    transform: translateX(-50%);
    background: radial-gradient(circle at center, var(--accent-glow), transparent 62%);
    pointer-events: none;
  }

  /* margin:auto on the child rather than align-items:center, which would clip
     the top of the content once it overflows a short window.
     The scrollbar is styled thin and only appears when a screen truly needs it;
     screens are laid out to fit the minimum window height. */
  .body {
    position: relative;
    flex: 1;
    display: flex;
    justify-content: center;
    padding: 2rem;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--line-strong) transparent;
  }

  .body::-webkit-scrollbar {
    width: 8px;
  }

  .body::-webkit-scrollbar-track {
    background: transparent;
  }

  .body::-webkit-scrollbar-thumb {
    border: 2px solid transparent;
    border-radius: 999px;
    background-clip: content-box;
    background-color: var(--line-strong);
  }

  .body::-webkit-scrollbar-thumb:hover {
    background-color: var(--text-faint);
  }

  @media (max-width: 880px) {
    .body {
      padding: 1.5rem;
    }
  }
</style>
