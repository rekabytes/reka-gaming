<script>
  // The keyed login form. reka-admin serves this page only at
  // /login?key=<ADMIN_URL_KEY>; the key goes along with the username and
  // password, as in Rooxcode.
  import Card from "../../lib/ui/Card.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import ErrorNote from "../../lib/ui/ErrorNote.svelte";
  import { api } from "../../lib/api.js";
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
    if (!username || !password) {
      error = { status: 400, message: "Type the username and password.", action: "Both are set on reka-api as ADMIN_USERNAME and ADMIN_PASSWORD." };
      return;
    }
    busy = true;
    error = null;
    try {
      await api("/session", { method: "POST", body: { username, password, url_key: urlKey } });
      password = "";
      // Drop the key from the address bar and history.
      history.replaceState(null, "", "/keys");
      go("/keys");
    } catch (thrown) {
      error =
        thrown.status === 401
          ? { ...thrown, message: "Wrong username or password.", action: "Check ADMIN_USERNAME and ADMIN_PASSWORD on reka-api." }
          : thrown;
    } finally {
      busy = false;
    }
  }
</script>

<main class="wrap">
  <h1>Reka admin</h1>
  <p class="dim">Sign in to manage activation keys.</p>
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
