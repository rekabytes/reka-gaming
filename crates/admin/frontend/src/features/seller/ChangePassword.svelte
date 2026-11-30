<script>
  // Shown in place of the seller home until the seller replaces the password
  // the admin sent them. Also after an admin reset.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { sellerApi } from "../../lib/api.js";
  import { validatePasswordChange } from "../../lib/format.js";

  let { onChanged } = $props();

  let current = $state("");
  let next = $state("");
  let again = $state("");
  let saving = $state(false);
  let error = $state(null);

  $effect(() => {
    current;
    next;
    again;
    if (error?.status === 400 || error?.code === "wrong_password") error = null;
  });

  async function save(event) {
    event.preventDefault();
    const invalid = validatePasswordChange({ current, next, again });
    if (invalid) {
      error = invalid;
      return;
    }
    saving = true;
    error = null;
    try {
      await sellerApi("/password", { method: "POST", body: { current, new: next } });
      current = next = again = "";
      onChanged();
    } catch (thrown) {
      error = thrown;
    } finally {
      saving = false;
    }
  }
</script>

<Card class="mt-6">
  <h2>Choose your password</h2>
  <p class="dim">
    The admin sent you this password in a message, so it only works once. Pick one that only you know before you
    make keys.
  </p>
  <form class="form" onsubmit={save}>
    <Field id="p-current" label="Current password" type="password" autocomplete="current-password" bind:value={current} />
    <Field id="p-new" label="New password" type="password" autocomplete="new-password" hint="10+ characters" bind:value={next} />
    <Field id="p-again" label="New password again" type="password" autocomplete="new-password" bind:value={again} />
    <div><Button type="submit" disabled={saving}>{saving ? "Saving…" : "Save password"}</Button></div>
  </form>
  <ErrorNote error={error} />
</Card>

<style>
  .dim {
    color: var(--text-dim);
  }

  .form {
    display: grid;
    gap: 0.75rem;
    max-width: 24rem;
    margin-top: 1rem;
  }
</style>
