<script>
  import StepHead from "./StepHead.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { covers, normalizePath } from "../../lib/exclusion.js";

  // Step 3, Windows only. `excludedFolder` and the in-flight `excluding` flag stay
  // in Onboarding: the review step reports the folder, and the footer disables
  // Continue while a UAC prompt is open. The two derived checks live here because
  // only this step reads them.
  let {
    effectiveFolder = "",
    excludedFolder = "",
    excluding = false,
    checkedNone = false,
    exclusionError = null,
    addExclusion,
    lookUpExclusion,
  } = $props();

  let excluded = $derived(covers(excludedFolder, effectiveFolder));
  let excludedAbove = $derived(
    excluded && normalizePath(excludedFolder) !== normalizePath(effectiveFolder),
  );
</script>

<StepHead title="Antivirus exclusion" tag="Optional" />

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

<style>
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

  .note {
    margin: 0.9rem 0 0;
    color: var(--text-faint);
    font-size: 0.78rem;
    line-height: 1.45;
  }
</style>
