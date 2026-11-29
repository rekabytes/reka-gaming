<script>
  // Ban or unban one account. Shared by the Users and Alerts pages. The
  // reason is shown to the user in the app, so it is required.
  import Button from "./ui/Button.svelte";
  import ErrorNote from "./ui/ErrorNote.svelte";
  import { api } from "./api.js";
  import { validateReason } from "./format.js";

  let { userId, banned = false, onChange } = $props();
  let open = $state(false);
  let reason = $state("");
  let busy = $state(false);
  let error = $state(null);

  $effect(() => {
    reason;
    if (error?.status === 400) error = null;
  });

  async function ban(event) {
    event.preventDefault();
    const invalid = validateReason(reason);
    if (invalid) {
      error = invalid;
      return;
    }
    busy = true;
    error = null;
    try {
      await api(`/users/${userId}/ban`, { method: "POST", body: { reason: reason.trim() } });
      open = false;
      reason = "";
      await onChange?.();
    } catch (thrown) {
      error = thrown;
    } finally {
      busy = false;
    }
  }

  async function unban() {
    busy = true;
    error = null;
    try {
      await api(`/users/${userId}/unban`, { method: "POST", body: {} });
      await onChange?.();
    } catch (thrown) {
      error = thrown;
    } finally {
      busy = false;
    }
  }
</script>

{#if banned}
  <Button variant="ghost" disabled={busy} onclick={unban}>{busy ? "Unbanning…" : "Unban"}</Button>
{:else if open}
  <form class="ban" onsubmit={ban}>
    <input aria-label="Ban reason" placeholder="Reason, shown to the user" bind:value={reason} />
    <Button type="submit" disabled={busy}>{busy ? "Banning…" : "Ban"}</Button>
    <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
  </form>
{:else}
  <Button variant="ghost" onclick={() => (open = true)}>Ban…</Button>
{/if}
<ErrorNote {error} />

<style>
  .ban {
    display: flex;
    gap: 0.4rem;
  }

  input {
    min-width: 14rem;
    padding: 0.45rem 0.65rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text);
  }
</style>
