<script>
  // Page switcher and the console frame. No feature markup here.
  import { route, link, go } from "./lib/router.svelte.js";
  import { api, isSellerPath } from "./lib/api.js";
  import Login from "./features/login/Login.svelte";
  import Keys from "./features/keys/Keys.svelte";
  import KeyDetail from "./features/keys/KeyDetail.svelte";
  import Users from "./features/users/Users.svelte";
  import Audit from "./features/audit/Audit.svelte";
  import Alerts from "./features/alerts/Alerts.svelte";
  import Sellers from "./features/sellers/Sellers.svelte";
  import SellerLogin from "./features/seller/SellerLogin.svelte";
  import SellerHome from "./features/seller/SellerHome.svelte";

  const NAV = [
    { href: "/keys", label: "Keys" },
    { href: "/users", label: "Users" },
    { href: "/sellers", label: "Sellers" },
    { href: "/alerts", label: "Alerts" },
    { href: "/audit", label: "Audit" },
  ];

  let keyId = $derived(route.path.match(/^\/keys\/(\d+)$/)?.[1] ?? null);
  let section = $derived(
    route.path === "/" ? "/keys" : NAV.find((n) => route.path.startsWith(n.href))?.href ?? null,
  );

  let signingOut = $state(false);
  async function signOut() {
    signingOut = true;
    try {
      await api("/session", { method: "DELETE" });
    } catch {
      // The cookie is cleared either way.
    }
    signingOut = false;
    go("/signed-out");
  }
</script>

{#if route.path === "/seller/login"}
  <SellerLogin />
{:else if route.path === "/seller/signed-out"}
  <main class="center">
    <h1>Signed out</h1>
    <p class="dim">Open your seller link to sign in again.</p>
  </main>
{:else if isSellerPath(route.path)}
  <SellerHome />
{:else if route.path === "/login"}
  <Login />
{:else if route.path === "/signed-out"}
  <main class="center">
    <h1>Signed out</h1>
    <p class="dim">Open your keyed login URL to sign in again.</p>
  </main>
{:else}
  <div class="frame">
    <header class="top">
      <span class="brand">Reka admin</span>
      <nav>
        {#each NAV as item}
          <a href={item.href} onclick={link} class:on={section === item.href}>{item.label}</a>
        {/each}
      </nav>
      <button class="out" disabled={signingOut} onclick={signOut}>
        {signingOut ? "Signing out…" : "Sign out"}
      </button>
    </header>
    <main class="body">
      {#if keyId}
        {#key keyId}<KeyDetail id={keyId} />{/key}
      {:else if section === "/users"}
        <Users />
      {:else if section === "/sellers"}
        <Sellers />
      {:else if section === "/alerts"}
        <Alerts />
      {:else if section === "/audit"}
        <Audit />
      {:else}
        <Keys />
      {/if}
    </main>
  </div>
{/if}

<style>
  .frame {
    max-width: 72rem;
    margin: 0 auto;
    padding: 0 1.5rem 3rem;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 1.5rem;
    padding: 1rem 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .brand {
    font-weight: 700;
    letter-spacing: -0.01em;
  }

  nav {
    display: flex;
    gap: 0.25rem;
    flex: 1;
  }

  nav a {
    padding: 0.35rem 0.75rem;
    border-radius: var(--radius-control);
    color: var(--text-dim);
    text-decoration: none;
  }

  nav a:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  nav a.on {
    background: var(--accent-tint);
    color: var(--accent-soft);
  }

  .out {
    padding: 0.35rem 0.75rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--text-dim);
  }

  .body {
    padding-top: 1.5rem;
  }

  .center {
    max-width: 26rem;
    margin: 18vh auto 0;
    padding: 0 1.5rem;
  }

  .dim {
    color: var(--text-dim);
  }
</style>
