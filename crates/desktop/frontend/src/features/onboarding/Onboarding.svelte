<script>
  import Screen from "../../lib/ui/Screen.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { pickFolder } from "../../lib/folderPicker.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { bytes, GB } from "../../lib/format.js";
  import { loadExcluded, exclude, checkExclusion } from "../../lib/exclusion.js";
  import { stepsFor, depChoice, validateStep } from "./steps.js";
  import DepsStep from "./DepsStep.svelte";
  import FolderStep from "./FolderStep.svelte";
  import AntivirusStep from "./AntivirusStep.svelte";
  import ReviewStep from "./ReviewStep.svelte";

  // Orchestrator only: the step index, the state every step shares, and the
  // commands that move between them. Each step's markup and styles live in its
  // own file beside this one. `steps.js` still owns the step list and validation.
  let { platform, onBack, onDone } = $props();

  let index = $state(0);
  let error = $state(null);

  // Step 0: dependencies.
  let deps = $state([]);
  let depsLoading = $state(true);
  let depsError = $state(null);
  let choice = $state("");
  // macOS only: can a Windows game actually launch yet?
  let compat = $state(null);
  let installing = $state(false);
  let outcomes = $state([]);
  let installError = $state(null);

  // Step 1: folder.
  let locations = $state([]);
  let folder = $state("");
  let custom = $state("");
  let folderLoading = $state(true);
  let folderError = $state(null);
  let picking = $state(false);

  // Windows adds the antivirus step, so steps are found by key, not position.
  let steps = $derived(stepsFor(platform?.os));
  let total = $derived(steps.length);
  let last = $derived(total - 1);
  let key = $derived(steps[index]?.key ?? "review");
  let atLast = $derived(index === last);
  let usingCustom = $derived(folder === "__custom__");
  let effectiveFolder = $derived(usingCustom ? custom : folder);

  let hint = $derived.by(() => {
    if (key === "deps") return "Reka checks what is already on this machine.";
    if (key === "folder") return "Games install here. You can move it later.";
    if (key === "antivirus") return "Optional. You can do this later in Account.";
    return "Nothing else is written until you finish.";
  });

  // Antivirus step, Windows only. lib/exclusion.js remembers the result, so
  // Account shows the same state afterwards. `excludedFolder` stays here because
  // the review step reports it, and `excluding` because the footer blocks
  // Continue while a UAC prompt is open.
  let excludedFolder = $state(loadExcluded());
  let excluding = $state(false);
  let exclusionError = $state(null);
  let checkedNone = $state(false);

  async function runExclusion(work) {
    exclusionError = null;
    checkedNone = false;
    excluding = true;
    try {
      await work();
    } catch (thrown) {
      exclusionError = report(toAppError(thrown), "onboarding-exclusion");
    } finally {
      excluding = false;
    }
  }

  // Excluding creates the library folder when it does not exist yet.
  const addExclusion = () => runExclusion(async () => (excludedFolder = await exclude(effectiveFolder)));
  const lookUpExclusion = () =>
    runExclusion(async () => {
      const found = await checkExclusion(effectiveFolder);
      if (found) excludedFolder = found;
      else checkedNone = true;
    });

  async function loadDeps() {
    depsLoading = true;
    depsError = null;
    try {
      deps = await invoke("dependency_report");
      if (platform.os !== "windows") {
        // The honest answer to "can I play yet", separate from the item list.
        compat = await invoke("compat_status");
      }
    } catch (thrown) {
      depsError = report(toAppError(thrown), "dependencies");
      deps = [];
    } finally {
      depsLoading = false;
    }
  }

  async function loadFolders() {
    folderLoading = true;
    folderError = null;
    try {
      locations = await invoke("suggested_locations");
      const preferred = locations.find((l) => l.recommended) ?? locations[0];
      if (preferred && !folder) folder = preferred.path;
    } catch (thrown) {
      folderError = report(toAppError(thrown), "locations");
      locations = [];
    } finally {
      folderLoading = false;
    }
  }

  $effect(() => {
    loadDeps();
    loadFolders();
  });

  // Clear a step error once the user changes the thing it complained about.
  $effect(() => {
    choice;
    folder;
    custom;
    error = null;
  });

  async function browse() {
    picking = true;
    error = null;
    try {
      const start = effectiveFolder && effectiveFolder !== "__custom__" ? effectiveFolder : "";
      const picked = await pickFolder(start);
      if (picked === null) return; // Cancelled. Not a failure.
      const checked = await invoke("check_folder", { path: picked });
      folder = checked.path;
      custom = "";
      if (!locations.some((l) => l.path === checked.path)) {
        locations = [...locations, { ...checked, recommended: false }];
      }
    } catch (thrown) {
      error = report(toAppError(thrown), "browse");
    } finally {
      picking = false;
    }
  }

  async function next() {
    error = null;

    if (key === "folder" && usingCustom) {
      try {
        const checked = await invoke("check_folder", { path: custom });
        if (!locations.some((l) => l.path === checked.path)) {
          locations = [...locations, { ...checked, recommended: false }];
        }
        folder = checked.path;
        custom = "";
      } catch (thrown) {
        error = report(toAppError(thrown), "check_folder");
        return;
      }
    }

    const problem = validateStep(key, { deps: choice, folder: effectiveFolder });
    if (problem) {
      error = report(problem, "onboarding");
      return;
    }

    // Agreeing means installing. Run it here so the user sees the result before
    // moving on, and never advance past a run that has not finished.
    if (key === "deps" && choice === depChoice.agree && outcomes.length === 0) {
      await runInstall();
      return;
    }

    if (index < last) index += 1;
  }

  /// Download and install what is missing. Failures are reported per item so one
  /// bad runtime does not hide the others.
  async function runInstall() {
    installing = true;
    installError = null;
    error = null;
    try {
      outcomes = await invoke("install_dependencies");
      // Re-read the machine so the list reflects what is now present.
      deps = await invoke("dependency_report");
      if (platform.os !== "windows") compat = await invoke("compat_status");
    } catch (thrown) {
      installError = report(toAppError(thrown), "install_dependencies");
    } finally {
      installing = false;
    }
  }

  async function retryOne(key) {
    installing = true;
    installError = null;
    try {
      const result = await invoke("install_one", { key });
      outcomes = [...outcomes.filter((o) => o.key !== key), result];
      deps = await invoke("dependency_report");
    } catch (thrown) {
      installError = report(toAppError(thrown), "install_one");
    } finally {
      installing = false;
    }
  }

  function back() {
    error = null;
    if (index > 0) index -= 1;
    else onBack();
  }

  function finish() {
    onDone?.({ dependencies: choice, folder: effectiveFolder });
  }

  function freeNote(l) {
    if (typeof l.freeBytes !== "number") return "";
    // A large game plus its extraction needs tens of GB. Warn before the
    // user commits to a drive that cannot hold it.
    const text = `${bytes(l.freeBytes)} free`;
    return l.freeBytes < 30 * GB ? `${text} — low, games may not fit` : text;
  }

  let options = $derived([
    ...locations.map((l) => {
      const base = l.recommended ? "Recommended" : l.note;
      const free = freeNote(l);
      return {
        value: l.path,
        label: l.path,
        note: free ? `${base} · ${free}` : base,
      };
    }),
    { value: "__custom__", label: "Type a path…", note: "" },
  ]);
