<script>
  // Floating bottom navigation. A centred pill that hovers above the content;
  // scrolling down collapses it to a dot strip, scrolling back up expands it.
  // Collapse state lives in App (it watches the scroll container); this
  // component only renders the two shapes and animates between them.
  import Icon from "./Icon.svelte";
  import { TABS } from "./tabs.js";

  let { active = "home", badge = null, collapsed = false, onNavigate } = $props();
</script>

<nav class="bottom-nav" class:collapsed aria-label="Primary">
  <div class="pill">
    {#each TABS as tab (tab.key)}
      <button
        class="tab"
        class:active={active === tab.key}
        aria-current={active === tab.key ? "page" : undefined}
        aria-label={tab.label}
        title={tab.label}
        onclick={() => onNavigate?.(tab.key)}
      >
        <span class="glyph">
          <Icon name={tab.icon} size={18} strokeWidth={active === tab.key ? 2.2 : 1.8} />
          {#if tab.key === "downloads" && badge}
            <span class="bubble">{badge}</span>
          {/if}
        </span>
        <span class="label">{tab.label}</span>
        <span class="dot" aria-hidden="true"></span>
      </button>
    {/each}
  </div>
</nav>

<style>
  .bottom-nav {
    position: fixed;
    left: 0;
    right: 0;
    bottom: calc(0.7rem + env(safe-area-inset-bottom, 0px));
    z-index: 40;
    display: flex;
    justify-content: center;
    pointer-events: none;
  }

  .pill {
    pointer-events: auto;
    display: flex;
    gap: 0.1rem;
    padding: 0.3rem 0.4rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: color-mix(in srgb, var(--bg-raised) 86%, transparent);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.45), 0 0 0 1px rgba(255, 255, 255, 0.02) inset;
    transition: padding 220ms cubic-bezier(0.4, 0, 0.2, 1), gap 220ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .tab {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.16rem;
    min-width: 3.3rem;
    padding: 0.28rem 0.55rem 0.24rem;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
    transition: color 140ms ease, background 140ms ease,
      min-width 220ms cubic-bezier(0.4, 0, 0.2, 1),
      padding 220ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .tab:hover {
    color: var(--text-dim);
    background: var(--bg-hover);
  }

  .tab.active {
    color: var(--accent-soft);
  }

  .glyph {
    position: relative;
    display: block;
    transition: opacity 160ms ease, transform 220ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .tab.active .glyph {
    filter: drop-shadow(0 0 8px var(--accent-glow));
  }

  .label {
    font-size: 0.62rem;
    font-weight: 550;
    letter-spacing: 0.02em;
    max-height: 0.9rem;
    opacity: 1;
    overflow: hidden;
    transition: max-height 200ms cubic-bezier(0.4, 0, 0.2, 1), opacity 140ms ease;
  }

  .bubble {
    position: absolute;
    top: -0.35rem;
    right: -0.55rem;
    min-width: 0.85rem;
    padding: 0 0.2rem;
    border-radius: 999px;
    background: var(--accent);
    color: #fff;
    font-size: 0.55rem;
    font-weight: 700;
    line-height: 0.85rem;
    text-align: center;
  }

  /* The collapsed shape: icons and labels fold away, one dot per tab remains.
     The active tab's dot carries the accent colour and a glow. */
  .dot {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    transform: translate(-50%, -50%) scale(0);
    background: var(--text-faint);
    opacity: 0;
    transition: transform 200ms cubic-bezier(0.4, 0, 0.2, 1), opacity 160ms ease,
      background 140ms ease, box-shadow 140ms ease;
  }

  .collapsed .pill {
    gap: 0;
    padding: 0.22rem 0.3rem;
  }

  .collapsed .tab {
    min-width: 0.85rem;
    padding: 0.18rem 0.22rem;
  }

  .collapsed .glyph {
    opacity: 0;
    transform: scale(0.4);
    pointer-events: none;
  }

  .collapsed .label {
    max-height: 0;
    opacity: 0;
  }

  .collapsed .dot {
    transform: translate(-50%, -50%) scale(1);
    opacity: 1;
  }

  .collapsed .tab.active .dot {
    background: var(--accent);
    box-shadow: 0 0 6px var(--accent-glow), 0 0 2px var(--accent);
  }

  .collapsed .tab:hover .dot {
    background: var(--text-dim);
  }

  .collapsed .tab.active:hover .dot {
    background: var(--accent-soft);
  }

  /* Keep the badge visible even collapsed: a transfer count matters. */
  .collapsed .bubble {
    top: -0.15rem;
    right: -0.2rem;
  }
</style>
