<script>
  // The seller's page: what they can still make, the make-keys form, new keys
  // shown once, and every key they made with whether it was activated.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import ChangePassword from "./ChangePassword.svelte";
  import { sellerApi, signedOut } from "../../lib/api.js";
  import { day, rm, validateMake } from "../../lib/format.js";
  import { go } from "../../lib/router.svelte.js";

  let me = $state(null);
  let keys = $state([]);
  let loading = $state(true);
  let loadError = $state(null);

  let label = $state("");
  let count = $state("1");
  let making = $state(false);
  let makeError = $state(null);
  let made = $state([]);
  let copied = $state(false);
  let signingOut = $state(false);

  async function load() {
    loading = true;
    loadError = null;
    try {
      const m = await sellerApi("/me");
      // Keys stay locked until the seller replaces the admin's password.
      keys = m.must_change_password ? [] : (await sellerApi("/keys")).keys;
      me = m;
    } catch (thrown) {
      if (signedOut(thrown)) {
        go("/seller/signed-out", { replace: true });
        return;
      }
      loadError = thrown;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    load();
  });

  $effect(() => {
    label;
    count;
    if (makeError?.status === 400) makeError = null;
  });

  let blocked = $derived(me?.remaining === 0);

  async function make(event) {
    event.preventDefault();
    const invalid = validateMake({ label, count });
    if (invalid) {
      makeError = invalid;
      return;
    }
    making = true;
    makeError = null;
    copied = false;
    try {
      made = (await sellerApi("/keys", { method: "POST", body: { label: label.trim(), count: +count } })).keys;
      label = "";
      count = "1";
      await load();
    } catch (thrown) {
      makeError = thrown;
      // An admin reset while the page was open: show the password form.
      if (thrown?.code === "password_change_required") await load();
    } finally {
      making = false;
    }
  }

  async function copyAll() {
    try {
      await navigator.clipboard.writeText(made.map((k) => k.key).join("\n"));
      copied = true;
    } catch {
      copied = false;
    }
  }

  async function signOut() {
    signingOut = true;
    try {
      await sellerApi("/session", { method: "DELETE" });
    } catch {
      // The cookie is cleared either way.
    }
    go("/seller/signed-out");
  }
</script>

<div class="frame">
  <header class="top">
    <span class="brand">Reka seller</span>
    {#if me}<span class="who">{me.name}</span>{/if}
    <button class="out" disabled={signingOut} onclick={signOut}>{signingOut ? "Signing out…" : "Sign out"}</button>
  </header>

  {#if loading && !me}
    <p class="dim mt-6">Loading…</p>
  {:else if loadError && !me}
    <ErrorNote error={loadError} onRetry={load} />
  {:else if me?.must_change_password}
    <ChangePassword onChanged={load} />
  {:else if me}
    <div class="stats">
      <div class="stat">
        <span class="n">{me.remaining ?? "No limit"}</span>
        <span class="label">{me.free ? "keys left this month" : "keys left to make"}</span>
      </div>
      {#if !me.free}
        <div class="stat"><span class="n">{rm(me.price_sen)}</span><span class="label">per key</span></div>
      {/if}
      {#if me.monthly_cap}
        <div class="stat">
          <span class="n">{me.made_this_month} / {me.monthly_cap}</span><span class="label">made this month</span>
        </div>
      {/if}
    </div>

    <Card class="mt-5">
      <h2>Make keys</h2>
      {#if blocked}
        <p class="dim">
          {me.free
            ? "You have made all your keys for this month. The limit resets on the 1st."
            : "You have no keys left. Pay for more on Discord or Telegram, and the admin adds them here."}
        </p>
      {:else}
        <form class="form" onsubmit={make}>
          <div class="wide"><Field id="label" label="Who it's for" placeholder="Buyer's Discord name" bind:value={label} /></div>
          <Field id="count" label="How many" hint="1 to 10" bind:value={count} />
          <div class="submit"><Button type="submit" disabled={making}>{making ? "Making…" : "Make"}</Button></div>
        </form>
        <p class="note">Each key works on one PC, for life. Only the admin can reset a key's PC.</p>
      {/if}
      <ErrorNote error={makeError} />
      {#if made.length}
        <div class="made">
          <p class="made-head">
            {made.length} new key{made.length === 1 ? "" : "s"}. Copy now: this is the only time they are shown.
            <button class="copy" onclick={copyAll}>{copied ? "Copied" : "Copy all"}</button>
          </p>
          <pre>{made.map((k) => k.key).join("\n")}</pre>
        </div>
      {/if}
    </Card>

    <h2 class="mt-6">Your keys</h2>
    {#if !keys.length}
      <p class="dim">No keys yet.</p>
    {:else}
      <table>
        <thead><tr><th>ID</th><th>Status</th><th>For</th><th>Made</th><th>Activated</th></tr></thead>
        <tbody>
          {#each keys as k (k.id)}
            <tr>
              <td>#{k.id}</td>
              <td><Badge status={k.status} /></td>
              <td>{k.label}</td>
              <td>{day(k.created_at)}</td>
              <td>{day(k.redeemed_at)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}
</div>

<style>
  .frame {
    max-width: 60rem;
    margin: 0 auto;
    padding: 0 1.5rem 3rem;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 1rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .brand {
    font-weight: 700;
  }

  .who {
    flex: 1;
    color: var(--text-dim);
  }

  .out {
    padding: 0.35rem 0.75rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--text-dim);
  }

  .dim {
    color: var(--text-dim);
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    margin-top: 1.5rem;
  }

  .stat {
    display: flex;
    flex-direction: column;
    padding: 0.8rem 1rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
  }

  .n {
    font-size: 1.4rem;
    font-weight: 700;
  }

  .label {
    color: var(--text-faint);
    font-size: 0.8rem;
  }

  .form {
    display: grid;
    grid-template-columns: 2fr 1fr auto;
    gap: 0.75rem;
    align-items: start;
    margin-top: 1rem;
  }

  .submit {
    padding-top: 1.55rem;
  }

  .note {
    margin: 0.6rem 0 0;
    color: var(--text-faint);
    font-size: 0.8rem;
  }

  .made {
    margin-top: 1rem;
    padding: 0.8rem 1rem;
    border: 1px solid var(--ok-line);
    border-radius: var(--radius);
    background: var(--ok-tint);
  }

  .made-head {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin: 0;
  }

  .copy {
    padding: 0.2rem 0.6rem;
    border: 1px solid var(--ok-line);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--ok);
  }

  pre {
    margin: 0.6rem 0 0;
    font-family: var(--mono);
    font-size: 0.9rem;
    user-select: all;
  }

  table {
    width: 100%;
    margin-top: 0.8rem;
    border-collapse: collapse;
    font-size: 0.86rem;
  }

  th {
    padding: 0.5rem;
    border-bottom: 1px solid var(--line);
    color: var(--text-faint);
    font-weight: 550;
    text-align: left;
  }

  td {
    padding: 0.55rem 0.5rem;
    border-bottom: 1px solid var(--line-soft);
    overflow-wrap: anywhere;
  }

  @media (max-width: 760px) {
    .form {
      grid-template-columns: 1fr;
    }

    .submit {
      padding-top: 0;
    }
  }
</style>
