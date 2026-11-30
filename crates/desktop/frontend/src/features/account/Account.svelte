<script module>
  // The Wine check result, kept while Reka runs so the Account tab does not
  // check again on every visit.
  let engineCache = null;
</script>

<script>
  // Account tab: the Reka Bytes sign-in, then this machine's setup. Library
  // folder, appearance, version, and the one destructive action (reset setup)
  // behind a confirm.
  import Button from "../../lib/ui/Button.svelte";
  import Card from "../../lib/ui/Card.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import { bytes, GB } from "../../lib/format.js";
  import { invoke } from "../../lib/ipc.js";
  import { pickFolder } from "../../lib/folderPicker.js";
  import { report, toAppError } from "../../lib/errors.js";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { useTheme } from "../../lib/theme.svelte.js";
  import { activationText } from "../../lib/activation.js";
  import { loadExcluded, covers, normalizePath, exclude, removeExclusion, checkExclusion } from "../../lib/exclusion.js";

  let { status, platform, libraryFolder, gate = null, onFolderChange, onAccountChange, onResetSetup } =
    $props();
  const theme = useTheme();

  let error = $state(null);
  let checking = $state(false);
  let freeBytes = $state(null);
  let confirmingReset = $state(false);

  // macOS Windows engine: shown only on macOS, with the exact install command.
  let engine = $state(engineCache);
  $effect(() => {
    if (platform?.os !== "macos" || engineCache) return;
    invoke("engine_status")
      .then((e) => (engine = engineCache = e))
      .catch(() => (engine = null));
  });

  async function changeFolder() {
    error = null;
    checking = true;
    try {
      const picked = await pickFolder(libraryFolder || "");
      if (picked === null) return; // Cancelled is not a failure.
      const checked = await invoke("check_folder", { path: picked });
      onFolderChange?.(checked.path);
      freeBytes = checked.freeBytes ?? null;
    } catch (thrown) {
      error = report(toAppError(thrown), "account-folder");
    } finally {
      checking = false;
    }
  }

  // Show free space for the current folder on first render.
  $effect(() => {
    if (!libraryFolder) return;
    invoke("check_folder", { path: libraryFolder })
      .then((checked) => (freeBytes = checked.freeBytes ?? null))
      .catch(() => (freeBytes = null));
  });

  // Windows Defender exclusion for the library folder. lib/exclusion.js
  // remembers it, because Windows shows the list only to an administrator.
  let excludedFolder = $state(loadExcluded());
  let excluding = $state(false);
  let exclusionError = $state(null);
  // Set after a check that found nothing, so the user knows it ran.
  let checkedNone = $state(false);
  let excluded = $derived(covers(excludedFolder, libraryFolder));
  // The exclusion is on a folder above the library, which the user made in
  // Windows Security. Reka leaves that one for them to manage.
  let excludedAbove = $derived(excluded && normalizePath(excludedFolder) !== normalizePath(libraryFolder));

  async function runExclusion(work) {
    exclusionError = null;
    checkedNone = false;
    excluding = true;
    try {
      await work();
    } catch (thrown) {
      exclusionError = report(toAppError(thrown), "account-exclusion");
    } finally {
      excluding = false;
    }
  }

  const addExclusion = () => runExclusion(async () => (excludedFolder = await exclude(libraryFolder)));
  const dropExclusion = () => runExclusion(async () => (excludedFolder = await removeExclusion(excludedFolder)));
  const lookUpExclusion = () =>
    runExclusion(async () => {
      const found = await checkExclusion(libraryFolder);
      if (found) excludedFolder = found;
      else checkedNone = true;
    });

  // Reka Bytes sign-in. The browser does the sign-in; Rust waits for it and
  // keeps the tokens. The UI only ever sees the profile. App owns the gate and
  // reloads it through onAccountChange, so the lock follows a sign-out.
  let me = $derived(gate?.me ?? null);
  let accountLoading = $derived(gate === null);
  let signingIn = $state(false);
  let accountError = $state(null);
  // Set when Cancel was pressed, so the cancelled result is not shown as a failure.
  let cancelled = false;

  async function signIn() {
    accountError = null;
    signingIn = true;
    try {
      await invoke("account_sign_in");
      await onAccountChange?.();
    } catch (thrown) {
      const shaped = toAppError(thrown);
      // Pressing Cancel is not a failure worth a red note.
      if (shaped.code !== "cancelled" || !cancelled) accountError = report(shaped, "account-sign-in");
    } finally {
      signingIn = false;
      cancelled = false;
    }
  }

  function cancelSignIn() {
    cancelled = true;
    invoke("account_cancel_sign_in").catch(() => {});
  }

  async function signOut() {
    accountError = null;
    try {
      await invoke("account_sign_out");
      await onAccountChange?.();
    } catch (thrown) {
      accountError = report(toAppError(thrown), "account-sign-out");
    }
  }

  // A large game plus its extraction needs tens of GB. Warn before the user
  // commits to a drive that cannot hold it.
  const LOW_FREE = 30 * GB;

  let freeText = $derived.by(() => {
    if (typeof freeBytes !== "number") return "";
    return `${bytes(freeBytes)} free`;
  });
