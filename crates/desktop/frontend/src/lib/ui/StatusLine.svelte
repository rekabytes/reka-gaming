<script>
  // Shared status line: one dot plus text, for loading / ready / failed.
  // The dot colour comes from the theme hook, so there is one source of truth.
  import { useTheme } from "../theme.svelte.js";

  let { tone = "wait", children } = $props();

  const theme = useTheme();
  const toneToken = { good: "ok", bad: "err", wait: "warn" };
  let colour = $derived(theme.ref(toneToken[tone] ?? "warn"));
</script>

<div class="state" role="status" aria-live="polite">
  <span class="dot {tone}" style="--dot: {colour}"></span>
  <span class="state-text">{@render children?.()}</span>
</div>

<style>
  .state {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-top: 1.4rem;
    min-height: 1.25rem;
    color: var(--text-faint);
    font-size: 0.82rem;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
    /* --dot is set from the theme hook. The fallback keeps the dot visible if
       the hook ever fails to resolve a token. */
    background: var(--dot, var(--warn));
  }

  .good {
    box-shadow: 0 0 0 3px var(--ok-glow);
  }

  .bad {
    box-shadow: 0 0 0 3px var(--err-glow);
  }

  .wait {
    animation: pulse var(--motion-pulse) ease-in-out infinite;
  }

  /* A gentle breath, not a blink. */
  @keyframes pulse {
    50% {
      opacity: 0.6;
    }
  }

  .state-text {
    overflow-wrap: anywhere;
  }
</style>
