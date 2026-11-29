<script>
  import { invoke } from "./lib/ipc.js";
  import { toAppError, report } from "./lib/errors.js";
  import { useTheme } from "./lib/theme.svelte.js";
  import Welcome from "./features/welcome/Welcome.svelte";
  import Onboarding from "./features/onboarding/Onboarding.svelte";
  import Home from "./features/home/Home.svelte";
  import GameDetail from "./features/game/GameDetail.svelte";
  import Downloads from "./features/downloads/Downloads.svelte";
  import Search from "./features/search/Search.svelte";
  import Library from "./features/library/Library.svelte";
  import Account from "./features/account/Account.svelte";
  import Activation from "./features/activation/Activation.svelte";
  import UpdateBanner from "./features/update/UpdateBanner.svelte";
  import { stage } from "./lib/activation.js";
  import BottomNav from "./lib/ui/BottomNav.svelte";
  import { activeTab, showsNavbar, libraryBadge, navCollapsed } from "./lib/ui/tabs.js";
  import { downloads, isActive } from "./features/downloads/jobs.svelte.js";

  const theme = useTheme();

  // Finishing setup is remembered, so a second launch goes straight to the
  // catalog. localStorage is enough here: it is a UI preference, not game data.
  const SETUP_KEY = "reka.setup.done";
  const LIBRARY_KEY = "reka.library.folder";

  // Opening a card keeps the whole card so the detail screen can reuse its
  // Steam appId and the cover already fetched for it.
  // Which tab an overlay was opened from, so the navbar keeps it lit.
  let tabOrigin = "home";

  function openGame(game) {
    if (screen !== "game" && screen !== "downloads") tabOrigin = screen;
    selected = game;
    screen = "game";
  }

  let downloadsBack = "home";
  function openDownloads() {
    downloadsBack = screen;
    screen = "downloads";
  }

  function goTab(key) {
    screen = key;
    tabOrigin = key;
  }

  let navActive = $derived(activeTab(screen, tabOrigin));
  let navBadge = $derived(libraryBadge(Array.from(downloads.values()).filter(isActive).length));

  // Floating navbar collapse: #app is the scroll container for tab pages.
  // Scrolling down folds the pill into dots; back near the top it expands.
  let navFolded = $state(false);
  // Capture-phase listener: scroll does not bubble, but every scroll event
  // passes through window in capture. Whichever container scrolls (tab pages
  // use #app, overlays use Screen's .body), the pill reacts.
  function onAnyScroll(event) {
    const el = event.target;
    if (el && typeof el.scrollTop === "number") {
      navFolded = navCollapsed(navFolded, el.scrollTop);
    }
  }
  // A new screen starts at the top, so the pill starts expanded.
  $effect(() => {
    screen;
    navFolded = false;
  });

  function saveLibraryFolder(folder) {
    libraryFolder = folder;
    try {
      localStorage.setItem(LIBRARY_KEY, folder);
    } catch {
      // Keep the choice for this session when storage is unavailable.
    }
  }

  function finishOnboarding({ folder }) {
    saveLibraryFolder(folder);
    try {
      localStorage.setItem(SETUP_KEY, "1");
    } catch {
      // Private mode or a full quota must not block the user.
    }
    screen = "home";
  }

  let screen = $state("welcome");
  let selected = $state(null);
  let libraryFolder = $state("");

  // Skip straight to the catalog once setup has been completed before.
  try {
    if (localStorage.getItem(SETUP_KEY) === "1") screen = "home";
    libraryFolder = localStorage.getItem(LIBRARY_KEY) ?? "";
  } catch {
    // Storage unavailable: fall back to the welcome screen.
  }
  let status = $state({ app: "Reka Gaming", version: "", ready: false });
  let platform = $state({ os: "", label: "", arch: "", supported: true });
  let error = $state(null);
  let loading = $state(true);

  // Loaded once here so both screens read the same values and nobody refetches.
  // invoke() already normalises and logs; this catches anything else so a
  // failure can never leave the app stuck on the loading state.
  async function load() {
    loading = true;
    error = null;
    try {
      const [nextStatus, nextPlatform] = await Promise.all([
        invoke("app_status"),
        invoke("platform_info"),
      ]);
      status = nextStatus;
      platform = nextPlatform;
    } catch (thrown) {
      error = report(toAppError(thrown), "startup");
      // A fresh object, so a failed load always shows the same unready state.
      status = { app: "Reka Gaming", version: "", ready: false };
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    load();
  });

  // Activation. When the server asks for it, the tabs stay behind the
  // sign-in and key screen. Setup (welcome, onboarding) comes first.
  let gate = $state(null);
  let gateChecked = $state(false);
  async function loadGate() {
    try {
      gate = await invoke("account_gate");
    } catch (thrown) {
      // Without an answer there is nothing to enforce; the tabs stay usable.
      report(toAppError(thrown), "activation-gate");
      gate = { required: false, locked: false, me: null, offline: true, stale: false };
    } finally {
      gateChecked = true;
    }
  }
  $effect(() => {
    loadGate();
  });
  let gated = $derived(
    showsNavbar(screen) && (!gateChecked || stage(gate) !== "open"),
  );

  // The hook owns the document theme, so the webview colour scheme always
  // matches the tokens the components read.
  $effect(() => {
    document.documentElement.dataset.theme = theme.name;
    document.documentElement.style.colorScheme = theme.name;
  });
</script>

{#if gated}
  <Activation gate={gateChecked ? gate : null} onChange={loadGate} />
{:else if screen === "downloads"}
  <Downloads onBack={() => (screen = downloadsBack)} />
{:else if screen === "game" && selected}
  <GameDetail id={selected.id} {libraryFolder}
    onDownloads={openDownloads} onBack={() => (screen = tabOrigin)} />
{:else if screen === "home"}
  <Home onOpenGame={openGame} onDownloads={openDownloads} onSearch={() => goTab("search")} />
{:else if screen === "search"}
  <Search onOpenGame={openGame} />
{:else if screen === "library"}
  <Library onOpenGame={openGame} onDownloads={openDownloads} {libraryFolder} />
{:else if screen === "account"}
  <Account {status} {platform} {libraryFolder} {gate} onFolderChange={saveLibraryFolder}
    onAccountChange={loadGate} onResetSetup={() => (screen = "onboarding")} />
{:else if screen === "onboarding"}
  <Onboarding
    {platform}
    onBack={() => (screen = "welcome")}
    onDone={finishOnboarding}
  />
{:else}
  <Welcome
    {status}
    {platform}
    {error}
    {loading}
    onStart={() => (screen = "onboarding")}
    onRetry={load}
  />
{/if}

<svelte:window onscrollcapture={onAnyScroll} />

<UpdateBanner />

{#if showsNavbar(screen) && !gated}
  <BottomNav active={navActive} badge={navBadge} collapsed={navFolded} onNavigate={goTab} />
{/if}
