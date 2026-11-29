<script>
  // Renders its children only while `when` stays true for 300 ms, and keeps
  // them at least 500 ms once shown. Wrap loading indicators in it so fast
  // loads show nothing instead of a flicker.
  import { useDelayed } from "../delayed.svelte.js";

  let { when = false, children } = $props();
  const loader = useDelayed(() => when);
</script>

{#if loader.visible}{@render children?.()}{/if}
