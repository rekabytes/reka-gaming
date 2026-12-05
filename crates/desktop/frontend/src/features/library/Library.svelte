<script module>
  // The library folder the last scan covered, kept while Reka runs. Opening
  // the tab again shows what is already known; a scan runs only when the
  // folder changes or the user presses Rescan.
  let scannedFor = null;
</script>

<script>
  // Library tab: a banner for the newest game, then every game Reka
  // downloaded or found on disk, with its Steam art and Play.
  import Button from "../../lib/ui/Button.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import Skeleton from "../../lib/ui/Skeleton.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import DownloadStatus from "../../lib/DownloadStatus.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import SteamNotRunningDialog from "./SteamNotRunningDialog.svelte";
  import UninstallDialog from "./UninstallDialog.svelte";
  import LibraryBanner from "./LibraryBanner.svelte";
  import LibraryCard from "./LibraryCard.svelte";
  import { libraryItems, featured } from "./library.js";
  import { pickFolder } from "../../lib/folderPicker.js";
  import { downloads, isActive, removeSavedAt } from "../../lib/downloads.svelte.js";
  import { playGame, steamDialogFor } from "./play.svelte.js";
  import {
    installed,
    scanLibrary,
    importFolder,
    importSteam,
    playSteamGame,
    isSteamOwned,
    installKey,
    uninstallGame,
  } from "./installed.svelte.js";

  let { onOpenGame, libraryFolder } = $props();

  let jobs = $derived(Array.from(downloads.values()));
  let active = $derived(jobs.filter(isActive));
  let saved = $derived(
    jobs
      .filter((j) => j.state === "saved")
      .sort((a, b) => (b.finishedAt ?? 0) - (a.finishedAt ?? 0)),
  );
  // Detected installs, minus folders the download list already has.
  let detected = $derived(
    Array.from(installed.values())
      .filter((g) => !saved.some((j) => j.path === g.folder))
      .sort((a, b) => a.title.localeCompare(b.title)),
  );
  let items = $derived(libraryItems(saved, detected, installed));
  let hero = $derived(featured(items));
  let rest = $derived(items.filter((i) => i.key !== hero?.key));

  let scanning = $state(false);
  let scanError = $state(null);
  let steamImport = $state({ busy: false, added: null, error: null });
  let playState = $state({});
  // The dialog replaces the error note for one code; only one can be open.
  let steamDialog = $state(null);
  // Uninstall confirmation: the game picked, plus its in-flight state.
  let uninstallTarget = $state(null);
  let uninstallState = $state({ busy: false, error: null });

  // Only folders Reka or the user put in the library can be deleted, and not
  // while their download is still running. Steam installs get uninstalled in
  // Steam itself, which keeps its manifest correct.
  function canUninstall(item) {
    if (item.source === "steam" || !item.folder) return false;
    return !jobs.some(
      (j) => isActive(j) && (j.id === item.catalogId || j.path === item.folder),
    );
  }

  async function rescan() {
    if (!libraryFolder) return;
    scanning = true;
    scanError = null;
    try {
      await scanLibrary([libraryFolder]);
      scannedFor = libraryFolder;
    } catch (error) {
      scanError = error;
    } finally {
      scanning = false;
    }
  }

  // Scan the first time and whenever the library folder changes.
  $effect(() => {
    if (libraryFolder && libraryFolder !== scannedFor) rescan();
  });

  async function addFolder() {
    scanError = null;
    try {
      const picked = await pickFolder(libraryFolder || "");
      if (picked === null) return; // Cancelled is not a failure.
      const entry = await importFolder(picked);
      installed.set(installKey(entry), entry);
    } catch (error) {
      scanError = error;
    }
  }

  async function importFromSteam() {
    steamImport = { busy: true, added: null, error: null };
    try {
      const entries = await importSteam();
      steamImport = { busy: false, added: entries.length, error: null };
    } catch (error) {
      steamImport = { busy: false, added: 0, error };
    }
  }

  async function startPlay(item) {
    const key = item.key;
    const entry = item.play;
    playState = { ...playState, [key]: { busy: true } };
    try {
      if (isSteamOwned(entry)) {
        await playSteamGame(entry.launchUri);
        playState = { ...playState, [key]: { busy: false, launched: true } };
      } else {
        const report = await playGame({ folder: entry.folder, title: entry.title });
        playState = { ...playState, [key]: { busy: false, launched: report.launched } };
      }
    } catch (error) {
      const dialog = steamDialogFor(error);
      if (dialog) steamDialog = { entry, error: dialog };
      playState = { ...playState, [key]: { busy: false, error: dialog ? null : error } };
    }
  }

  function openPage(item) {
    return item.catalogId ? () => onOpenGame?.({ id: item.catalogId, title: item.title }) : null;
  }

  function askUninstall(item) {
    uninstallTarget = item;
    uninstallState = { busy: false, error: null };
  }

  function closeUninstall() {
    // A delete cannot be interrupted once it started; keep the dialog up so
    // the outcome is seen.
    if (!uninstallState.busy) uninstallTarget = null;
  }

  async function confirmUninstall() {
    const item = uninstallTarget;
    if (!item || uninstallState.busy) return;
    uninstallState = { busy: true, error: null };
    try {
      await uninstallGame(item.folder, libraryFolder || "");
      // The saved-download job points at a folder that no longer exists.
      removeSavedAt(item.folder);
      uninstallTarget = null;
      uninstallState = { busy: false, error: null };
    } catch (error) {
      uninstallState = { busy: false, error };
    }
  }

  function uninstallFor(item) {
    return canUninstall(item) ? () => askUninstall(item) : null;
  }
</script>

