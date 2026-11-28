<script>
  // Live speed area chart. Pure SVG, no chart lib: one path from the sample
  // history, gradient fill, newest sample on the right. Scales to the peak
  // speed in the window so quiet downloads still show their shape.
  let { history = [], height = 56 } = $props();

  const W = 600;
  // viewBox height is fixed; CSS stretches it. "fill" lets the card give the
  // graph all remaining space instead of a fixed pixel strip.
  const H = 200;
  let fill = $derived(height === "fill");
  let vh = $derived(fill ? H : height);
  let points = $derived.by(() => {
    const speeds = history.map((s) => s.speed);
    const peak = Math.max(...speeds, 1);
    const n = speeds.length;
    if (n < 2) return { line: "", area: "", peak };
    const step = W / (n - 1);
    const y = (v) => vh - 4 - (v / peak) * (vh - 10);
    let line = `M 0 ${y(speeds[0]).toFixed(1)}`;
    for (let i = 1; i < n; i++) {
      line += ` L ${(i * step).toFixed(1)} ${y(speeds[i]).toFixed(1)}`;
    }
    const area = `${line} L ${W} ${vh} L 0 ${vh} Z`;
    return { line, area, peak };
  });
</script>

<div class="graph" class:graph-fill={fill} style="--h: {fill ? "100%" : `${height}px`}">
  {#if points.line}
    <svg viewBox="0 0 {W} {vh}" preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <linearGradient id="speed-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.35" />
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.02" />
        </linearGradient>
      </defs>
      <path d={points.area} fill="url(#speed-fill)" />
      <path d={points.line} fill="none" stroke="var(--accent)" stroke-width="2"
        stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
    </svg>
  {:else}
    <div class="idle"></div>
  {/if}
</div>

<style>
  .graph {
    height: var(--h);
    margin-top: 0.9rem;
    min-height: 48px;
    border-radius: var(--radius-control);
    background:
      linear-gradient(var(--line-soft) 1px, transparent 1px) 0 0 / 100% calc(var(--h) / 4),
      var(--accent-tint);
    overflow: hidden;
  }

  .graph-fill {
    flex: 1;
    margin-top: 1rem;
  }

  svg {
    display: block;
    width: 100%;
    height: 100%;
  }

  .idle {
    height: 100%;
    display: grid;
    place-items: center;
  }
</style>
