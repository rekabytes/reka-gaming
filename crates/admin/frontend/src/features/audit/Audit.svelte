<script>
  // The last 100 admin actions: sign-ins, keys created, keys revoked.
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { api } from "../../lib/api.js";
  import { moment } from "../../lib/format.js";

  const LABELS = {
    admin_login: "Admin signed in",
    keys_created: "Keys created",
    key_revoked: "Key revoked",
  };

  let events = $state(null);
  let error = $state(null);

  async function load() {
    error = null;
    try {
      events = (await api("/audit")).events;
    } catch (thrown) {
      error = thrown;
    }
  }
  $effect(() => {
    load();
  });
</script>

<h1>Audit</h1>
<p class="dim">The last 100 admin actions.</p>

{#if error}
  <ErrorNote {error} onRetry={load} />
{:else if !events}
  <p class="dim">Loading…</p>
{:else if !events.length}
  <p class="dim">Nothing yet.</p>
{:else}
  <ul>
    {#each events as e}
      <li><span class="when">{moment(e.created_at)}</span><span>{LABELS[e.action] ?? e.action}</span><span class="dim">{e.target}</span></li>
    {/each}
  </ul>
{/if}

<style>
  .dim {
    color: var(--text-dim);
  }

  ul {
    margin: 1rem 0 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 12rem 10rem 1fr;
    gap: 1rem;
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 0.86rem;
  }

  .when {
    color: var(--text-faint);
  }
</style>
