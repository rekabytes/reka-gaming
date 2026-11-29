// A loader that skips fast loads and never blinks. Read `.visible` in markup.
//
//   const loader = useDelayed(() => loading);
//   {#if loader.visible}<StatusLine tone="wait">Loading…</StatusLine>{/if}

import { untrack } from "svelte";
import { nextLoader } from "./delay.js";

export function useDelayed(isLoading) {
  let visible = $state(false);
  let shownAt = 0;

  $effect(() => {
    const loading = isLoading();
    const step = untrack(() => nextLoader(loading, visible, shownAt, Date.now()));
    if (step.visible === untrack(() => visible)) return;
    const timer = setTimeout(() => {
      visible = step.visible;
      if (step.visible) shownAt = Date.now();
    }, step.wait);
    return () => clearTimeout(timer);
  });

  return {
    get visible() {
      return visible;
    },
  };
}
