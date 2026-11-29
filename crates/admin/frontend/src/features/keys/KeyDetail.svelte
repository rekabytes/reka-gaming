<script>
  // One key: who redeemed it, their signed-in PCs, and Revoke.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { api } from "../../lib/api.js";
  import { day, moment, expiry, who } from "../../lib/format.js";
  import { link } from "../../lib/router.svelte.js";

  let { id } = $props();
  let data = $state(null);
  let error = $state(null);
  let confirming = $state(false);
  let revoking = $state(false);
  let revokeError = $state(null);

  async function load() {
    error = null;
    try {
      data = await api(`/keys/${id}`);
    } catch (thrown) {
      error = thrown;
    }
  }
  $effect(() => {
    load();
  });

  async function revoke() {
    revoking = true;
    revokeError = null;
    try {
      await api(`/keys/${id}/revoke`, { method: "POST", body: {} });
      confirming = false;
      await load();
    } catch (thrown) {
      revokeError = thrown;
    } finally {
      revoking = false;
    }
  }
</script>

<p><a href="/keys" onclick={link}>Back to keys</a></p>

{#if error}
  <ErrorNote {error} onRetry={error.status === 404 ? null : load} />
{:else if !data}
  <p class="dim">Loading…</p>
{:else}
  {@const k = data.key}
  <div class="title">
    <h1>Key #{k.id}</h1>
    <Badge status={k.status} />
  </div>
  <Card class="mt-5">
    <dl>
      <dt>Label</dt><dd>{k.label}</dd>
      <dt>Created</dt><dd>{day(k.created_at)}</dd>
      <dt>Used by</dt><dd>{who(k)}</dd>
      <dt>Activated</dt><dd>{day(k.redeemed_at)}</dd>
      <dt>Expires</dt><dd>{expiry(k)}</dd>
      <dt>PCs</dt><dd>{k.redeemed_at ? k.devices : 0} of {k.max_devices}</dd>
    </dl>
  </Card>

  <h2 class="mt-6">Signed-in PCs</h2>
  {#if data.devices.length}
    <ul class="devices">
      {#each data.devices as d}
        <li><span>{d.name}</span><span class="dim">last seen {moment(d.last_active)}</span></li>
      {/each}
    </ul>
  {:else}
    <p class="dim">{k.redeemed_at ? "No PC is signed in to this account now." : "Nobody has used this key yet."}</p>
  {/if}

  {#if k.status !== "revoked"}
    <div class="mt-6">
      {#if confirming}
        <p>Revoke key #{k.id}? {k.redeemed_at ? "The account stays signed in but the app locks on its next check." : "Nobody can use it after this."}</p>
        <div class="flex gap-2.5">
          <Button disabled={revoking} onclick={revoke}>{revoking ? "Revoking…" : "Revoke"}</Button>
          <Button variant="ghost" disabled={revoking} onclick={() => (confirming = false)}>Keep</Button>
        </div>
      {:else}
        <Button variant="ghost" onclick={() => (confirming = true)}>Revoke…</Button>
      {/if}
      <ErrorNote error={revokeError} />
    </div>
  {/if}
{/if}

<style>
  .title {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  dl {
    display: grid;
    grid-template-columns: 8rem 1fr;
    gap: 0.5rem 1rem;
    margin: 0;
  }

  dt {
    color: var(--text-faint);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .devices {
    margin: 0.75rem 0 0;
    padding: 0;
    list-style: none;
  }

  .devices li {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .dim {
    color: var(--text-dim);
  }

  a {
    color: var(--accent-soft);
  }
</style>
