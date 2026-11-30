<script>
  import StepHead from "./StepHead.svelte";
  import { describeDeps, describeExclusion } from "./steps.js";

  // Last step. Every value here already exists in Onboarding's state, so this
  // file only lays it out. The antivirus row appears only on Windows, where
  // stepsFor() includes that step.
  let {
    steps = [],
    choice = "",
    effectiveFolder = "",
    excludedFolder = "",
    platform = { os: "", label: "", arch: "" },
  } = $props();
</script>

<StepHead title="Ready to finish" />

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

<style>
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

  @media (max-width: 900px) {
    .review dt {
      width: 6.5rem;
    }
  }
</style>
