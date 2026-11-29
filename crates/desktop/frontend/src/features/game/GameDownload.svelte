<script>
  import Button from "../../lib/ui/Button.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import { downloads, downloadGame, cancelGame, isActive, jobKey } from "../downloads/jobs.svelte.js";
  import DownloadStatus from "../downloads/DownloadStatus.svelte";

  let { id, title, steamAppId, downloadReady, libraryFolder, onDownloads } = $props();
  let job = $derived(downloads.get(jobKey(id)));
  let running = $derived(isActive(job));

  function start() {
    if (running || !libraryFolder || !downloadReady) return;
    // The appId goes with the job: a download that is not extracted writes no
    // sidecar, and the Library would then have no way to find its art.
    downloadGame({ id, title, folder: libraryFolder, steamAppId });
    onDownloads();
  }

</script>

{#if downloadReady}
  <p class="folder">{libraryFolder ? `Library folder: ${libraryFolder}` : "Choose a library folder during setup to download."}</p>
  <div class="actions">
    {#if running}
      <Button variant="ghost" disabled={job?.cancelling} onclick={() => cancelGame(id)}>
        {job?.cancelling ? "Cancelling…" : "Cancel"}
      </Button>
    {:else}
      <Button onclick={start} disabled={!libraryFolder || job?.state === "extracting"}>
        {job?.state === "extracting" ? "Extracting…" : "Download"}
      </Button>
    {/if}
  </div>
  <DownloadStatus {job} compact />
{:else}
  <StatusLine>Reka cannot download this game yet. Its links are on hosts Reka does not support.</StatusLine>
{/if}

<style>
  .folder {
    margin: 0.7rem 0 0;
    color: var(--text-dim);
    overflow-wrap: anywhere;
    font-size: 0.82rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.7rem;
    margin-top: 0.8rem;
  }
</style>
