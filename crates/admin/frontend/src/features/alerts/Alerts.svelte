<script>
  // Possible sharing: an activated account used on a PC its key is not bound
  // to, or a sign-in copied to another PC. Ban from here.
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import BanForm from "../../lib/BanForm.svelte";
  import { api } from "../../lib/api.js";
  import { moment, who, alertText } from "../../lib/format.js";
  import { link } from "../../lib/router.svelte.js";

  let alerts = $state(null);
  let error = $state(null);

  async function load() {
    error = null;
    try {
      alerts = (await api("/alerts")).alerts;
    } catch (thrown) {
      error = thrown;
    }
  }
  $effect(() => {
    load();
  });
</script>

<h1>Alerts</h1>
<p class="dim">Possible key sharing, newest first. One alert per account, PC and kind a day.</p>

{#if error}
  <ErrorNote {error} onRetry={load} />
{:else if !alerts}
  <p class="dim">Loading…</p>
{:else if !alerts.length}
  <p class="dim">No sharing detected.</p>
{:else}
  <table>
    <thead>
      <tr><th>When</th><th>What</th><th>Account</th><th>PC</th><th>Key</th><th></th></tr>
    </thead>
    <tbody>
      {#each alerts as a (a.id)}
        <tr>
          <td>{moment(a.created_at)}</td>
          <td>{alertText(a.kind)}</td>
          <td>{who(a)}</td>
          <td>{a.device_name} <span class="dim">({a.machine})</span></td>
          <td>
            {#if a.key_id}<a href="/keys/{a.key_id}" onclick={link}>#{a.key_id} {a.key_label}</a>{:else}-{/if}
          </td>
          <td><BanForm userId={a.user_id} banned={a.banned} onChange={load} /></td>
        </tr>
      {/each}
    </tbody>
  </table>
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

  a {
    color: var(--accent-soft);
  }
</style>
