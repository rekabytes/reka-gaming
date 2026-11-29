<script>
  import Screen from "../../lib/ui/Screen.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Card from "../../lib/ui/Card.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import NumBadge from "../../lib/ui/NumBadge.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { steps } from "./steps.js";

  let { status, platform, error, loading, onStart, onRetry } = $props();
</script>

<Screen>
  <div class="inner">
    <section>
      <p class="mb-3.5 text-[0.72rem] font-semibold uppercase tracking-[0.14em] text-accent-soft">
        Welcome
      </p>
      <h1>Your games,<br />ready when you are.</h1>
      <p class="lede">
        Reka downloads, unpacks and launches your library. No manual extracting, no
        setup wizards to click through.
      </p>

      <div class="mt-7 flex gap-2.5">
        <Button onclick={onStart}>Get started</Button>
      </div>

      {#if loading}
        <Delayed when={loading}><StatusLine tone="wait">Starting the Rust core…</StatusLine></Delayed>
      {:else if error}
        <ErrorNote {error} onRetry={onRetry} retryLabel="Retry connection" />
      {:else if status.ready}
        <StatusLine tone="good">
          Core ready on {platform.label || "this machine"}{#if platform.arch}&nbsp;({platform.arch}){/if}
        </StatusLine>
      {/if}

      {#if !loading && !platform.supported && platform.os}
        <p class="notice">
          This build is for {platform.label}. Reka ships for Windows and macOS only.
        </p>
      {/if}
    </section>

    <Card class="panel">
      <h2>How it works</h2>
      <ol class="m-0 grid list-none gap-4.5 p-0">
        {#each steps as step, i}
          <li class="flex gap-3">
            <NumBadge>{i + 1}</NumBadge>
            <div>
              <p class="m-0 text-[0.9rem] font-[550]">{step.title}</p>
              <p class="mt-0.5 mb-0 text-[0.83rem] text-dim">{step.body}</p>
            </div>
          </li>
        {/each}
      </ol>

      <div class="foot">
        <Badge>Windows</Badge>
        <Badge>macOS</Badge>
        {#if status.version}<Badge mono push>v{status.version}</Badge>{/if}
      </div>
    </Card>
  </div>
</Screen>

<style>
  /* Layout unique to this screen. Colours and primitives come from lib/ui. */
  .inner {
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr);
    gap: 2.75rem;
    align-items: center;
    width: 100%;
    max-width: 62rem;
    margin: auto;
  }

  .lede {
    margin: 1.1rem 0 0;
    max-width: 30rem;
    color: var(--text-dim);
    font-size: 0.98rem;
  }

  .notice {
    margin: 1rem 0 0;
    padding: 0.6rem 0.8rem;
    max-width: 30rem;
    border: 1px solid var(--warn-line);
    border-radius: var(--radius-control);
    background: var(--warn-tint);
    color: var(--warn);
    font-size: 0.82rem;
  }

  .foot {
    display: flex;
    gap: 0.4rem;
    margin-top: 1.5rem;
    padding-top: 1.2rem;
    border-top: 1px solid var(--line-soft);
  }

  /* Card is a shared primitive; only its heading is screen-specific.
     Scoped to .inner so it cannot reach another screen's card. */
  .inner :global(.panel h2) {
    margin: 0 0 1.2rem;
    font-size: 0.72rem;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--text-faint);
  }

  @media (max-width: 880px) {
    .inner {
      grid-template-columns: minmax(0, 1fr);
      gap: 2rem;
      align-items: start;
      max-width: 32rem;
    }
  }
</style>
