<script>
  // Keys: counts, the create form, new keys shown once, and every key with
  // the account that used it.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import Badge from "../../lib/ui/Badge.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { api } from "../../lib/api.js";
  import { day, expiry, who, validateCreate } from "../../lib/format.js";
  import { link } from "../../lib/router.svelte.js";

  let overview = $state(null);
  let keys = $state([]);
  let loading = $state(true);
  let loadError = $state(null);
  let q = $state("");

  let label = $state("");
  let count = $state("1");
  let days = $state("");
  let devices = $state("1");
  let creating = $state(false);
  let createError = $state(null);
  let made = $state([]);
  let copied = $state(false);

  async function load() {
    loading = true;
    loadError = null;
    try {
      const query = q.trim() ? "?q=" + encodeURIComponent(q.trim()) : "";
      const [o, k] = await Promise.all([api("/overview"), api("/keys" + query)]);
      overview = o;
      keys = k.keys;
    } catch (thrown) {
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
    days;
    devices;
    if (createError?.status === 400) createError = null;
  });

  async function create(event) {
    event.preventDefault();
    const invalid = validateCreate({ label, count, days, devices });
    if (invalid) {
      createError = invalid;
      return;
    }
    creating = true;
    createError = null;
    copied = false;
    try {
      const body = { label: label.trim(), count: +count, devices: +devices };
      if (days.trim()) body.days = +days;
      const reply = await api("/keys", { method: "POST", body });
      made = reply.keys;
      label = "";
      await load();
    } catch (thrown) {
      createError = thrown;
    } finally {
      creating = false;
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

  function search(event) {
    event.preventDefault();
    load();
  }

  const STATS = ["unused", "active", "expired", "revoked"];
</script>

<div class="head">
  <h1>Keys</h1>
  {#if overview}
    <p class="dim">
      {overview.users} accounts, {overview.banned} banned, {overview.alerts_7d} sharing alerts this week. Activation is
      {overview.activation_required ? "required" : "off (REKA_ACTIVATION_REQUIRED is false)"}.
    </p>
  {/if}
</div>

{#if overview}
  <div class="stats">
    {#each STATS as s}
      <div class="stat"><span class="n">{overview.keys[s]}</span><Badge status={s} /></div>
    {/each}
  </div>
{/if}

<Card class="mt-5">
  <h2>Create keys</h2>
  <form class="form" onsubmit={create}>
    <div class="wide"><Field id="label" label="Label" placeholder="Discord giveaway" bind:value={label} /></div>
    <Field id="count" label="How many" bind:value={count} />
    <Field id="days" label="Days after use" hint="Empty: never expires" bind:value={days} />
    <Field id="devices" label="PCs per key" hint="1 locks the key to one PC" bind:value={devices} />
    <div class="submit"><Button type="submit" disabled={creating}>{creating ? "Creating…" : "Create"}</Button></div>
  </form>
  <ErrorNote error={createError} />
  {#if made.length}
    <div class="made">
      <p class="made-head">
        {made.length} new key{made.length === 1 ? "" : "s"}. This is the only time they are shown.
        <button class="copy" onclick={copyAll}>{copied ? "Copied" : "Copy all"}</button>
      </p>
      <pre>{made.map((k) => k.key).join("\n")}</pre>
    </div>
  {/if}
</Card>

<form class="search" onsubmit={search}>
  <input aria-label="Search keys" placeholder="Search by status, label, email or seller" bind:value={q} />
  <Button variant="ghost" type="submit">Search</Button>
</form>

{#if loading && !keys.length}
  <p class="dim">Loading keys…</p>
{:else if loadError}
  <ErrorNote error={loadError} onRetry={load} />
{:else if !keys.length}
  <p class="dim">{q.trim() ? "No keys match." : "No keys yet. Create some above."}</p>
{:else}
  <table>
    <thead>
      <tr><th>ID</th><th>Status</th><th>Label</th><th>Made by</th><th>Used by</th><th>Activated</th><th>Expires</th><th>PCs</th></tr>
    </thead>
    <tbody>
      {#each keys as k (k.id)}
        <tr>
          <td><a href="/keys/{k.id}" onclick={link}>#{k.id}</a></td>
          <td><Badge status={k.status} /></td>
          <td>{k.label}</td>
          <td>{k.seller ?? "You"}</td>
          <td>{who(k)}</td>
          <td>{day(k.redeemed_at)}</td>
          <td>{expiry(k)}</td>
          <td>{k.devices}/{k.max_devices}</td>
        </tr>
      {/each}
    </tbody>
  </table>
{/if}

<style>
  .head .dim {
    margin: 0.3rem 0 0;
  }

  .dim {
    color: var(--text-dim);
  }

  .stats {
    display: flex;
    gap: 0.75rem;
    margin-top: 1rem;
  }

  .stat {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 0.9rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
  }

  .n {
    font-size: 1.2rem;
    font-weight: 700;
  }

  .form {
    display: grid;
    grid-template-columns: 2fr 1fr 1fr 1fr auto;
    gap: 0.75rem;
    align-items: start;
    margin-top: 1rem;
  }

  .submit {
    padding-top: 1.55rem;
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

  .search {
    display: flex;
    gap: 0.5rem;
    margin: 1.5rem 0 1rem;
  }

  .search input {
    flex: 1;
    padding: 0.55rem 0.75rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text);
  }

  table {
    width: 100%;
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

  a {
    color: var(--accent-soft);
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