</script>

<Screen>
  <div class="frame">
    <!-- Rail: identity and progress. Sticky, never scrolls with the panel. -->
    <aside class="rail">
      <p class="kicker">Setup</p>
      <h1 class="title">{steps[index].label}</h1>
      <p class="sub">{hint}</p>

      <ol class="track" aria-label="Setup progress">
        {#each steps as step, i}
          <li class:done={i < index} class:current={i === index}>
            <span class="node" aria-hidden="true">
              {#if i < index}
                <svg viewBox="0 0 12 12" width="10" height="10"><path d="M2 6.2 4.6 8.8 10 3.4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>
              {:else}
                {i + 1}
              {/if}
            </span>
            <span class="track-label">{step.label}</span>
          </li>
        {/each}
      </ol>
    </aside>

    <!-- Panel: the only part that changes between steps. -->
    <section class="panel">
      <div class="content">
        {#if key === "deps"}
          <DepsStep
            {deps}
            {compat}
            {depsLoading}
            {depsError}
            {installing}
            {installError}
            {outcomes}
            bind:choice
            runInstall={runInstall}
            retryOne={retryOne}
            loadDeps={loadDeps}
          />
        {:else if key === "folder"}
          <FolderStep
            {options}
            {platform}
            {folderLoading}
            {folderError}
            {usingCustom}
            {picking}
            bind:folder
            bind:custom
            browse={browse}
            loadFolders={loadFolders}
          />
        {:else if key === "antivirus"}
          <AntivirusStep
            {effectiveFolder}
            {excludedFolder}
            {excluding}
            {checkedNone}
            {exclusionError}
            addExclusion={addExclusion}
            lookUpExclusion={lookUpExclusion}
          />
        {:else}
          <ReviewStep {steps} {choice} {effectiveFolder} {excludedFolder} {platform} />
        {/if}

        <ErrorNote {error} />

        <footer class="bar">
          <Button variant="ghost" onclick={back}>
            {index === 0 ? "Back" : "Previous"}
          </Button>
          <span class="spacer"></span>
          <span class="count">{index + 1} / {total}</span>
          {#if atLast}
            <Button onclick={finish}>Finish</Button>
          {:else}
            <Button onclick={next} disabled={picking || installing || excluding}>
              {#if installing}
                Installing…
              {:else if key === "deps" && choice === depChoice.agree && outcomes.length === 0}
                Install and continue
              {:else}
                Continue
              {/if}
            </Button>
          {/if}
        </footer>
      </div>
    </section>
  </div>
</Screen>

<style>
  /* Two columns: a fixed rail and a panel.
       The frame is pinned to a stable top offset rather than vertically centred.
       Centring with margin:auto re-positioned the whole block every time a step
       changed height, which made the rail jump between steps. */
  .frame {
    display: grid;
    grid-template-columns: 14rem minmax(0, 1fr);
    gap: 2.5rem;
    align-items: start;
    width: 100%;
    max-width: 54rem;
    margin: 0 auto;
    padding-top: clamp(1.5rem, 7vh, 4.5rem);
  }

  /* The rail never moves: fixed width, and the copy area reserves its height so
       a shorter or longer hint cannot shift the track below it. */
  .rail {
    position: sticky;
    top: 0;
    min-width: 0;
  }

  .kicker {
    margin: 0 0 0.5rem;
    color: var(--text-faint);
    font-size: 0.7rem;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  .title {
    margin: 0;
    font-size: 1.5rem;
    line-height: 1.2;
    letter-spacing: -0.02em;
    font-weight: 600;
    /* One line reserved, so "Review" and "Library folder" sit at the same y. */
    min-height: 1.8rem;
  }

  .sub {
    margin: 0.45rem 0 0;
    color: var(--text-dim);
    font-size: 0.85rem;
    line-height: 1.5;
    /* Two lines reserved. Every hint fits, and the track below never moves. */
    min-height: 2.55rem;
  }

  /* Vertical step track. A line joins the nodes; no pill borders. */
  .track {
    margin: 1.6rem 0 0;
    padding: 0;
    list-style: none;
  }

  .track li {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding-bottom: 0.85rem;
    color: var(--text-faint);
    font-size: 0.82rem;
  }

  .track li:last-child {
    padding-bottom: 0;
  }

  .track li:not(:last-child)::before {
    content: "";
    position: absolute;
    left: 0.5rem;
    top: 1.15rem;
    bottom: 0.1rem;
    width: 1px;
    background: var(--line);
  }

  .track li.done::before {
    background: var(--accent-dim);
  }

  .node {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 1rem;
    height: 1rem;
    border: 1px solid var(--line);
    border-radius: 50%;
    background: var(--bg);
    color: var(--text-faint);
    font-size: 0.62rem;
    font-variant-numeric: tabular-nums;
  }

  .track li.current {
    color: var(--text);
  }

  .track li.current .node {
    border-color: var(--accent);
    background: var(--accent);
    color: #fff;
  }

  .track li.done {
    color: var(--text-dim);
  }

  .track li.done .node {
    border-color: var(--accent-dim);
    color: var(--accent-soft);
  }

  .track-label {
    white-space: nowrap;
  }

  /* Flat panel. One border, one background. No gradient, no inner card. */
  .panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .content {
    padding: 1.4rem 1.5rem;
    /* Reserve the tallest step so switching steps does not resize the panel. */
    min-height: 20rem;
  }

  /* Footer is part of the panel, so the actions never drift away from it. */
  .bar {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.9rem 1.5rem;
    border-top: 1px solid var(--line-soft);
  }

  .spacer {
    flex: 1;
  }

  .count {
    color: var(--text-faint);
    font-family: var(--mono);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 900px) {
    .frame {
      grid-template-columns: minmax(0, 1fr);
      gap: 1.5rem;
      max-width: 34rem;
      padding-top: 0.5rem;
    }

    /* Stacked layout has room to breathe; the reserved heights are only needed
           to stop the two-column rail from shifting. */
    .title, .sub {
      min-height: 0;
    }

    .content {
      min-height: 0;
    }

    .rail {
      position: static;
    }

    .track {
      display: flex;
      gap: 1rem;
      margin-top: 1rem;
    }

    .track li {
      padding-bottom: 0;
    }

    .track li:not(:last-child)::before {
      display: none;
    }

    .track-label {
      display: none;
    }
  }
</style>
