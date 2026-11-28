<script>
  // Library tab: games Reka downloaded, games detected in the library
  // folders, and games imported from Steam. Detection runs on open; the
  // store keeps one record per folder with a source tag.
  import Button from "../../lib/ui/Button.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import DownloadStatus from "../downloads/DownloadStatus.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import SteamNotRunningDialog from "./SteamNotRunningDialog.svelte";
  import { pickFolder } from "../../lib/folderPicker.js";
  import { downloads, downloadGame, isActive } from "../downloads/jobs.svelte.js";
  import { playGame, steamDialogFor } from "./play.svelte.js";
  import {
    installed,
    scanLibrary,
    importFolder,
    importSteam,
    playSteamGame,
    isSteamOwned,
    installKey,
  } from "./installed.svelte.js";

  let { onOpenGame, onDownloads, libraryFolder } = $props();

  let jobs = $derived(Array.from(downloads.values()));
  let active = $derived(jobs.filter(isActive));
  let saved = $derived(
    jobs
      .filter((j) => j.state === "saved")
      .sort((a, b) => (b.finishedAt ?? 0) - (a.finishedAt ?? 0)),
  );

  // Detected installs, minus folders the transfer list already shows as
  // saved downloads (the transfer row is richer there).
  let detected = $derived(
    Array.from(installed.values())
      .filter((g) => !saved.some((j) => j.path === g.folder))
      .sort((a, b) => a.title.localeCompare(b.title)),
  );

  let scanning = $state(false);
  let scanError = $state(null);
  let steamImport = $state({ busy: false, added: null, error: null });
  let playState = $state({});
  // The dialog replaces the error note for one code; only one can be open.
  let steamDialog = $state(null);

  async function rescan() {
    if (!libraryFolder) return;
    scanning = true;
    scanError = null;
    try {
      await scanLibrary([libraryFolder]);
    } catch (error) {
      scanError = error;
    } finally {
      scanning = false;
    }
  }

  // Scan when the tab opens and whenever the library folder changes.
  $effect(() => {
    libraryFolder;
    rescan();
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

  async function startPlay(entry) {
    const key = installKey(entry);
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

  function formatBytes(bytes) {
    if (!bytes) return "";
    if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(0)} MB`;
    return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
  }

  function sourceLabel(entry) {
    if (entry.source === "steam") return "Steam";
    if (entry.source === "reka") return "Reka";
    return "Added";
  }
</script>

<div class="page">
  <header class="head">
    <div>
      <h1>Library</h1>
      <p class="sub">{saved.length + detected.length} {saved.length + detected.length === 1 ? "game" : "games"} ready</p>
    </div>
    <div class="head-actions">
      <Button variant="ghost" onclick={addFolder}>
        <Icon name="folder" size={15} /> Add folder
      </Button>
      <Button variant="ghost" onclick={importFromSteam} disabled={steamImport.busy}>
        {steamImport.busy ? "Scanning Steam…" : "Import from Steam"}
      </Button>
      <Button variant="ghost" onclick={onDownloads}>
        <Icon name="download" size={15} /> Downloads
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

  {#if active.length}
    <section class="block">
      <h2>Downloading</h2>
      {#each active as job (job.key)}
        <article class="row live">
          <div class="row-head">
            <h3>{job.title}</h3>
          </div>
          <DownloadStatus {job} compact />
        </article>
      {/each}
    </section>
  {/if}

  {#if saved.length}
    <section class="block">
      <h2>Ready to play</h2>
      <div class="grid">
        {#each saved as job (job.key)}
          <article class="card">
            <div class="art" aria-hidden="true">
              <Icon name="folder" size={26} strokeWidth={1.5} />
            </div>
            <div class="meta">
              <h3>{job.title}</h3>
              <p class="facts">
                {#if job.totalBytes}{formatBytes(job.totalBytes)}{/if}
                {#if job.extracted} · installed{:else} · archive{/if}
              </p>
              <p class="path" title={job.path}>{job.path}</p>
            </div>
            <div class="row-actions">
              {#if job.extracted}
                <Button onclick={() => startPlay({ folder: job.path, title: job.title, source: "reka" })}
                  disabled={playState[job.path]?.busy}>
                  {playState[job.path]?.busy ? "Starting…" : "Play"}
                </Button>
              {/if}
              <Button variant="ghost" onclick={() => onOpenGame?.({ id: job.id, title: job.title })}>
                Open
              </Button>
            </div>
            {#if playState[job.path]?.launched}
              <StatusLine tone="good">Game started. Have fun.</StatusLine>
            {:else if playState[job.path]?.error}
              <ErrorNote error={playState[job.path].error} />
            {/if}
          </article>
        {/each}
      </div>
    </section>
  {/if}

  {#if detected.length || scanning}
    <section class="block">
      <h2>
        Detected
        {#if scanning}<span class="scanning"><Icon name="refresh-cw" size={13} /> scanning…</span>{/if}
      </h2>
      <div class="grid">
        {#each detected as entry (entry.folder)}
          {@const key = entry.folder}
          <article class="card">
            <div class="art" aria-hidden="true">
              <Icon name={entry.source === "steam" ? "download" : "hard-drive"} size={26} strokeWidth={1.5} />
            </div>
            <div class="meta">
              <h3>{entry.title}</h3>
              <p class="facts">
                <Badge>{sourceLabel(entry)}</Badge>
                {#if entry.onlineFix}<Badge>Online-Fix</Badge>{/if}
              </p>
              <p class="path" title={entry.folder}>{entry.folder}</p>
            </div>
            <div class="row-actions">
              {#if entry.source !== "steam" || entry.launchUri}
                <Button onclick={() => startPlay(entry)} disabled={playState[key]?.busy}>
                  {playState[key]?.busy ? "Starting…" : "Play"}
                </Button>
              {/if}
              {#if entry.catalogId}
                <Button variant="ghost" onclick={() => onOpenGame?.({ id: entry.catalogId, title: entry.title })}>
                  Open
                </Button>
              {/if}
            </div>
            {#if playState[key]?.launched}
              <StatusLine tone="good">{entry.source === "steam" ? "Steam is launching it." : "Game started. Have fun."}</StatusLine>
            {:else if playState[key]?.error}
              <ErrorNote error={playState[key].error} />
            {/if}
          </article>
        {/each}
      </div>
    </section>
  {/if}

  {#if !saved.length && !detected.length && !active.length && !scanning}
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
    <SteamNotRunningDialog
      error={steamDialog.error}
      onClose={() => (steamDialog = null)}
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

  .block {
    margin-top: 1.2rem;
  }

  .block h2 {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin: 0 0 0.9rem;
    font-size: 1.02rem;
    font-weight: 600;
  }

  .scanning {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--text-faint);
    font-size: 0.75rem;
    font-weight: 500;
  }

  .scanning :global(svg) {
    animation: spin 1.6s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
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

  .row-head h3 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr));
    gap: 0.9rem;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 1.1rem 1.2rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: linear-gradient(180deg, var(--bg-raised), rgba(18, 21, 29, 0.4));
    transition: border-color 140ms ease;
  }

  .card:hover {
    border-color: var(--line-strong);
  }

  .art {
    display: grid;
    place-items: center;
    height: 4.2rem;
    border-radius: var(--radius-control);
    background: var(--accent-tint);
    color: var(--accent-soft);
  }

  .meta h3 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
  }

  .facts {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0.2rem 0 0;
    color: var(--text-dim);
    font-size: 0.78rem;
  }

  .path {
    margin: 0.3rem 0 0;
    color: var(--text-faint);
    font-size: 0.72rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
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
