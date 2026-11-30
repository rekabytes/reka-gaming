<script>
  // Sellers: add resellers and the free seller, record what they paid as a
  // top-up, change their price or cap, and turn them off. Payments happen on
  // Discord or Telegram; this page only records them.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { api } from "../../lib/api.js";
  import { rm, toSen, limitText, validateSeller, validateTopup } from "../../lib/format.js";

  let sellers = $state([]);
  let loading = $state(true);
  let loadError = $state(null);

  // Add form.
  let username = $state("");
  let name = $state("");
  let password = $state("");
  let price = $state("20");
  let cap = $state("");
  let adding = $state(false);
  let addError = $state(null);
  let added = $state(null);

  // The one row being topped up or edited: { id, mode }.
  let open = $state(null);
  let busy = $state(false);
  let rowError = $state(null);
  let topKeys = $state("10");
  let topPaid = $state("");
  let topNote = $state("");
  let editName = $state("");
  let editPrice = $state("");
  let editCap = $state("");
  let editPassword = $state("");

  async function load() {
    loading = true;
    loadError = null;
    try {
      sellers = (await api("/sellers")).sellers;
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
    username;
    name;
    password;
    price;
    cap;
    if (addError?.status === 400) addError = null;
  });

  $effect(() => {
    topKeys;
    topPaid;
    topNote;
    editName;
    editPrice;
    editCap;
    editPassword;
    if (rowError?.status === 400) rowError = null;
  });

  const capValue = (text) => (String(text).trim() ? +text : null);

  async function add(event) {
    event.preventDefault();
    const invalid = validateSeller({ username, name, password, price, cap });
    if (invalid) {
      addError = invalid;
      return;
    }
    adding = true;
    addError = null;
    added = null;
    try {
      await api("/sellers", {
        method: "POST",
        body: {
          username: username.trim().toLowerCase(),
          name: name.trim(),
          password,
          price_sen: toSen(price),
          monthly_cap: capValue(cap),
        },
      });
      added = username.trim().toLowerCase();
      username = "";
      name = "";
      password = "";
      cap = "";
      await load();
    } catch (thrown) {
      addError = thrown;
    } finally {
      adding = false;
    }
  }

  function show(seller, mode) {
    if (open?.id === seller.id && open.mode === mode) {
      open = null;
      return;
    }
    open = { id: seller.id, mode };
    rowError = null;
    if (mode === "topup") {
      topKeys = "10";
      topPaid = String((10 * seller.price_sen) / 100);
      topNote = "";
    } else {
      editName = seller.name;
      editPrice = String(seller.price_sen / 100);
      editCap = seller.monthly_cap ? String(seller.monthly_cap) : "";
      editPassword = "";
    }
  }

  async function act(run) {
    busy = true;
    rowError = null;
    try {
      await run();
      open = null;
      await load();
    } catch (thrown) {
      rowError = thrown;
    } finally {
      busy = false;
    }
  }

  function topUp(event, seller) {
    event.preventDefault();
    const invalid = validateTopup({ keys: topKeys, paid: topPaid });
    if (invalid) {
      rowError = invalid;
      return;
    }
    act(() =>
      api(`/sellers/${seller.id}/topup`, {
        method: "POST",
        body: { keys: +topKeys, paid_sen: toSen(topPaid), note: topNote.trim() },
      }),
    );
  }

  function save(event, seller) {
    event.preventDefault();
    const invalid = validateSeller(
      { name: editName, password: editPassword, price: editPrice, cap: editCap },
      { editing: true },
    );
    if (invalid) {
      rowError = invalid;
      return;
    }
    const body = { name: editName.trim(), price_sen: toSen(editPrice), monthly_cap: capValue(editCap) };
    if (editPassword) body.password = editPassword;
    act(() => api(`/sellers/${seller.id}`, { method: "POST", body }));
  }

  function toggle(seller) {
    open = { id: seller.id, mode: "toggle" };
    act(() => api(`/sellers/${seller.id}/${seller.disabled ? "enable" : "disable"}`, { method: "POST", body: {} }));
  }
</script>

<div class="head">
  <h1>Sellers</h1>
  <p class="dim">
    Sellers pay you on Discord or Telegram. Record each payment here as a top-up, and they make keys from it on
    the seller page. A price of RM 0 is a free seller. Only you can revoke a key or reset its PC.
  </p>
</div>

