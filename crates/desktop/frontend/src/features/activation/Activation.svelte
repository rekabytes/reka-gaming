<script>
  // The screen before the tabs when the server asks for an activated account:
  // sign in with Reka Bytes, then enter the key an admin gave you.
  import Screen from "../../lib/ui/Screen.svelte";
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import StatusLine from "../../lib/ui/StatusLine.svelte";
  import Delayed from "../../lib/ui/Delayed.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { invoke } from "../../lib/ipc.js";
  import { report, toAppError } from "../../lib/errors.js";
  import { stage, validateKey } from "../../lib/activation.js";

  let { gate, onChange } = $props();

  let step = $derived(stage(gate));
  let key = $state("");
  let busy = $state(false);
  let signingIn = $state(false);
  let error = $state(null);
  // Set when Cancel was pressed, so that result is not shown as a failure.
  let cancelled = false;

  // Clear a complaint about the key as soon as the user edits it.
  $effect(() => {
    key;
    if (error?.code === "invalid-input") error = null;
  });

  async function signIn() {
    error = null;
    signingIn = true;
    try {
      await invoke("account_sign_in");
      onChange?.();
    } catch (thrown) {
      const shaped = toAppError(thrown);
      if (shaped.code !== "cancelled" || !cancelled) error = report(shaped, "activation-sign-in");
    } finally {
      signingIn = false;
      cancelled = false;
    }
  }

  function cancelSignIn() {
    cancelled = true;
    invoke("account_cancel_sign_in").catch(() => {});
  }

  async function activate() {
    const invalid = validateKey(key);
    if (invalid) {
      error = invalid;
      return;
    }
    error = null;
    busy = true;
    try {
      await invoke("account_activate", { key });
      key = "";
      onChange?.();
    } catch (thrown) {
      error = report(toAppError(thrown), "activation-key");
    } finally {
      busy = false;
    }
  }

  async function switchAccount() {
    error = null;
    try {
      await invoke("account_sign_out");
      onChange?.();
    } catch (thrown) {
      error = report(toAppError(thrown), "activation-sign-out");
    }
  }

  async function retry() {
    error = null;
    busy = true;
    try {
      await onChange?.();
    } finally {
      busy = false;
    }
  }
</script>

<Screen>
  <div class="inner">
    <p class="mb-3.5 text-[0.72rem] font-semibold uppercase tracking-[0.14em] text-accent-soft">
      Activate Reka
    </p>

    {#if step === "checking"}
      <h1>Checking your account</h1>
      <Delayed when={true}><StatusLine tone="wait">Asking the Reka server…</StatusLine></Delayed>
    {:else if step === "offline"}
      <h1>Reka needs to go online</h1>
      <p class="lede">
        Reka checks your activation at least once a week. It could not reach its server for
        more than 7 days.
      </p>
      <div class="mt-6">
        <Button disabled={busy} onclick={retry}>{busy ? "Checking…" : "Try again"}</Button>
      </div>
    {:else if step === "banned"}
      <h1>Reka is blocked for this account</h1>
      <p class="lede">{gate.banned}</p>
      <p class="dim">Contact the Reka admin if you think this is a mistake.</p>
      <div class="mt-6 flex gap-2.5">
        <Button disabled={busy} onclick={retry}>{busy ? "Checking…" : "Check again"}</Button>
        <Button variant="ghost" disabled={busy} onclick={switchAccount}>Use another account</Button>
      </div>
    {:else if step === "blocked"}
      <h1>Your key is in use on another PC</h1>
      <p class="lede">
        Signed in as {gate.me.email || gate.me.name}. Your key works on {gate.me.activation?.max_devices === 1
          ? "one PC"
          : `${gate.me.activation?.max_devices ?? 1} PCs`}, and this is not one of them.
      </p>
      <p class="dim">
        Changed computers? Ask the Reka admin to move your key to this PC, then press Check again.
      </p>
      <div class="mt-6 flex gap-2.5">
        <Button disabled={busy} onclick={retry}>{busy ? "Checking…" : "Check again"}</Button>
        <Button variant="ghost" disabled={busy} onclick={switchAccount}>Use another account</Button>
      </div>
    {:else if step === "sign-in"}
      <h1>Sign in to start</h1>
      <p class="lede">Sign in with your Reka Bytes account, through Google or GitHub.</p>
      <div class="mt-6 flex gap-2.5">
        {#if signingIn}
          <Button variant="ghost" onclick={cancelSignIn}>Cancel</Button>
        {:else}
          <Button onclick={signIn}>Sign in with Reka Bytes</Button>
        {/if}
      </div>
      {#if signingIn}
        <StatusLine tone="wait">Finish signing in in your browser.</StatusLine>
      {/if}
    {:else if step === "key"}
      <h1>Enter your key</h1>
      <p class="lede">
        Signed in as {gate.me.email || gate.me.name}. Enter the activation key you were given.
        It works on this account only.
      </p>
      <Card class="mt-6">
        <form
          onsubmit={(event) => {
            event.preventDefault();
            activate();
          }}
        >
          <Field
            id="activation-key"
            label="Activation key"
            placeholder="REKA-XXXX-XXXX-XXXX-XXXX"
            autocomplete="off"
            bind:value={key}
          />
          <div class="mt-4 flex gap-2.5">
            <Button type="submit" disabled={busy}>{busy ? "Checking…" : "Activate"}</Button>
            <Button variant="ghost" disabled={busy} onclick={switchAccount}>Use another account</Button>
          </div>
        </form>
      </Card>
      {#if gate.me.activation === null && gate.offline}
        <p class="dim">Reka could not reach its server. You can still type the key and try.</p>
      {/if}
    {/if}

    {#if error}
      <ErrorNote {error} />
    {/if}
  </div>
</Screen>

<style>
  .inner {
    width: 100%;
    max-width: 30rem;
    margin: auto;
  }

  .lede {
    margin: 1rem 0 0;
    color: var(--text-dim);
    font-size: 0.95rem;
  }

  .dim {
    margin: 0.8rem 0 0;
    color: var(--text-faint);
    font-size: 0.8rem;
  }
</style>