<div class="page">
  <header class="head">
    <div>
      <h1>Library</h1>
      <p class="sub">
        {items.length} {items.length === 1 ? "game" : "games"}
        {#if scanning}
          <Delayed when={scanning}>
            <span class="scanning"><span class="spinner"><Icon name="refresh-cw" size={12} /></span> scanning</span>
          </Delayed>
        {/if}
      </p>
    </div>
    <div class="head-actions">
      <Button variant="ghost" onclick={rescan} disabled={scanning || !libraryFolder}>
        <Icon name="refresh-cw" size={15} /> Rescan
      </Button>
      <Button variant="ghost" onclick={addFolder}>
        <Icon name="folder" size={15} /> Add folder
      </Button>
      <Button variant="ghost" onclick={importFromSteam} disabled={steamImport.busy}>
        {steamImport.busy ? "Scanning Steam…" : "Import from Steam"}
      </Button>
    </div>
  </header>

  {#if steamImport.error}
    <ErrorNote error={steamImport.error} />
  {:else if steamImport.added !== null}
    <StatusLine tone={steamImport.added ? "good" : "wait"}>
      {steamImport.added
        ? `${steamImport.added} Steam ${steamImport.added === 1 ? "game" : "games"} added to the library.`
        : "No fully installed Steam games were found on this machine."}
    </StatusLine>
  {/if}

  {#if scanError}
    <ErrorNote error={scanError} onRetry={rescan} retryLabel="Retry scan" />
  {/if}

  {#if hero}
    <LibraryBanner
      item={hero}
      busy={playState[hero.key]?.busy}
      onPlay={() => startPlay(hero)}
      onOpen={openPage(hero)}
      onUninstall={uninstallFor(hero)}
    />
    {#if playState[hero.key]?.launched}
      <StatusLine tone="good">{hero.source === "steam" ? "Steam is launching it." : "Game started. Have fun."}</StatusLine>
    {:else if playState[hero.key]?.error}
      <ErrorNote error={playState[hero.key].error} />
    {/if}
  {/if}

  {#if active.length}
    <section class="block">
      <h2>Downloading <span class="count">{active.length}</span></h2>
      {#each active as job (job.key)}
        <article class="row live">
          <h3>{job.title}</h3>
          <DownloadStatus {job} compact />
        </article>
      {/each}
    </section>
  {/if}

  {#if rest.length}
    <section class="block">
      <h2>Your games <span class="count">{rest.length}</span></h2>
      <div class="grid">
        {#each rest as item (item.key)}
          <LibraryCard
            {item}
            status={playState[item.key]}
            onPlay={() => startPlay(item)}
            onOpen={openPage(item)}
            onUninstall={uninstallFor(item)}
          />
        {/each}
      </div>
    </section>
  {:else if scanning && !items.length}
    <!-- The first scan of a folder: the page's shape, not a spinner. -->
    <Delayed when={scanning}>
      <div class="loading" aria-label="Scanning the library">
        <Skeleton height="17rem" radius="var(--radius-card)" />
        <div class="grid block">
          {#each [0, 1, 2, 3, 4, 5] as slot (slot)}
            <Skeleton ratio="460 / 215" radius="var(--radius-card)" />
          {/each}
        </div>
      </div>
    </Delayed>
  {/if}

  {#if !items.length && !active.length && !scanning}
    <div class="empty-state">
      <Icon name="folder" size={36} strokeWidth={1.3} />
      <p>Your library is empty.</p>
      <p class="dim">Download a game, add an existing folder, or import from Steam.</p>
      <div class="empty-actions">
        <Button onclick={addFolder}>Add folder</Button>
        <Button variant="ghost" onclick={importFromSteam}>Import from Steam</Button>
      </div>
    </div>
  {/if}

  {#if steamDialog}
    <SteamNotRunningDialog error={steamDialog.error} onClose={() => (steamDialog = null)} />
  {/if}

  {#if uninstallTarget}
    <UninstallDialog
      item={uninstallTarget}
      busy={uninstallState.busy}
      error={uninstallState.error}
      onConfirm={confirmUninstall}
      onClose={closeUninstall}
    />
  {/if}
</div>

<style>
  .page {
    width: 100%;
    max-width: 78rem;
    margin: 0 auto;
    padding: 0 2rem calc(2rem + var(--nav-h, 4.4rem));
  }

  .head {
    position: sticky;
    top: 0;
    z-index: 3;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.9rem 0 1rem;
    background: linear-gradient(to bottom, var(--bg) 70%, transparent);
  }

  .head h1 {
    margin: 0;
    font-size: 1.5rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .sub {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin: 0.25rem 0 0;
    color: var(--text-faint);
    font-size: 0.82rem;
  }

  .head-actions {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .scanning {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }

  .spinner {
    display: inline-flex;
    animation: spin var(--motion-sweep) linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .block {
    margin-top: 1.6rem;
  }

  .block h2 {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin: 0 0 0.9rem;
    font-size: 1.02rem;
    font-weight: 600;
  }

  .count {
    color: var(--text-faint);
    font-size: 0.82rem;
    font-weight: 500;
  }

  .row {
    padding: 1rem 1.2rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raised);
  }

  .row + .row {
    margin-top: 0.7rem;
  }

  .row.live {
    border-color: var(--accent-dim, var(--line-strong));
  }

  .row h3 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr));
    gap: 1rem;
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.6rem;
    padding: 4.5rem 0;
    color: var(--text-dim);
  }

  .empty-state p {
    margin: 0;
    font-size: 0.92rem;
  }

  .empty-state .dim {
    color: var(--text-faint);
    font-size: 0.82rem;
  }

  .empty-actions {
    display: flex;
    gap: 0.6rem;
    margin-top: 0.6rem;
  }
</style>