<Card class="mt-5">
  <h2>Add a seller</h2>
  <form class="form" onsubmit={add}>
    <Field id="s-username" label="Username" placeholder="ali_store" bind:value={username} />
    <Field id="s-name" label="Name" placeholder="Ali (Discord)" bind:value={name} />
    <Field id="s-password" label="Password" type="password" autocomplete="new-password" hint="10+ characters. Send it privately." bind:value={password} />
    <Field id="s-price" label="Price per key (RM)" hint="0 for a free seller" bind:value={price} />
    <Field id="s-cap" label="Keys per month" hint="Empty: no cap" bind:value={cap} />
    <div class="submit"><Button type="submit" disabled={adding}>{adding ? "Adding…" : "Add"}</Button></div>
  </form>
  <ErrorNote error={addError} />
  {#if added}
    <p class="ok">
      Added {added}. Send them the seller link and their password. They choose their own password when they first
      sign in. The link is <code>/seller/login?key=</code> followed by SELLER_URL_KEY from admin.env.
    </p>
  {/if}
</Card>

{#if loading && !sellers.length}
  <p class="dim mt-6">Loading sellers…</p>
{:else if loadError}
  <ErrorNote error={loadError} onRetry={load} />
{:else if !sellers.length}
  <p class="dim mt-6">No sellers yet. Add one above.</p>
{:else}
  <table>
    <thead>
      <tr>
        <th>Seller</th><th>Price</th><th>Left to make</th><th>This month</th><th>Made / activated</th><th>Paid</th><th></th>
      </tr>
    </thead>
    <tbody>
      {#each sellers as s (s.id)}
        <tr class:off={s.disabled}>
          <td>
            <span class="name">{s.name}</span>
            <span class="sub">
              {s.username}{s.disabled ? " · turned off" : ""}{s.must_change_password ? " · waiting for first sign-in" : ""}
            </span>
          </td>
          <td>{s.free ? "Free" : rm(s.price_sen)}</td>
          <td>
            {s.remaining ?? "No limit"}
            <span class="sub">{limitText(s)}</span>
          </td>
          <td>{s.made_this_month}{s.monthly_cap ? ` / ${s.monthly_cap}` : ""}</td>
          <td>{s.made_total} / {s.activated}</td>
          <td>{rm(s.paid_sen)}</td>
          <td class="actions">
            {#if !s.free}
              <button onclick={() => show(s, "topup")} class:on={open?.id === s.id && open.mode === "topup"}>Top up</button>
            {/if}
            <button onclick={() => show(s, "edit")} class:on={open?.id === s.id && open.mode === "edit"}>Edit</button>
            <button onclick={() => toggle(s)} disabled={busy && open?.id === s.id}>{s.disabled ? "Turn on" : "Turn off"}</button>
          </td>
        </tr>
        {#if open?.id === s.id && open.mode !== "toggle"}
          <tr class="panel">
            <td colspan="7">
              {#if open.mode === "topup"}
                <form class="row-form" onsubmit={(e) => topUp(e, s)}>
                  <Field id="t-keys" label="Keys to add" bind:value={topKeys} />
                  <Field id="t-paid" label="Paid (RM)" hint={`${rm(s.price_sen)} a key`} bind:value={topPaid} />
                  <div class="wide"><Field id="t-note" label="Note" placeholder="DuitNow, 29 Nov" bind:value={topNote} /></div>
                  <div class="submit"><Button type="submit" disabled={busy}>{busy ? "Saving…" : "Add keys"}</Button></div>
                </form>
              {:else}
                <form class="row-form" onsubmit={(e) => save(e, s)}>
                  <Field id="e-name" label="Name" bind:value={editName} />
                  <Field id="e-price" label="Price per key (RM)" bind:value={editPrice} />
                  <Field id="e-cap" label="Keys per month" hint="Empty: no cap" bind:value={editCap} />
                  <Field id="e-password" label="New password" type="password" autocomplete="new-password" hint="Empty keeps it. A new one signs them out, and they choose their own at next sign-in." bind:value={editPassword} />
                  <div class="submit"><Button type="submit" disabled={busy}>{busy ? "Saving…" : "Save"}</Button></div>
                </form>
              {/if}
              <ErrorNote error={rowError} />
            </td>
          </tr>
        {:else if open?.id === s.id && rowError}
          <tr class="panel"><td colspan="7"><ErrorNote error={rowError} /></td></tr>
        {/if}
      {/each}
    </tbody>
  </table>
{/if}

<style>
  .head .dim {
    max-width: 48rem;
    margin: 0.3rem 0 0;
  }

  .dim {
    color: var(--text-dim);
  }

  .form {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr)) auto;
    gap: 0.75rem;
    align-items: start;
    margin-top: 1rem;
  }

  .row-form {
    display: grid;
    grid-template-columns: 1fr 1fr 2fr auto;
    gap: 0.75rem;
    align-items: start;
  }

  .row-form:has(#e-name) {
    grid-template-columns: repeat(4, minmax(0, 1fr)) auto;
  }

  .submit {
    padding-top: 1.55rem;
  }

  .ok {
    margin: 1rem 0 0;
    padding: 0.7rem 0.9rem;
    border: 1px solid var(--ok-line);
    border-radius: var(--radius);
    background: var(--ok-tint);
    font-size: 0.86rem;
  }

  code {
    font-family: var(--mono);
  }

  table {
    width: 100%;
    margin-top: 1.5rem;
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
    padding: 0.6rem 0.5rem;
    border-bottom: 1px solid var(--line-soft);
    vertical-align: top;
  }

  tr.off td {
    color: var(--text-faint);
  }

  .name {
    display: block;
    font-weight: 600;
  }

  .sub {
    display: block;
    color: var(--text-faint);
    font-size: 0.76rem;
  }

  .actions {
    white-space: nowrap;
    text-align: right;
  }

  .actions button {
    margin-left: 0.3rem;
    padding: 0.25rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--text-dim);
  }

  .actions button:hover:not(:disabled),
  .actions button.on {
    border-color: var(--accent);
    color: var(--accent-soft);
  }

  .panel td {
    padding: 0.9rem 0.5rem 1.1rem;
    background: var(--bg-hover);
  }

  @media (max-width: 900px) {
    .form,
    .row-form,
    .row-form:has(#e-name) {
      grid-template-columns: 1fr;
    }

    .submit {
      padding-top: 0;
    }
  }
</style>
