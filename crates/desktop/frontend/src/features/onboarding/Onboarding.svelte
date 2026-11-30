<script>
  import Screen from "../../lib/ui/Screen.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { pickFolder } from "../../lib/folderPicker.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { bytes, GB } from "../../lib/format.js";
  import { loadExcluded, covers, normalizePath, exclude, checkExclusion } from "../../lib/exclusion.js";
  import { stepsFor, depChoice, validateStep, describeDeps, describeExclusion } from "./steps.js";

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
  let needsReboot = $derived(outcomes.some((o) => o.state === "reboot"));
  let failed = $derived(outcomes.filter((o) => o.state === "failed"));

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
  let missing = $derived(deps.filter((d) => !d.installed));
  let missingRequired = $derived(missing.filter((d) => d.required));

  let hint = $derived.by(() => {
    if (key === "deps") return "Reka checks what is already on this machine.";
    if (key === "folder") return "Games install here. You can move it later.";
    if (key === "antivirus") return "Optional. You can do this later in Account.";
    return "Nothing else is written until you finish.";
  });

  // Antivirus step, Windows only. lib/exclusion.js remembers the result, so
  // Account shows the same state afterwards.
  let excludedFolder = $state(loadExcluded());
  let excluding = $state(false);
  let exclusionError = $state(null);
  let checkedNone = $state(false);
  let excluded = $derived(covers(excludedFolder, effectiveFolder));
  let excludedAbove = $derived(excluded && normalizePath(excludedFolder) !== normalizePath(effectiveFolder));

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
          {#if depsLoading}
            <Delayed when={depsLoading}><StatusLine tone="wait">Checking this machine…</StatusLine></Delayed>
          {:else if depsError}
            <ErrorNote error={depsError} onRetry={loadDeps} retryLabel="Check again" />
          {:else}
            <header class="head">
              <h2>
                {#if missing.length === 0}Everything is already here{:else}{missing.length} of {deps.length} missing{/if}
              </h2>
              {#if missingRequired.length > 0}
                <span class="tag warn">{missingRequired.length} required</span>
              {/if}
            </header>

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

            {#if outcomes.length > 0}
              <ul class="results" aria-label="Install results">
                {#each outcomes as o (o.key)}
                  <li>
                    <span class="res-dot {o.state}" aria-hidden="true"></span>
                    <span class="res-name">{o.name}</span>
                    <span class="res-state">{o.message}</span>
                    {#if o.state === "failed"}
                      <button class="res-retry" type="button" onclick={() => retryOne(o.key)} disabled={installing}>
                        Retry
                      </button>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}

            {#if needsReboot}
              <p class="warn-note">
                Restart your Mac or PC to finish. Reka will work after that.
              </p>
            {/if}
          {/if}
        {:else if key === "folder"}
          {#if folderLoading}
            <Delayed when={folderLoading}><StatusLine tone="wait">Looking at your drives…</StatusLine></Delayed>
          {:else if folderError}
            <ErrorNote error={folderError} onRetry={loadFolders} retryLabel="Look again" />
          {:else}
            <header class="head">
              <h2>Install games to</h2>
              <span class="tag">{platform.label || "This machine"}</span>
            </header>

            <Select id="library-location" label="Folder" bind:value={folder} {options} />

            <div class="picker-row">
              {#if usingCustom}
                <div class="grow">
                  <Field
                    id="custom-path"
                    label="Full path"
                    placeholder={platform.os === "windows" ? "D:\\Games" : "/Volumes/Games/Reka"}
                    bind:value={custom}
                    hint="Reka checks the path before it continues."
                  />
                </div>
              {:else}
                <p class="chosen grow">{folder}</p>
              {/if}
              <Button variant="ghost" onclick={browse} disabled={picking}>
                {picking ? "Waiting…" : platform.os === "windows" ? "Browse" : "Open Finder"}
              </Button>
            </div>
          {/if}
        {:else if key === "antivirus"}
          <header class="head">
            <h2>Antivirus exclusion</h2>
            <span class="tag">Optional</span>
          </header>
          <p class="note">
            Windows Security sometimes flags game files by mistake and deletes them during a
            download. Excluding the library folder stops that.
          </p>
          <p class="chosen">{effectiveFolder}</p>

          {#if excluded}
            <StatusLine tone="good">
              {#if excludedAbove}
                Windows Security skips {excludedFolder}, which holds this folder.
              {:else}
                Windows Security skips this folder.
              {/if}
            </StatusLine>
          {:else}
            {#if excluding}
              <StatusLine tone="wait">Waiting for Windows to ask for administrator approval…</StatusLine>
            {:else if checkedNone}
              <p class="note">Windows Security has no exclusion for this folder yet.</p>
            {:else}
              <p class="note">
                Windows asks for administrator approval. Excluding creates the folder if it does
                not exist yet. Already added it in Windows Security? Check reads the list once.
              </p>
            {/if}
            <div class="flex gap-2">
              <Button onclick={addExclusion} disabled={excluding}>
                {excluding ? "Waiting…" : "Exclude"}
              </Button>
              <Button variant="ghost" onclick={lookUpExclusion} disabled={excluding}>Check</Button>
            </div>
          {/if}
          <ErrorNote error={exclusionError} />
        {:else}
          <header class="head">
            <h2>Ready to finish</h2>
          </header>
          <dl class="review">
            <div class="row">
              <dt>Dependencies</dt>
              <dd>{describeDeps(choice)}</dd>
            </div>
            <div class="row">
              <dt>Library folder</dt>
              <dd class="mono">{effectiveFolder}</dd>
            </div>
            {#if steps.some((s) => s.key === "antivirus")}
              <div class="row">
                <dt>Antivirus</dt>
                <dd>{describeExclusion(excludedFolder, effectiveFolder)}</dd>
              </div>
            {/if}
            <div class="row">
              <dt>Platform</dt>
              <dd>{platform.label || "This machine"}{#if platform.arch}&nbsp;({platform.arch}){/if}</dd>
            </div>
          </dl>
          <p class="note">
            Saving these choices comes with library storage. Nothing is installed yet.
          </p>
        {/if}
      </div>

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

  .head {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin-bottom: 1rem;
  }

  .head h2 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .tag {
    margin-left: auto;
    padding: 0.1rem 0.45rem;
    border-radius: 5px;
    background: var(--bg-hover);
    color: var(--text-faint);
    font-size: 0.7rem;
    white-space: nowrap;
  }

  .tag.warn {
    background: var(--warn-tint);
    color: var(--warn);
  }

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

  /* Path readout sits beside the Browse button, not stacked under it. */
  .picker-row {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    margin-top: 0.9rem;
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  .chosen {
    margin: 0;
    padding: 0.62rem 0.7rem;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text-dim);
    font-family: var(--mono);
    font-size: 0.76rem;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .review {
    margin: 0;
  }

  .row {
    display: flex;
    align-items: baseline;
    gap: 1rem;
    padding: 0.6rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .row:first-child {
    border-top: 1px solid var(--line-soft);
  }

  .review dt {
    flex: none;
    width: 8rem;
    color: var(--text-faint);
    font-size: 0.8rem;
  }

  .review dd {
    margin: 0;
    min-width: 0;
    font-size: 0.84rem;
    text-align: right;
    flex: 1;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--mono);
    font-size: 0.76rem;
  }

  .note {
    margin: 0.9rem 0 0;
    color: var(--text-faint);
    font-size: 0.78rem;
    line-height: 1.45;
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


  /* Install results. One row per runtime, hairline separated. */
  .results {
    margin: 1rem 0 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }

  .results li {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 0.8rem;
  }

  .res-dot {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-faint);
  }

  .res-dot.installed,
  .res-dot.already {
    background: var(--ok);
  }

  .res-dot.reboot,
  .res-dot.skipped {
    background: var(--warn);
  }

  .res-dot.failed {
    background: var(--err);
  }

  .res-name {
    font-weight: 550;
  }

  .res-state {
    margin-left: auto;
    color: var(--text-faint);
    text-align: right;
    overflow-wrap: anywhere;
  }

  .res-retry {
    flex: none;
    padding: 0.15rem 0.5rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    color: var(--text-dim);
    font-size: 0.72rem;
  }

  .res-retry:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--text);
  }

  .res-retry:disabled {
    opacity: 0.5;
    cursor: default;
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
    .title,
    .sub {
      min-height: 0;
    }

    .content {
      min-height: 0;
    }

    .picker-row {
      flex-direction: column;
      align-items: stretch;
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

    .choice {
      grid-template-columns: minmax(0, 1fr);
    }

    .review dt {
      width: 6.5rem;
    }
  }
</style>
