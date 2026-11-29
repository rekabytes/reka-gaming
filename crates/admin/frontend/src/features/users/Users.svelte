<script>
  // Every account that has signed in, newest first, with its activation.
  import Badge from "../../lib/ui/Badge.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { api } from "../../lib/api.js";
  import BanForm from "../../lib/BanForm.svelte";
  import { day, moment } from "../../lib/format.js";

  let page = $state(0);
  let data = $state(null);
  let error = $state(null);

  async function load() {
    error = null;
    try {
      data = await api(`/users?page=${page}`);
    } catch (thrown) {
      error = thrown;
    }
  }
  $effect(() => {
    page;
    load();
  });
</script>

<h1>Users</h1>
{#if data}<p class="dim">{data.total} accounts have signed in.</p>{/if}

{#if error}
  <ErrorNote {error} onRetry={load} />
{:else if !data}
  <p class="dim">Loading…</p>
{:else if !data.users.length}
  <p class="dim">Nobody has signed in yet.</p>
{:else}
  <table>
    <thead>
      <tr><th>Account</th><th>Activation</th><th>First sign-in</th><th>Last seen</th><th>Alerts</th><th></th></tr>
    </thead>
    <tbody>
      {#each data.users as u (u.id)}
        <tr>
          <td>
            <div>{u.name || u.email || "-"}</div>
            {#if u.name && u.email}<div class="dim">{u.email}</div>{/if}
            {#if u.banned_at}<div class="banned">Banned {day(u.banned_at)}: {u.ban_reason}</div>{/if}
          </td>
          <td>
            {#if u.activation}
              <Badge status="active" /> {u.activation.label}, until {u.activation.expires_at ? day(u.activation.expires_at) : "no end date"}
            {:else}
              <span class="dim">Not activated</span>
            {/if}
          </td>
          <td>{day(u.first_sign_in)}</td>
          <td>{moment(u.last_active ?? u.last_sign_in)}</td>
          <td>{u.alerts || "-"}</td>
          <td><BanForm userId={u.id} banned={Boolean(u.banned_at)} onChange={load} /></td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if data.pages > 1}
    <div class="pager">
      <Button variant="ghost" disabled={page === 0} onclick={() => (page -= 1)}>Previous</Button>
      <span class="dim">Page {data.page + 1} of {data.pages}</span>
      <Button variant="ghost" disabled={page + 1 >= data.pages} onclick={() => (page += 1)}>Next</Button>
    </div>
  {/if}
{/if}

<style>
  .dim {
    color: var(--text-dim);
  }

  table {
    width: 100%;
    margin-top: 1rem;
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
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  .banned {
    margin-top: 0.2rem;
    color: var(--err);
    font-size: 0.8rem;
  }

  .pager {
    display: flex;
    align-items: center;
    gap: 1rem;
    margin-top: 1rem;
  }
</style>