</script>

<div class="page">
  <header class="head">
    <h1>Account</h1>
    <p class="sub">Your Reka Bytes account and this machine's setup</p>
  </header>

  <div class="stack">
    <Card>
      <div class="row">
        <span class="row-ico" aria-hidden="true"><Icon name="user" size={18} /></span>
        <div class="row-body">
          <h2>Reka Bytes account</h2>
          {#if accountLoading}
            <Delayed when={accountLoading}><StatusLine tone="wait">Checking sign-in…</StatusLine></Delayed>
          {:else if me}
            <p class="value">{me.name || me.email || "Signed in"}</p>
            {#if me.name && me.email}<p class="dim">{me.email}</p>{/if}
            {#if me.activation && me.device_blocked}
              <p class="dim">Your key is bound to another PC.</p>
            {:else if me.activation}
              <StatusLine tone="good">{activationText(me.activation)}</StatusLine>
            {:else if gate?.required}
              <p class="dim">Not activated yet.</p>
            {/if}
            {#if gate?.offline}
              <p class="dim">Offline. This is the account Reka saved last.</p>
            {/if}
          {:else if signingIn}
            <StatusLine tone="wait">Finish signing in in your browser.</StatusLine>
          {:else}
            <p class="value">Sign in with Google or GitHub through Reka Bytes.</p>
          {/if}
        </div>
        {#if accountLoading}
          <!-- No button until we know which one to show. -->
        {:else if me}
          <Button variant="ghost" onclick={signOut}>Sign out</Button>
        {:else if signingIn}
          <Button variant="ghost" onclick={cancelSignIn}>Cancel</Button>
        {:else}
          <Button onclick={signIn}>Sign in</Button>
        {/if}
      </div>
      {#if accountError}
        <ErrorNote error={accountError} onRetry={me ? null : signIn} retryLabel="Sign in again" />
      {/if}
    </Card>

    <Card>
      <div class="row">
        <span class="row-ico" aria-hidden="true"><Icon name="folder" size={18} /></span>
        <div class="row-body">
          <h2>Library folder</h2>
          <p class="value">{libraryFolder || "Not chosen yet"}</p>
          {#if freeText}
            <p class="dim" class:low={freeBytes < LOW_FREE}>
              {freeText}{freeBytes < LOW_FREE ? " — low, games may not fit" : ""}
            </p>
          {/if}
        </div>
        <Button variant="ghost" disabled={checking} onclick={changeFolder}>
          {checking ? "Checking…" : "Change"}
        </Button>
      </div>
      {#if error}<ErrorNote {error} />{/if}
    </Card>

    {#if platform?.os === "windows"}
      <Card>
        <div class="row">
          <span class="row-ico" aria-hidden="true"><Icon name="folder" size={18} /></span>
          <div class="row-body">
            <h2>Antivirus exclusion</h2>
            {#if excludedAbove}
              <StatusLine tone="good">Windows Security skips {excludedFolder}, which holds the library folder.</StatusLine>
              <p class="dim">You added this one in Windows Security, so change it there.</p>
            {:else if excluded}
              <StatusLine tone="good">Windows Security skips the library folder.</StatusLine>
            {:else}
              <p class="value">
                Windows Security sometimes flags game files by mistake and deletes them during a
                download. Excluding the library folder stops that.
              </p>
            {/if}
            {#if excludedFolder && !excluded}
              <p class="dim">The exclusion is still on {excludedFolder}, your previous folder.</p>
            {/if}
            {#if checkedNone}
              <p class="dim">Windows Security has no exclusion for this folder yet.</p>
            {:else if !excludedFolder}
              <p class="dim">Already added it in Windows Security? Check reads the list once.</p>
            {/if}
            {#if !excludedAbove}
              <p class="dim">Windows asks for administrator approval each time.</p>
            {/if}
          </div>
          {#if excludedAbove}
            <!-- The user's own exclusion. Nothing for Reka to do. -->
          {:else if excluded}
            <Button variant="ghost" disabled={excluding} onclick={dropExclusion}>
              {excluding ? "Waiting…" : "Remove"}
            </Button>
          {:else if excludedFolder}
            <Button variant="ghost" disabled={excluding} onclick={dropExclusion}>
              {excluding ? "Waiting…" : "Remove old"}
            </Button>
          {:else}
            <div class="flex shrink-0 gap-2">
              <Button variant="ghost" disabled={excluding || !libraryFolder} onclick={lookUpExclusion}>
                Check
              </Button>
              <Button variant="ghost" disabled={excluding || !libraryFolder} onclick={addExclusion}>
                {excluding ? "Waiting…" : "Exclude"}
              </Button>
            </div>
          {/if}
        </div>
        {#if exclusionError}<ErrorNote error={exclusionError} />{/if}
      </Card>
    {/if}

    <Card>
      <div class="row">
        <span class="row-ico" aria-hidden="true"><Icon name="moon" size={18} /></span>
        <div class="row-body">
          <h2>Appearance</h2>
          <p class="value">Dark</p>
          <p class="dim">More themes later. Current: {theme.name}.</p>
        </div>
        <Badge mono>dark</Badge>
      </div>
    </Card>

    {#if platform?.os === "macos"}
      <Card>
        <div class="row">
          <span class="row-ico" aria-hidden="true"><Icon name="play" size={18} /></span>
          <div class="row-body">
            <h2>Windows engine</h2>
            {#if engine?.available}
              <StatusLine tone="good">Wine {engine.wineVersion} is installed. Windows games can launch.</StatusLine>
            {:else if engine}
              <p class="value">Wine runs Windows games on this Mac. Install it once:</p>
              <code class="cmd">{engine.installHint}</code>
            {:else}
              <Delayed when={!engine}><StatusLine tone="wait">Checking for Wine…</StatusLine></Delayed>
            {/if}
          </div>
        </div>
      </Card>
    {/if}

    <Card>
      <div class="row">
        <span class="row-ico" aria-hidden="true"><Icon name="info" size={18} /></span>
        <div class="row-body">
          <h2>About Reka</h2>
          <p class="value">
            {#if status?.version}Version {status.version}{:else}Version unknown{/if}
            {#if platform?.label} · {platform.label}{#if platform.arch} ({platform.arch}){/if}{/if}
          </p>
          {#if status?.ready}
            <StatusLine tone="good">Core ready</StatusLine>
          {/if}
        </div>
      </div>
    </Card>

    <Card>
      <div class="row">
        <span class="row-ico" aria-hidden="true"><Icon name="refresh-cw" size={18} /></span>
        <div class="row-body">
          <h2>Reset setup</h2>
          <p class="dim">Runs onboarding again. Downloaded games are not deleted.</p>
        </div>
        {#if confirmingReset}
          <div class="confirm">
            <Button variant="ghost" onclick={() => (confirmingReset = false)}>Keep</Button>
            <Button onclick={() => { confirmingReset = false; onResetSetup?.(); }}>Reset</Button>
          </div>
        {:else}
          <Button variant="ghost" onclick={() => (confirmingReset = true)}>Reset…</Button>
        {/if}
      </div>
    </Card>
  </div>
</div>

<style>
  .page {
    width: 100%;
    max-width: 44rem;
    margin: 0 auto;
    padding: 0 2rem calc(2rem + var(--nav-h, 4.4rem));
  }

  .head {
    padding: 0.9rem 0 1rem;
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

  .stack {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    margin-top: 0.6rem;
  }

  .row {
    display: flex;
    align-items: flex-start;
    gap: 0.9rem;
  }

  .row-ico {
    display: grid;
    place-items: center;
    width: 2.3rem;
    height: 2.3rem;
    flex: none;
    border-radius: var(--radius-control);
    background: var(--accent-tint);
    color: var(--accent-soft);
  }

  .row-body {
    flex: 1;
    min-width: 0;
  }

  .row-body h2 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
  }

  .cmd {
    display: block;
    margin-top: 0.5rem;
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--bg);
    font-size: 0.78rem;
    overflow-wrap: anywhere;
    user-select: all;
  }

  .value {
    margin: 0.3rem 0 0;
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }

  .dim {
    margin: 0.25rem 0 0;
    color: var(--text-faint);
    font-size: 0.78rem;
  }

  .dim.low {
    color: var(--warn);
  }

  .confirm {
    display: flex;
    gap: 0.5rem;
  }
</style>