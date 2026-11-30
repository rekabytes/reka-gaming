<script>
  import StepHead from "./StepHead.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import InstallResults from "./InstallResults.svelte";
  import { depChoice } from "./steps.js";

  // Step 1: what this machine is missing, and whether to install it now.
  //
  // `choice` lives in Onboarding, not here: the review step repeats it and the
  // footer decides its own label from it. The install itself also runs in
  // Onboarding, so `next` can stop and let the user read the result before
  // moving on. The per-runtime rows are InstallResults, which owns that list and
  // its own styles.
  let {
    deps = [],
    compat = null,
    depsLoading = false,
    depsError = null,
    installing = false,
    installError = null,
    outcomes = [],
    choice = $bindable(""),
    runInstall,
    retryOne,
    loadDeps,
  } = $props();

  let missing = $derived(deps.filter((d) => !d.installed));
  let missingRequired = $derived(missing.filter((d) => d.required));
  let needsReboot = $derived(outcomes.some((o) => o.state === "reboot"));
</script>

{#if depsLoading}
  <Delayed when={depsLoading}><StatusLine tone="wait">Checking this machine…</StatusLine></Delayed>
{:else if depsError}
  <ErrorNote error={depsError} onRetry={loadDeps} retryLabel="Check again" />
{:else}
  <StepHead
    title={missing.length === 0
      ? "Everything is already here"
      : `${missing.length} of ${deps.length} missing`}
    tag={missingRequired.length > 0 ? `${missingRequired.length} required` : ""}
    warn={missingRequired.length > 0}
  />
  <ul class="deps">
    {#each deps as dep (dep.key)}
      <li>
        <span class="tick" class:ok={dep.installed} aria-hidden="true">
          {#if dep.installed}
            <svg viewBox="0 0 12 12" width="11" height="11"><path d="M2 6.2 4.6 8.8 10 3.4" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>
          {:else}
            <svg viewBox="0 0 12 12" width="11" height="11"><path d="M6 2.6v4.2M6 9.1v.1" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>
          {/if}
        </span>
        <div class="dep-text">
          <p class="dep-name">
            {dep.name}
            {#if dep.required && !dep.installed}<span class="req">Required</span>{/if}
          </p>
          <p class="dep-why">{dep.why}</p>
        </div>
        <span class="dep-state" class:ok={dep.installed}>
          {dep.installed ? dep.version || "Installed" : "Missing"}
        </span>
      </li>
    {/each}
  </ul>

  <div class="choice" role="group" aria-label="Dependency choice">
    <button
      type="button"
      class="pick"
      class:on={choice === depChoice.agree}
      aria-pressed={choice === depChoice.agree}
      onclick={() => (choice = depChoice.agree)}
    >
      <span class="dotmark" aria-hidden="true"></span>
      <span class="pick-text">
        <span class="pick-title">Install</span>
        <span class="pick-body">Let Reka set up what is missing.</span>
      </span>
    </button>
    <button
      type="button"
      class="pick"
      class:on={choice === depChoice.skip}
      aria-pressed={choice === depChoice.skip}
      onclick={() => (choice = depChoice.skip)}
    >
      <span class="dotmark" aria-hidden="true"></span>
      <span class="pick-text">
        <span class="pick-title">Skip</span>
        <span class="pick-body">I will handle it myself later.</span>
      </span>
    </button>
  </div>

  {#if compat && !compat.canRunWindowsGames && !installing}
    <p class="warn-note">
      {#if compat.appleSilicon && !compat.rosetta}
        Rosetta 2 is still needed before Wine can run.
      {:else if !compat.wine}
        Wine is still missing, so Windows games will not launch yet.
      {:else}
        Windows games are not ready to launch yet.
      {/if}
    </p>
  {/if}

  {#if choice === depChoice.skip && missingRequired.length > 0}
    <p class="warn-note">
      Some games will not start until the required items are installed.
    </p>
  {/if}

  {#if installing}
    <StatusLine tone="wait">
      Installing. Windows may ask for administrator permission.
    </StatusLine>
  {/if}

  <ErrorNote error={installError} onRetry={runInstall} retryLabel="Try again" />

  <InstallResults {outcomes} {installing} {retryOne} />

  {#if needsReboot}
    <p class="warn-note">
      Restart your Mac or PC to finish. Reka will work after that.
    </p>
  {/if}
{/if}

<style>
  /* Rows separated by hairlines, not boxed individually. */
  .deps {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }

  .deps li {
    display: flex;
    align-items: flex-start;
    gap: 0.7rem;
    padding: 0.7rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .tick {
    display: grid;
    place-items: center;
    flex: none;
    width: 1.1rem;
    height: 1.1rem;
    margin-top: 0.1rem;
    border-radius: 50%;
    background: var(--warn-tint);
    color: var(--warn);
  }

  .tick.ok {
    background: var(--ok-tint);
    color: var(--ok);
  }

  .dep-text {
    min-width: 0;
    flex: 1;
  }

  .dep-name {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0;
    font-size: 0.86rem;
    font-weight: 550;
  }

  .req {
    padding: 0.05rem 0.35rem;
    border-radius: 4px;
    background: var(--warn-tint);
    color: var(--warn);
    font-size: 0.65rem;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .dep-why {
    margin: 0.1rem 0 0;
    color: var(--text-faint);
    font-size: 0.78rem;
    line-height: 1.45;
  }

  .dep-state {
    flex: none;
    margin-top: 0.15rem;
    max-width: 13rem;
    color: var(--text-faint);
    font-family: var(--mono);
    font-size: 0.7rem;
    line-height: 1.45;
    text-align: right;
    /* Wrap rather than clip: a version string is information, not decoration. */
    overflow-wrap: anywhere;
  }

  .dep-state.ok {
    color: var(--text-dim);
  }

  /* Radio-style choices. Selected state uses a ring, not a filled block. */
  .choice {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.6rem;
    margin-top: 1.1rem;
  }

  .pick {
    display: flex;
    align-items: flex-start;
    gap: 0.55rem;
    padding: 0.7rem 0.8rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: transparent;
    text-align: left;
    transition:
      border-color 120ms ease,
      background 120ms ease;
  }

  .pick:hover {
    border-color: var(--line-strong);
    background: var(--bg-hover);
  }

  .pick.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }

  .dotmark {
    flex: none;
    width: 0.85rem;
    height: 0.85rem;
    margin-top: 0.15rem;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    transition: border-color 120ms ease, box-shadow 120ms ease;
  }

  .pick.on .dotmark {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 3px var(--accent);
  }

  .pick-text {
    display: block;
    min-width: 0;
  }

  .pick-title {
    display: block;
    font-size: 0.86rem;
    font-weight: 550;
  }

  .pick-body {
    display: block;
    margin-top: 0.1rem;
    color: var(--text-faint);
    font-size: 0.76rem;
    line-height: 1.4;
  }

  .warn-note {
    margin: 0.8rem 0 0;
    padding-left: 0.7rem;
    border-left: 2px solid var(--warn-line);
    color: var(--text-dim);
    font-size: 0.78rem;
    line-height: 1.45;
  }

  @media (max-width: 900px) {
    .choice {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
