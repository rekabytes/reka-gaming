<script>
  // The seller sign-in form. reka-admin serves it only at
  // /seller/login?key=<SELLER_URL_KEY>; the key goes along with the username
  // and password and reka-admin checks it.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { sellerApi } from "../../lib/api.js";
  import { go } from "../../lib/router.svelte.js";

  const urlKey = new URLSearchParams(location.search).get("key") ?? "";
  let username = $state("");
  let password = $state("");
  let busy = $state(false);
  let error = $state(null);

  $effect(() => {
    username;
    password;
    if (error?.status === 400) error = null;
  });

  async function submit(event) {
    event.preventDefault();
    if (!username.trim() || !password) {
      error = { status: 400, message: "Type your username and password.", action: "The Reka admin sent you both." };
      return;
    }
    busy = true;
    error = null;
    try {
      await sellerApi("/session", { method: "POST", body: { username: username.trim(), password, url_key: urlKey } });
      password = "";
      go("/seller", { replace: true });
    } catch (thrown) {
      error =
        thrown.status === 401
          ? { ...thrown, message: "Wrong username or password.", action: "Check them, or ask the Reka admin to set a new password." }
          : thrown;
    } finally {
      busy = false;
    }
  }
</script>

<main class="wrap">
  <h1>Reka seller</h1>
  <p class="dim">Sign in to make activation keys for your buyers.</p>
  <Card class="mt-6">
    <form class="grid gap-4" onsubmit={submit}>
      <Field id="username" label="Username" autocomplete="username" bind:value={username} />
      <Field id="password" label="Password" type="password" autocomplete="current-password" bind:value={password} />
      <div><Button type="submit" disabled={busy}>{busy ? "Signing in…" : "Sign in"}</Button></div>
    </form>
  </Card>
  <ErrorNote {error} />
</main>

<style>
  .wrap {
    max-width: 24rem;
    margin: 16vh auto 0;
    padding: 0 1.5rem;
  }

  .dim {
    margin: 0.4rem 0 0;
    color: var(--text-dim);
  }
</style>
