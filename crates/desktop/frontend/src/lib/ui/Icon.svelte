<script>
  // Feather icon. The path data lives in feather.js so it stays testable;
  // this component only draws. Unknown names render an empty svg, never text.
  import { iconBody } from "./feather.js";

  let { name, size = 20, strokeWidth = 2, class: extra = "" } = $props();
  let body = $derived(iconBody(name));
</script>

<svg
  class="feather {extra}"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>{@html body}</svg>

<style>
  .feather {
    display: block;
    flex: none;
  }
</style>