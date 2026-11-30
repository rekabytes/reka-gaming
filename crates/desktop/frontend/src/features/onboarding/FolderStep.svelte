<script>
  import StepHead from "./StepHead.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";

  // Step 2: which drive games go on. The list comes from the backend, so this
  // never guesses a drive letter or a mount point. Choosing "Type a path…" or
  // browsing both stay in Onboarding, because `next` has to check the path
  // before the step may advance.
  let {
    options = [],
    folderLoading = false,
    folderError = null,
    folder = $bindable(""),
    custom = $bindable(""),
    usingCustom = false,
    platform = { os: "", label: "", arch: "" },
    picking = false,
    browse,
    loadFolders,
  } = $props();

</script>

{#if folderLoading}
  <Delayed when={folderLoading}><StatusLine tone="wait">Looking at your drives…</StatusLine></Delayed>
{:else if folderError}
  <ErrorNote error={folderError} onRetry={loadFolders} retryLabel="Look again" />
{:else}
  <StepHead title="Install games to" tag={platform.label || "This machine"} />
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

<style>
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

  @media (max-width: 900px) {
    .picker-row {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
