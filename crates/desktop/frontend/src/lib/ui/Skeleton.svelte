<script>
  // A grey placeholder in the shape of what is loading: a card, a line of
  // text, a banner. A soft light sweeps across it, then rests, so a grid of
  // them reads as calm loading rather than flicker.
  //
  //   <Skeleton ratio="16 / 9" />            a card's art box
  //   <Skeleton width="60%" height="0.9rem" /> a line of text
  //   <Skeleton fill />                      covers its positioned parent
  let {
    width = "100%",
    height = "auto",
    ratio = null,
    radius = "var(--radius)",
    fill = false,
  } = $props();
</script>

<span
  class="skeleton"
  class:fill
  aria-hidden="true"
  style:width={fill ? null : width}
  style:height={fill ? null : height}
  style:aspect-ratio={fill ? null : ratio}
  style:border-radius={radius}
></span>

<style>
  .skeleton {
    position: relative;
    display: block;
    overflow: hidden;
    background: var(--bg-raised);
  }

  .fill {
    position: absolute;
    inset: 0;
  }

  .skeleton::after {
    content: "";
    position: absolute;
    inset: 0;
    transform: translateX(-100%);
    background: linear-gradient(100deg, transparent 20%, var(--bg-hover) 50%, transparent 80%);
    animation: shimmer var(--motion-shimmer) ease-in-out infinite;
  }

  /* Sweep for the first 60% of the cycle, then rest. */
  @keyframes shimmer {
    0% {
      transform: translateX(-100%);
    }
    60%,
    100% {
      transform: translateX(100%);
    }
  }
</style>
