# Project memory

Scope: this file and this directory only. See `AGENTS.md` for why. Read it before
editing code. Append, don't rewrite, unless an entry turns out wrong.

Last reviewed: 2026-11-25.

Topic files: `dependency-map.md` (Ascendara's Windows runtime catalogue, macOS
Rosetta/Highball/Wine paths, and which helpers are bundled rather than installed).
Read it before touching the dependencies step.
`catalog-api.md` (the public catalog endpoints, and why cover art must use
`?place={rank}` rather than the documented imgID path). Read it before the homepage.
Downloads: `docs/downloads.md` (the full flow) and
`.agents/skills/reka-downloads/SKILL.md` (rules, traps, debugging). Read the
skill before touching download code.

## Decisions

- 2026-11-25. Onboarding is three steps: Dependencies (Install / Skip), Library
  folder, Review. The old "Add a source" step is gone; the user replaced it.
- 2026-11-25. Folder choice reads the REAL machine. `crates/backend/src/setup.rs`
  returns actual volumes: drive roots on Windows (`C:\` first), `/Applications`
  and the user's home on macOS. It filters to paths that exist. The UI offers a
  dropdown of those plus a native Browse button. Never hardcode `C:` or a home path
  in the frontend.
- 2026-11-25. Native folder picker is `tauri-plugin-dialog` 2.8.4, called as
  `plugin:dialog|open` through our own bridge. Needs `dialog:allow-open` in
  `capabilities/default.json`. Returns null on cancel, which is NOT an error.
- 2026-11-25. `appError(code, message, detail, action)` — action is the FOURTH
  argument. Passing it third silently drops the custom hint and falls back to the
  code default. Two onboarding errors had this bug; a test caught it.

- 2026-11-25. Frontend is organised by FEATURE, not by file type. `src/features/<name>/`
  owns its component and its local data; `src/lib/ui/` holds primitives used by two
  or more features. Feature code may import lib, never the reverse. Do not create
  catch-all components/, styles/, utils/ or hooks/ folders. The user asked for this.
- 2026-11-25. Styling is Tailwind v4 (`tailwindcss` + `@tailwindcss/cli` 4.3.5), run
  from `build.mjs` as a second build step. No PostCSS config, no tailwind.config.js;
  v4 reads `@theme` in `src/app.css`. Two outputs: `app.css` (Tailwind) and
  `main.css` (Svelte scoped styles), linked in that order so components can override
  utilities. The user chose the CLI over PostCSS.
- 2026-11-25. `src/lib/theme.svelte.js` exports `useTheme()`. `App.svelte` calls it
  and sets `data-theme` and `color-scheme` on the document; `StatusLine.svelte` reads
  `theme.ref()` for its dot colour. Components must not hardcode hex values.
- 2026-11-25. `theme.css` was renamed to `app.css` and is now the Tailwind entry.
- 2026-11-25. Error handling is unified, not per-feature. One Rust type
  (`crates/backend/src/error.rs`: `Code`, `Error`, `Result`) serialises to
  `{code,message,action,detail}`. One JS module (`lib/errors.js`) normalises anything
  thrown into an `AppError`. `lib/ipc.js` is the boundary that normalises and logs.
  `lib/ui/ErrorNote.svelte` is the only failure UI. Features supply their own
  validation but return the shared shape. The user asked for this and left the
  unified-vs-per-feature choice to me.
- 2026-11-25. `Code` ids are mirrored in BOTH languages. Rust derives kebab-case;
  `RUST_CODES` in `lib/errors.js` lists the same strings. A test in each language
  pins them. Renaming a variant without updating both silently downgrades the
  failure to a generic `command` error.

- 2026-11-25. Windows and macOS ONLY. No Linux, no mobile, no web. `bundle.targets`
  is `["app", "dmg", "nsis", "msi"]`; `"all"` would add deb/rpm/AppImage. The user
  scoped this explicitly. `reka_backend::platform()` flags anything else as
  `supported: false` and the UI shows a notice instead of breaking.
- 2026-11-25. Dark theme only, no light mode and no theme switcher. Tokens live in
  `frontend/src/app.css`. The Tauri window sets `theme: "Dark"` plus
  `backgroundColor: "#0b0d12"` so the first paint is dark before CSS loads.
- 2026-11-25. Welcome screen is `features/welcome/Welcome.svelte`; `App.svelte` only
  switches screens and loads data. Real data comes from two commands, `app_status`
  and `platform_info`. Do not hardcode the OS name or version in the frontend.
- 2026-11-25. Platform facts come from `std::env::consts`, so no extra crate is
  needed for OS/arch detection.

- 2026-11-25. Rust-only plus Svelte, at the user's request. One Cargo workspace,
  three crates under `crates/`: `desktop`, `backend`, `db`. No pnpm, no
  `pnpm-workspace.yaml`, no root JS package, no `packages/` directory.
- 2026-11-25. Node cannot be removed entirely: Svelte's compiler is a Node program.
  The only JS tooling left is `crates/desktop/frontend/package.json` with `svelte`,
  `esbuild`, `esbuild-svelte` and one `build.mjs`. 18 MB, down from 85 MB. Vite,
  TypeScript, svelte-check and `@tauri-apps/api` are all gone. Do not reintroduce
  them without asking.
- 2026-11-25. The frontend is plain `.js` and `.svelte`, no TypeScript. It reaches
  Rust through `frontend/src/ipc.js`, which calls the shell's injected
  `window.__TAURI_INTERNALS__.invoke(cmd, payload, options)`. Verified in
  `tauri-2.12.7/scripts/core.js` line 81: that bridge is defined unconditionally, so
  `withGlobalTauri` is NOT needed for invoke.
- 2026-11-25. The Tauri CLI is the Rust one: `cargo install tauri-cli --version '^2'
  --locked`, then `cargo tauri dev` from `crates/desktop`. `@tauri-apps/cli` is gone.
- 2026-11-25. Backend and db are Rust crates, not Node packages. I first wrote them
  as Node packages because the user named `packages/backend` and I assumed that
  meant JS without asking. The user corrected it twice. Do not read a `packages/`
  path as proof of JavaScript.
- 2026-11-25. The Tauri shell calls `reka-backend` in-process, so `app_status` runs
  real crate code. No HTTP server, no sidecar, no port. Reaching the backend from
  outside the app would be a new decision, not a refactor.
- 2026-11-25. Rust versions live in root `[workspace.dependencies]`, inherited with
  `{ workspace = true }`; `[workspace.package]` carries version, edition and
  rust-version. Do not pin a version inside a member.
- 2026-11-25. There is no shared types package any more. The Svelte side reads the
  JSON the Rust structs serialize, with `#[serde(rename_all = "camelCase")]` on
  each struct it sends, such as `AppStatus`. (`GameEntry` was one until #6 deleted
  it on 2026-11-30.) Nothing enforces that the JS matches; `ts-rs` would, and the
  user has not decided.
- 2026-11-25. `Cargo.lock` and `target/` sit at the repo root.
- 2026-11-25. Desktop shell is Tauri 2 + Svelte 5, chosen over Electron because the
  Rust core can own file work that the shell only starts.
- 2026-11-25. Dependency versions are pinned exactly, no `^`. Verify against
  `https://registry.npmjs.org/<pkg>/latest` and
  `https://crates.io/api/v1/crates/<name>` before you write a version. Do not
  quote a version from memory.
- 2026-11-25. Installed the `unslop` skill verbatim at
  `.agents/skills/unslop/SKILL.md`, sha256 matches upstream at 2380 bytes.
  Never edit it. Apply it to all human-readable output.

## Failed and learned

- 2026-11-25. A `catch {}` with no logging turns a crash into a blank screen. The
  homepage read `top.games` while Rust sends `cards`; the per-row catch swallowed
  the resulting TypeError four times, so the header showed a correct 5086 count
  and the body stayed empty with no error. Do: report inside every catch, even a
  "skip this row" one, and validate the payload shape at the boundary.
- 2026-11-25. Every Rust struct crossing into JS needs a serde-shape test naming
  the fields the UI reads. `Compat`, `Catalog` and `Card` now have one. Three
  separate bugs came from guessing a field name (`ready`, `games`, `cards`).
- 2026-11-25. `assert.throws()` returns nothing. To inspect the thrown value, use
  a try/catch helper that returns the error.

- 2026-11-25. The `write` tool silently truncates some larger payloads to a
  placeholder. Always check the reported byte count against what you intended; a
  34-byte write means it failed. Workaround: write smaller pieces and concatenate
  with `cat`, or append via a `python3` heredoc in bash.
- 2026-11-25. `write` refuses paths under `/tmp` because it is a symlink to
  `private/tmp`. Use a scratch directory inside the workspace and delete it after.
- 2026-11-25. An endpoint returning HTTP 200 and a real JPEG can still be WRONG.
  Ascendara's `?place=N` is not ordered by `weight`, so it served GTA V art for
  Elden Ring. Verify the CONTENT matches the entity, not just the status code.
  Cover art is now keyed on `steamAppId` against Steam's public CDN.
- 2026-11-25. Do not trust an endpoint because the docs list it. Ascendara's
  documented `/v2/image/{imgID}` returns 404 for every real imgID; only
  `?place={rank}` works. Live-test before building a feature on it.

- 2026-11-25. `margin: auto` on a grid child vertically centres it, so any change
  in content height re-positions the WHOLE block. In a wizard that makes the left
  rail jump between steps. Pin the frame with `padding-top: clamp(...)` and reserve
  `min-height` on the title, the hint and the panel content so every step occupies
  the same box. Do not reach for centring when the content changes size.
- 2026-11-25. Do not put `text-overflow: ellipsis` on a version string or a path.
  Those are information the user needs; wrap them with `overflow-wrap: anywhere`.
  A clipped "Apple Git-155" is a bug, not a tidy row.

- 2026-11-25. `node --test tests/` fails on Node 22 with MODULE_NOT_FOUND; a bare
  directory is treated as a module. Use `node --test tests/*.test.js`.
- 2026-11-25. A test asserting the wrong expectation can still expose a real flaw.
  My first errors test expected a Rust `storage` code to collapse into `command`.
  That collapse was the actual bug, so I fixed the code, then the test. Do not
  assume a failing test means the test is wrong.

- 2026-11-25. Svelte scopes component CSS, so moving a shared class out of a file
  leaves its markup unstyled with no build error. When extracting a primitive, grep
  the built CSS for the class, not just the source. This bit me with `.num` on the
  onboarding pills.
- 2026-11-25. Do not verify Tailwind output with `grep -F '0.72rem'`. Minified CSS
  writes `.72rem`, and selectors escape dots and brackets (`\.text-\[0\.72rem\]`).
  Unescape with `css.replace(/\\(.)/g,"$1")` before matching class names, or you get
  a long list of false "missing utility" reports.
- 2026-11-25. A shared hook that nothing imports is not shipped. After adding
  `useTheme()`, grep the bundle for its call sites and its token strings; the token
  map builds `var(--name)` at runtime so the literal `var(--ok)` will NOT appear.

- 2026-11-25. The user tests the app themselves. Do NOT run it, launch it, screenshot
  it, or open a browser to check UI unless they ask. My job on a design request is to
  write the design and hand it over. They pushed back on this after I verified a
  welcome page in a browser. Building/compiling is still fine when needed to catch a
  syntax error, but no runtime or visual verification.

- 2026-11-25. The browser daemon DOES work here now (it failed earlier in the
  session). Use it to check UI. `screencapture` is still blocked.
- 2026-11-25. A screenshot taken immediately after `open` can catch the page before
  the ES module executes and look blank. Run `snapshot -i` or `get text body` first
  to confirm the DOM exists, then screenshot. Do not report a blank first frame as
  a rendering bug.
- 2026-11-25. To inspect the Tauri success path in a plain browser, serve a temporary
  probe page from `dist/` that frames `/` and injects a fake
  `window.__TAURI_INTERNALS__.invoke` on iframe load, then clicks Refresh. Delete the
  probe afterwards. This is how the loading, ready and unsupported states were
  verified without the native window.
- 2026-11-25. To check a smaller window size, frame the app in an iframe sized to the
  real `minWidth`/`minHeight` from `tauri.conf.json` (900x600) rather than resizing
  the browser.

- 2026-11-25. `beforeDevCommand` runs with cwd set to the PARENT of `frontendDist`,
  not the crate root. Confirmed in `tauri-cli-2.12.6/src/dev.rs` line 158. With
  `frontendDist: "dist"` inside `crates/desktop`, the command is `node build.mjs`,
  NOT `node frontend/build.mjs`. Getting this wrong doubles the path and fails with
  MODULE_NOT_FOUND.
- 2026-11-25. A dead Vite process from the deleted `ascendara-local` repo was still
  holding `[::1]:5173` and answering localhost with 404, which looked like a bug in
  my new server. Before debugging a port, run
  `lsof -nP -iTCP:<port> -sTCP:LISTEN` and check every PID's command line.
- 2026-11-25. Do not test a path-traversal guard with curl and expect 403. Both curl
  and the WHATWG `URL` parser normalize `..` before the handler sees it, so the
  escape collapses into the served root and you get 404. Verify the guard by
  running its resolution logic against hostile inputs directly.
- 2026-11-25. Screen capture is blocked here (`screencapture` returns "could not
  create image from display"). To verify a running Tauri app, check the process
  exists and grep the served bundle for strings only the new code emits. For visual
  checks use the browser daemon, which does work.

- 2026-11-25. A crate that uses `serde_json` only inside `#[cfg(test)]` needs it
  under `[dev-dependencies]`. As a normal dependency the test target still fails
  with E0433 unresolved crate.
- 2026-11-25. A method returning borrowed `&str` from `self` cannot be called on a
  temporary. `sample().to_row()` fails E0716; bind `let game = sample();` first.
- 2026-11-25. `cargo test --workspace | tail -30` hides the pass counts behind
  doc-test output. Grep for `test result` instead of trusting the tail.

- 2026-11-25. Unslop rule 12 collides with user-facing error strings. Unslop says
  stop hedging, but an error shown to a user must still name the next move. Write
  them as `what failed` plus `what to try`, with no apology.
- 2026-11-25. Unslop rule 20 is `disable-model-invocation: true`. The unslop
  skill will not auto-load. The agent must read it explicitly. If you write prose
  here without opening the file first, you are not following the project rule.
- 2026-11-25. `esbuild-svelte@0.9.5` peers on `svelte >=4.2.1 <6` and
  `esbuild >=0.17.0`. Check peer deps on the registry before pinning a plugin, not
  just the plugin's own version. (The old Vite plugin pairing is gone.)
- 2026-11-25. Do not use `curl -q` expecting silence. It does not suppress the
  progress meter; a large download can flood the tool output and kill the command
  group. Use `curl -sS` so errors still print.
- 2026-11-25. The `cargo` and `npm` logs are long. Pipe them to `tail` and keep a
  background job's output bounded.

## Open questions

- 2026-11-25. `crates/db` has no database driver. This is deliberate, not a gap to
  fill until a storage choice is made.
- 2026-11-25. Rust tests run with `cargo test --workspace`. There is no JS test
  runner and no JS test script. `pnpm test` no longer exists.
- 2026-11-25. `tauri.conf.json` in Tauri 2 puts `productName` and `version` at the
  top level. Nesting them under `package` is the Tauri 1 shape, and `cargo check`
  fails with `unknown field package`. The build error lists the accepted fields, so
  read it instead of guessing.
- 2026-11-25. `tauri::generate_context!` needs `src-tauri/icons/icon.png` to exist or
  the proc macro panics, even for a plain `cargo check`. An empty `bundle.icon`
  array does not avoid it. `scripts/make-icon.py` draws the real icon with no
  third-party image library.
- 2026-11-25. The Cargo profile key is `codegen-units`, not `codegenunits`. The bad
  spelling is a warning, not an error, so it passes silently.

## Do not repeat

- 2026-11-25. Do not carry over file names, provider lists, or findings from the
  retired `ascendara-local` project or from research on Ascendara. This is a new
  codebase. Import a name only after you have opened the file that defines it.

## Downloads

- 2026-11-25. Keep provider pages inside Reka and track transfers on a Downloads
  screen. Checked Ascendara's public source at `ebfbbc3` before adapting the flow.
  Direct links stream through the Rust backend. Other links use a visible
  provider window with the provider's normal download controls.
- 2026-11-25. The native WebView download completion event on macOS does not
  return a saved path. Keep the path assigned at download start and publish the
  file from that staging path once the WebView reports success.
- 2026-11-25. Users can paste a file URL copied from the provider's download
  page. Validate it against the selected provider and pass it directly to the
  transfer. Keep signed links out of the Downloads list and retry state.
- 2026-11-25. The user chose the local provider-window flow and dropped the
  partner resolver. The Save dialog was owned by Brave. Reka handles signed
  BuzzHeavier file navigation from its own provider window and cancels the
  navigation when it takes over. Keep native WebView downloads for transfers
  the provider has already started.
- 2026-11-25. The user switched provider pages to the default browser for
  debugging. The browser button opens the SteamRIP release for BuzzHeavier
  share links and opens the selected provider link for other sources.
- 2026-11-25. SUPERSEDED: the provider-window/browser/paste flows above are
  removed. The user chose a single Download button per game. The link is one
  `downloadUrl` string per game in `data/catalog_top100.json` (top 100 by
  weight; generator: `cargo run -p reka-backend --example generate_catalog_json`).
  Placeholder `PASTE_DOWNLOAD_URL_HERE` means not ready; `detail.downloadReady`
  drives the UI, `local_catalog.rs` reads the file (env override
  `REKA_CATALOG_FILE`). No folder change on the game page: it downloads into the
  onboarding library folder. `download_game` args are only `{id, folder, progress}`;
  `open_provider_in_browser` and api_anything lookup are deleted from the app.

## API crate (crates/api)

- 2026-11-25. The user chose axum + sqlx + Postgres for a hosted catalog API.
  It lives in `crates/api` (NOT crates/backend, which stays desktop-local).
  Layout decision: desktop-local logic and server code never share a crate.
- Routes: GET /health, GET /games?offset&limit (rank order, cards have
  downloadReady but never the URL), GET /games/{id} (detail includes
  downloadUrl only when ready), POST /games (X-Admin-Key header; without
  ADMIN_KEY env the server is read-only).
- POST /games MERGES: empty fields keep stored values, so a minimal
  {id,title,rank,downloadUrl} body updates just the link. A placeholder
  downloadUrl never wipes a real stored link.
- Seed: `DATABASE_URL=... cargo run -p reka-api --bin reka-seed` reads
  data/catalog_top100.json; bad rows are skipped with a report, exit 1 if any.
- Local dev DB: Homebrew postgresql@17, database `reka` on localhost:5432,
  user = OS user, no password. Table `catalog` created at startup from
  reka_db::CATALOG_SCHEMA (db crate now depends on sqlx for FromRow/Json).
- Hosting plan (user-approved direction): Fly.io for the API (Dockerfile +
  fly.toml at repo root) + Neon managed Postgres. Not deployed yet.
- The desktop still reads the local JSON, NOT the API. Switching the desktop
  to the API is a separate future phase the user has not started.
- 2026-11-25. Ports fixed by the user: API = 50100 (BIND_ADDR default
  0.0.0.0:50100, Dockerfile EXPOSE, fly.toml internal_port), desktop dev
  frontend = 50101 (build.mjs PORT + tauri.conf.json devUrl). Old 8080/5173 gone.
- 2026-11-25. Release flow: .github/workflows/release.yml on v* tags — tests,
  then Docker image to ghcr.io/<owner>/<repo>/reka-api:{version,latest}, then
  GitHub release with run instructions. Image bakes data/catalog_top100.json
  into /app/data; server startup runs migrate + seed (seed::seed_path finds
  exe-dir data/, cwd data/, or SEED_FILE). Missing file = warn + skip, not crash.
  Dockerfile base must be rust:1-slim (1.83 fails: deps need edition2024).
  Verified locally: image built, container seeded empty DB, served on 50100.
  Re-seeding never overwrites pasted links (upsert merge).

## Downloads UX + auto-extract (2026-11-25)

- Progress now carries `stage: "download" | "extract"`; Receipt carries
  `extracted: bool`. Jobs store states: connecting/running/extracting/saved/
  failed. Speed + ETA computed frontend-side in speed.js (2s window, EMA,
  60-sample history); SpeedGraph.svelte renders SVG area, compact prop hides
  it on the game page.
- extract.rs: zip (zip crate) + rar (unrar 0.5.8, unrar_sys builds C++ in
  build.rs — works on macOS arm64). Magic-byte sniff, safe_entry_path refuses
  .., absolute, backslash and drive-letter paths. Archive deleted ONLY after
  every entry extracted; failure keeps the archive. Download flow: sniff
  committed file → extract into the same per-game folder → Receipt{folder,
  extracted:true}. Non-archives keep old behaviour.
- 7z NOT supported yet (sevenz_rust2 would be the crate); SteamRIP uses rar
  mostly. Multipart rar not handled yet.
- Downloads page: eyebrow header, stat tiles (active/speed/finished), cards
  with accent ring while active, shimmer meter, gradient fill, ETA + percent.
  All colours from app.css tokens.
- 2026-11-25. Downloads page v2 (user request): while active, page is a flex
  column filling the viewport; the active card flexes to fill (~55vh min) and
  SpeedGraph has fill prop (flex:1, SVG height 100%, preserveAspectRatio none)
  so the chart occupies the card body. Below: History section = finished jobs
  persisted to localStorage key "reka.downloadHistory" (loadHistory/saveHistory
  in jobs.svelte.js, capped 50, corrupt/hostile JSON ignored). Compact rows
  with state chip, size, date, path; failed rows get Retry.
  Trap: writing "\u00b7" inside a bash heredoc python string produced literal
  backslash-u text in the Svelte file; use chr(183) or real UTF-8 middot.

## Skills (2026-11-25)

- .agents/skills/reka-guide/SKILL.md - project guide: ports (API 50100, dev
  frontend 50101), locked dep versions, local/Docker/production run commands,
  release flow, 12 symptom->cause->fix debugging entries. Verified against
  manifests before writing.
- .agents/skills/safe-writes/SKILL.md - anti-truncation rules. Root cause of
  the stub-file incidents: large direct file writes landed as literal
  "[N KB left out...]" placeholder text while reporting success. Do: write big
  files via bash heredoc/python, read back head+wc -c, grep the tree for
  placeholder strings, verify the built artifact contains a new-code string.
  Trap: a write tool reporting success bytes it never wrote. Why: stub code
  can compile and pass tests, hiding the loss until runtime.

## Crash root cause + disk hardening (2026-11-28)

- VERIFIED root cause of "whole macOS crashes during extract": /Volumes/Dev is
  a USB SSD (Ugreen enclosure behind two GenesysLogic hubs). Under the
  download+extract write load the drive drops off the bus; diskarbitrationd
  force-unmounts disk7 and every process with pages mapped from it (incl.
  reka-desktop itself, parsecd, appstoreagent) gets SIGBUS. Evidence:
  DiagnosticReports 2026-11-26 18:18:22, three simultaneous .ips with
  "force unmounted" / "Device not configured". NOT an app memory bug.
  Hardware advice given: direct port (no hubs), free space (drive 95% full),
  or library on internal disk.
- Hardening shipped: crates/backend/src/diskspace.rs (libc statvfs on unix,
  GetDiskFreeSpaceExW extern on windows). require() refuses when
  free < need + 512MB margin, message names GB free vs needed.
  download/mod.rs checks Content-Length before Destination::reserve and
  archive size before extract; file_error routes through drive_error so
  ENXIO/ENODEV/"Device not configured" becomes "The library drive
  disconnected…" + reconnect action. extract.rs archive_error does the same
  via detail text. Location.freeBytes (Option, skip if none) shown in
  onboarding folder dropdown; <30GB shows "low, games may not fit".
- libc = "0.2" is a cfg(unix) target dep of reka-backend only.

## Bottom navbar (2026-11-28)

- Tabs: Home / Search / Library / Account, Feather icons. lib/ui/feather.js
  holds path data (unit-testable), Icon.svelte renders, tabs.js holds tab model
  + activeTab/overlay logic, BottomNav.svelte is fixed-bottom presentation.
- Search moved OUT of Home into features/search/Search.svelte (own debounce +
  catalog_search). Home top bar has Search/Downloads shortcuts. Library tab =
  persisted download history + active jobs. Account tab = folder change,
  theme name, version, reset-setup. Game/Downloads are overlays that keep the
  navbar lit on their origin tab (tabOrigin in App.svelte).
- --nav-h: 4.4rem token in app.css; every tab/overlay page pads bottom by it.
- Write-tool truncation happened AGAIN on 3KB python script writes (34-byte
  stub). Do: bash heredoc python for anything >2KB, verify wc -c after.
- 2026-11-28. Navbar v2 (user request): floating centred pill, not a full-width
  bar. Scroll down >96px collapses to one dot per tab (active dot = accent +
  glow); <24px expands; between = hysteresis, no flicker (navCollapsed in
  tabs.js, tested). App listens with <svelte:window onscrollcapture> because
  scroll doesn't bubble; works for #app and Screen .body containers. New
  screen resets to expanded. --nav-h now 4.6rem. Badge stays visible collapsed.
- 2026-11-28. Search tab indexes the WHOLE catalog with infinite scroll:
  backend search(query, offset, limit) counts all matches (total) but returns
  only a 10-card window; pure core search_window is unit-tested. Command
  catalog_search takes optional offset (default 0). Frontend paging.js:
  PAGE_SIZE=10, hasMore, appendWindow (dedupes ids), makeGeneration (stale
  responses dropped when query changes). IntersectionObserver on a sentinel
  with 600px rootMargin + manual "Load more" fallback; "All N results shown"
  at the end. Header shows matchTotal, not loaded count.
- 2026-11-28. Search tab loads on OPEN: empty query browses the whole ranked
  catalog (catalog_search "" matches everything), same 10-per-window infinite
  scroll. Header "All games <count chip>"; typing switches to result count.
  The old type-to-search hint and the extra catalog_page placeholder call are
  gone; placeholder count comes from the browse payload's total.

## Metadata + official Steam art (2026-11-28)

- Two seeds now, user decision: catalog+downloadUrl (data/catalog_top100.json,
  user edits links himself) and metadata (data/metadata_top100.json, generated
  from OFFICIAL Steam store APIs, never Ascendara images).
- db: GAME_METADATA_SCHEMA -> game_metadata table (id PK, steam_app_id,
  description, developers/publishers/genres JSONB, release_date, header_image,
  website, metacritic, updated_at). GameMetadata row + validate in reka-db.
- api: migrate() runs BOTH schemas; startup seeds BOTH files; routes
  GET/POST /games/{id}/metadata (POST admin-key). reka-seed-metadata binary.
  Generator: cargo run -p reka-backend --example generate_metadata_json
  (storesearch exact-name match -> appdetails, 1.2s spacing; 96/100 resolved;
  Minecraft/Hytale/PC Building Sim 2/FIFA 16 have no official Steam app).
- steam.rs: resolve_title uses store.steampowered.com/api/storesearch, EXACT
  normalized-name match only (a neighbour like Minecraft Dungeons is refused),
  disk-cached incl. negative results, 1.2s spacing. catalog_cover command takes
  optional title; covers.js keys title-fallback entries t:<title>:<kind>;
  GameCard/Home hero/GameDetail pass title when steamAppId missing.
- catalog::fetch made pub for examples. Dockerfile bakes metadata_top100.json.
- Verified live: MECCHA CHAMELEON 4704690, Forza Horizon 6 2483190, PEAK
  3527290, Red Dead Redemption 2668510 resolve; Minecraft/Hytale -> None.
- 2026-11-28. VERIFIED root cause of "still no art" after title resolver:
  2025+ Steam apps (PEAK 3527290, MECCHA 4704690, FH6 2483190) serve headers
  ONLY at content-hashed store_item_assets URLs; legacy
  cdn.akamai.../steam/apps/{id}/header.jpg returns 404, and cover() cached
  .missing markers from those 404s. Fix: steam::header_url(app_id) reads
  official appdetails header_image (disk-cached {id}-header.url, "0"=none,
  host allowlist shared/cdn akamai+fastly only), tried in cover() before
  writing the missing marker; poisoned markers deleted once. Do: when a
  Steam CDN 404s, check appdetails for the hashed URL before concluding
  "no art". Trap: .missing cache markers make a fixed fetch path look
  unfixed until cleared. Why: markers short-circuit before any network.
- 2026-11-28. Search ordering (user: "top 100 first"): browse (empty query)
  already uses page() = full weight ranking, top-100 lead. Typed queries now
  tier in search_window: exact title > prefix > title-contains > category-only,
  popularity (rank index) within each tier; total counts all matches so
  10-per-window paging is unchanged. Regression test
  exact_and_prefix_matches_lead_then_popularity_within_each_tier.
- 2026-11-28. Second art root cause (user: "requiem + a lot more still
  missing"): ~13 poisoned {id}-header.missing markers from legacy-path 404s
  short-circuited cover() BEFORE the hashed-URL fallback could run, for games
  that DO have appIds (Requiem 3764200 etc). Fix in cover(): a header marker
  is honoured only when steam-search/{id}-header.url exists (appdetails was
  consulted; "0" = genuinely none). Markers now self-heal, no manual deletion.
  Verified: 2095420/3595230/3768760 healed to real bytes. 64 of 5088 index
  games lack steamAppId; title resolver handles those that exist on Steam
  (Silent Hill 2, Digimon); Minecraft/Hytale/FIFA/PC Building Sim 2 have no
  Steam page and keep initials by design.

## Ascendara OnlineFix research (2026-11-28, read-only, public repo main)

- Ascendara does NOT download OnlineFix64.dll from any API. The fix DLLs ship
  INSIDE the game archive (SteamRIP pre-installed folders already contain
  OnlineFix64.dll + OnlineFix.ini). Reka's extracted Schedule I folder has them.
- electron/modules/compat/onlinefix-parser.js: scans game root + exe dir + UE
  Binaries/Win64 dirs for MARKER files (OnlineFix.ini, steamfix.ini, winmm/
  dlllist.txt, launch_data.of*, emp/custom.dll...). steam_api*.dll alone is NOT
  proof (regular games have it). Reads FakeAppId/RealAppId from ini [Main];
  default fake=480 (Spacewar). Builds WINEDLLOVERRIDES list (native,builtin
  per DLL). Result cached in {game}.ascendara.json .onlineFix, rescan >7 days.
- Launch (Linux/mac proton.js): env WINEDLLOVERRIDES=overrides,
  SteamAppId=SteamGameId=fakeAppId(480); forces Proton-direct (not UMU) when fix
  detected; REQUIRES native Steam client running (pgrep -x steam; Windows:
  tasklist steam.exe) else SteamNotRunningDialog with steam://open button.
  The fix talks to the RUNNING Steam client as Spacewar for multiplayer.
- Windows launch: no env tricks needed; GameHandler just spawns the exe with
  cwd=exe dir; the fix DLLs sit next to it and hook steam_api themselves.
- dllGuard.js: pre-launch READ-ONLY check that fix DLLs weren't quarantined by
  antivirus; blocks launch with clear message. dllRepair.js: restores ONLY
  approved release-specific DLLs from repair.ascendara.app via signed manifest
  (auth bearer, schema/release/filemap validation, hash+size caps) — this is
  for legit runtime DLLs, NOT for fetching OnlineFix.
- Steam "sync": (1) gameAppId.js finds real appId from emu ini/steam_appid.txt
  for achievements; (2) AchievementWatcher fetches schema via
  api.ascendara.app/api/proxy/steam/achievements?appid=; (3) steamShortcuts.js
  adds games as non-Steam shortcuts (shortcuts.vdf, only while Steam closed)
  launching via ascendara://play so playtime/achievements still tracked.

## Play path phases 1+2 (2026-11-28)

- onlinefix.rs: port of Ascendara onlinefix-parser. Marker scan (root +
  scan_dirs incl UE Binaries/Win64), ini [Main] FakeAppId/RealAppId, default
  480 Spacewar; real falls back to fake. steam_api alone never a marker.
  is_marker_name pub for the launch guard. Verified on real Schedule I:
  fake=480 real=3164500, overrides custom=n,b;onlinefix64=n,b.
- launch.rs: pick_exe (title-name match wins, else largest; SKIP_EXES
  installers/crash handlers; SKIP_DIRS redist), find_exes depth<=4,
  guard_fix re-walks markers (antivirus quarantine -> Io + restore action),
  steam_running (tasklist / pgrep -x steam), play(): Windows spawns exe with
  cwd=exe dir; macOS returns UnsupportedPlatform honestly (Wine phase later).
- Commands: scan_game, steam_status, play_game. Frontend play.svelte.js +
  Play button on Library saved+extracted rows (busy/launched/error states).
  GameDetail Play button NOT added yet (library-only for now).
- Next: macOS Wine engine choice (Homebrew wine vs GPTK bundle) = phase 3.

## Phase 3 research (2026-11-28)

- This Mac (M4): NO wine/wine64/Whisky/GPTK installed. brew wine-stable cask
  verified live: version 11.0_1, depends gstreamer-runtime cask.
- Ascendara env facts (proton.js/wine-setup.js read): WINEPREFIX per game
  (compatData/pfx), online-fix sets SteamAppId=SteamGameId=fakeAppId(480),
  WINEDLLOVERRIDES from parser; UMU path adds GAMEID/UMU_USE_STEAM=1 (Linux
  only, not needed for macOS system Wine).
- Recommendation chosen: system Wine via Homebrew cask (wine-stable) as the
  macOS engine for now; per-game WINEPREFIX under library/.reka/wine/{title};
  Steam must be running (native macOS client) for online-fix; honest
  install-hint error when engine absent. Bundled GPTK/Highball stays future.
- 2026-11-28. Phase 3 shipped: engine.rs (status/require_engine/prefix_for/
  launch_env), launch.rs macOS spawns wine with WINEPREFIX={lib}/.reka/wine/
  {title}, SteamAppId=SteamGameId=480 + WINEDLLOVERRIDES for detected fixes,
  Steam-running gate BEFORE spawn. engine_status command + Account card.
  VERIFIED installs: main brew wine-stable cask is Gatekeeper-DISABLED
  (2026-09-01); working source = gcenx/wine tap. Unsigned bundle gets
  SIGKILLed until xattr -dr com.apple.quarantine '/Applications/Wine
  Stable.app'. wine-11.0 x86_64 runs via Rosetta on M4. INSTALL_CMD carries
  both steps. Real play() on Schedule I now reaches the Steam gate (Steam
  not installed on this Mac) - honest error, no fake success.

## Library detection (2026-11-28, all three routes)

- installed.rs: reka.json sidecar per game folder ({title,folder,catalogId,
  steamAppId,source[reka|manual|steam],exe,onlineFix}). scan_root descends ONE
  level into the DOWNLOADS_CONTAINER ("Downloads") because download/mod.rs
  installs at {library}/Downloads/{title} - BUG FIXED: "downloads" was in SKIP
  so our own games vanished on rescan (regression test
  a_reka_game_in_the_downloads_container_survives_a_rescan). Folder = sidecar
  OR a plausible exe (launch heuristics); redist/.reka skipped; never follows
  symlinks out. record_download writes the sidecar after an extract (non-fatal),
  resolves steamAppId so rescan matches the card. is_game_at + list_library_roots
  (folder + its Downloads) exported for commands/tests.
- steam_import.rs: roots from ~/Library/Application Support/Steam (mac) /
  Program Files (win), VDF parse (tokenizer + recursive), every
  appmanifest_{id}.acf, StateFlags&4=installed, skip appid 228980/redist,
  types dlc/tool/music/config/demo/hardware, installdir must stay inside
  steamapps/common (Path::canonicalize-free containment). Launch URI
  steam://rungameid/{id}; play_steam re-validates the shape then spawns the OS
  handler via uri_command (open / cmd start / xdg-open) - NOT the open crate,
  which was removed from the workspace in an earlier phase,
  refuses traversal/foreign URIs (4 tests). Steam absent -> Io with install
  action. 7 parse/accept tests + 4 play tests.
- Commands: scan_library(roots), import_folder(folder,title), import_steam,
  play_steam_uri(uri), all registered.
- Frontend installed.svelte.js: PLAIN module (no runes) with a subscribe fn
  so it is node-testable (the esbuild-svelte plugin does not load .svelte.js;
  only .svelte files go through it, but node --test must import it directly).
  mergeDetected dedupes by folder/title, keeps the richest record (reka>steam>
  manual), survives scan failures. addFolder/importSteam/playOne (Steam games
  launch via play_steam_uri, not play_game). Library.svelte scans on mount via
  $effect on libraryFolder; sections Detected / Reka downloads / Steam import;
  Play wired for all sources. 5 store tests. playState keyed by folder path
  (was job.key for saved rows -> mismatch).
- Verified live on this Mac: scan of /Volumes/Dev/users/Dev/Downloads finds
  Schedule I via the Downloads container, source=reka, id=AeDxvd, app=3164500,
  fix=true, nested exe resolved. Steam scan finds 0 (Steam not installed)
  - correct, not an error.

## Play: Steam-not-running dialog (2026-11-28)

- User rejected a bare "Start Steam" button: Play must CHECK Steam first and
  only then offer to start it. Modelled on Ascendara: gate fires in the
  launch path (their proton branch, games.js ~1044) and sends
  steam-not-running-warning; dialog = Start Steam (shell.openExternal
  "steam://open", 2s spinner, closes) + OK. They do NOT auto-retry the
  launch. Deliberately NOT ported: their hideSteamWarning localStorage opt-out
  - it skips the check and launches into a broken game; our gate stays
  authoritative.
- Key research fact: Ascendara gates Steam ONLY in the Linux/Proton path. On
  Windows the fix talks to the user's own client and launch is not blocked.
  So our gate lives in play_macos, not in the Windows path.
- Reka shape (no event bus needed): new Code::SteamNotRunning
  ("steam-not-running") mirrors in errors.js (now 7 rust codes, list also
  gained the previously missing rate-limited). launch::steam_gate(detected,
  running) is pure/testable; require_steam() wraps it with the live check;
  start_steam() uses the shared handler_for(uri) -> "steam://open" (macOS
  open / win cmd start / xdg-open). Command start_steam registered.
- Frontend: play.svelte.js steamDialogFor(error) is the single branch rule
  (needs the exact code AND a non-blank message); Library.svelte keeps
  steamDialog state and renders SteamNotRunningDialog (scrim/panel,
  Escape + backdrop close, focus restore, Start Steam -> start_steam, spinner,
  relabels to "Steam started" then "Press Play again").
- Verified live on this Mac: steam_running=false, wine=true, play(Schedule I)
  returns "steam-not-running" wire code. Dialog proven by svelte/server SSR
  render (11 markup assertions: role=alertdialog, labelled, buttons, icon,
  no injection); browser pane can't reach it (no Tauri bridge). SSR build also
  caught an a11y warning - backdrop close now via onScrimClick target check,
  no click handler on the panel.
- Next when user installs Steam: confirm --linux-steam-path style handoff is
  not needed for plain wine, and test a real online-fix session.

## GoFile download research (2026-11-28, read-only, no code changed)

Source: Ascendara binaries/AscendaraDownloader/src/{providers.rs,pipeline.rs,http.rs}
(read at main, commit unknown). BuzzHeavier/Pixeldrain are plain file URLs - our
Direct path already works, which matches the user's report. GoFile is NOT.

GoFile flow (a /d/{contentID} is a FOLDER, not a file):
1. POST https://api.gofile.io/accounts (no body) -> data.token. VERIFIED LIVE
   today: HTTP 200, keys id/rootFolder/tier/token. Anonymous account, no signup.
2. Every API call sends: User-Agent, Origin: https://gofile.io,
   Referer: https://gofile.io/, Bearer <token>, and
   X-Website-Token = SHA256 hex of
   "{UA}::{token}::{unix_ts/14400}::{secret}" (slot = 4h window) and X-BL: en-US.
   secret comes from api.ascendara.app/app/json/gofilesecret, hardcoded fallback
   "f4s58gs6". The token+secret hash is the part tied to THEIR server.
3. GET contents/{id}?cache=true&sortField=createTime&sortDirection=1
   (password, if any, sent as hex(sha256(password))). type=folder -> recurse
   children (bail if childrenCount > children.len() = truncated listing);
   file -> node.link is the real download URL, fetch node separately if absent.
4. Actual download: same cookie jar accountToken=<token>; Domain=.gofile.io;
   Path=/; Secure + Referer https://gofile.io/. Domain-scoped so CDNs never
   get the token. Multi-file: download_batch, one progress bar.
Errors mapped: error-rateLimit/429 -> GofileBusy (retry ~5x w/ backoff),
passwordRequired/Wrong/notFound/notPublic -> fatal w/ message; UA env GF_USERAGENT.

Security guards worth copying: reject filenames with / or \, duplicate names
across folder, non-https or userinfo-bearing link URL, names colliding with
their own metadata files (.ascendara.json/.ascpart).

Us: providers.rs maps Host::Gofile direct ONLY for /download/direct/... paths;
/d/{id} has no direct link, so a pasted GoFile share link is rejected
("points to a page, not a file"). We set NO User-Agent (ureq default) - GoFile
likely blocks that. To support GoFile we must implement the account+contents
API ourselves (X-Website-Token secret is theirs; likely we send without it, or
get a token from our own API), then handle 1..N files per link.

## Share-link resolver + hidden webview (2026-11-29)

- User decision: store SHARE links (`https://buzzheavier.com/{id}`) in
  downloadUrl, not signed file links. Signed `ts.bzzhr.to/d/{id}?v=...` URLs
  expire soon after issue; that was the "links expire one by one" problem.
  Copied from Ascendara 7379ebe `binaries/AscendaraDownloader/src/providers.rs`
  (resolve_buzzheavier) and `electron/modules/app/ipc-handlers.js` (hidden
  window, will-download catch).
- `crates/backend/src/download/resolve.rs` resolves on EVERY download call, so
  Retry always gets a fresh URL. HTTP path: GET share page with
  `Referer: https://steamrip.com/`, read `hx-get=".../download?t=..."`, HEAD it
  with HX-Request/HX-Current-URL, take `hx-redirect`. Any non-2xx except
  404/410 (removed) and 429 (rate limit) becomes `Step::NeedsBrowser`. Result
  URL must pass `Source::accepts_redirect` (BuzzHeavier family) on both paths.
  The transfer sends the share page as Referer.
- `download::download` takes a `browser: FnOnce(&str) -> Result<String>`
  fallback so backend never depends on Tauri. Desktop passes
  `crates/desktop/src/provider_window.rs`: hidden `provider-N` webview (not in
  any capability = no IPC), navigation limited by
  `download::provider_window_allows`, `on_download` returns false and sends
  the URL back, 60s timeout, honours the cancel flag, window destroyed after.
- Trap: Tauri 2.12 cannot set headers/Referer on a webview load (Electron can).
  Workaround: open `https://steamrip.com/robots.txt` first, then
  `location.href = share page`, so the webview sends the SteamRIP origin as
  Referer itself. Jump only from robots.txt, never from other SteamRIP pages
  (a bounce back would loop).
- VERIFIED 2026-11-29 with curl: buzzheavier.com answers EVERY plain HTTP
  client with a Cloudflare managed challenge (403, `cf-mitigated: challenge`,
  "Just a moment..."), even `/`. So on this network the webview path is the
  one that actually runs. Whether a hidden WKWebView passes it non-interactively
  is NOT verified yet; the user runs the app. If it needs a click, the
  download fails with "did not hand over the file in time".
- Not ported: GoFile folder resolution (guest token + X-Website-Token secret
  from api.ascendara.app) and MegaDB. Those links still fail with the
  "page Reka cannot read" error.

## Index links + multi-part downloads (2026-11-29)

- User asked for a Download button on games with no pasted link (God of War
  Ragnarök). Now: a pasted `downloadUrl` in data/catalog_top100.json WINS;
  otherwise `providers::index_parts` reads the index entry's `download_links`
  (`{"buzzheavier": [..], "megadb": [..], ...}`), BuzzHeavier first, then
  Pixeldrain. GoFile/MegaDB/1fichier-only games stay "No download link".
  Live index 2026-11-29: buzzheavier on 2908 of 5086 games, megadb 2779,
  gofile 1207, pixeldrain 18.
- `RawGame.download_links` is `serde_json::Value` on purpose: one odd entry
  must not break the whole 3 MB index parse. Index cache stores raw bytes, so
  new fields need no cache bump.
- Several links under one provider = parts of ONE release (GoW Ragnarök: two
  bzzhr.to links, 94 GB). `download_file` takes `&[Source]`, resolves each part
  right before fetching it, writes all parts into one reserved folder, then
  `finish` extracts. Split RAR: only the first volume is extracted
  (`extract::is_later_volume` via unrar's part naming); unrar reads the rest.
  All archive parts deleted only after success. Disk check per part:
  part_size * (remaining + count). Progress is cumulative; total is estimated
  as done + this part's size * parts left.
- `Destination` now tracks committed files; dropping it unfinished deletes
  the partial, every part, and the folder. `write` checks the cancel flag per
  64 KB chunk (before this, Cancel only worked before the transfer started).

## BuzzHeavier file host trust (2026-11-29)

- First live run: the hidden webview DID get past Cloudflare and caught a file
  URL, but Reka refused it with "sent the download to a site Reka does not
  trust". The file URL is on a storage host OUTSIDE the BuzzHeavier domain list
  (exact host unknown: the frontend history does not keep `detail`).
- Fix: `providers::public_https` trusts any handed-over file URL that is
  https, default port, no userinfo, a dotted domain name (no IP, no
  localhost/.local/.internal/.lan). Ascendara does no host check at all here.
  The transfer may follow redirects within that same file host only.
  The error now names the host, so a future refusal is diagnosable from the
  Downloads card. The Download button's own `hx-get` endpoint must still be
  on the share page's host.

## CI and desktop release (2026-11-29)

- `.github/workflows/ci.yml`: rustfmt on ubuntu; clippy `-D warnings` plus
  `cargo test --workspace --locked` on macos-latest AND windows-latest (the only
  place cfg(windows) code compiles); frontend npm test + build on ubuntu. No
  Linux Rust job: the desktop crate needs WebKitGTK there.
- The old API release workflow was renamed `release-api.yml` (user asked for
  `release.yml` to be the desktop build). Its softprops step now uses
  `append_body: true` so it does not wipe the desktop notes on the shared tag.
- `release.yml`: prepare job fails if tag != v{tauri.conf.json version},
  creates the release with `gh release create` if missing; build matrix
  macos-latest universal-apple-darwin (dmg) + windows-latest x86_64 msvc
  (nsis, msi); `cargo tauri build --target … --bundles …`; installers uploaded
  as artifacts and with `gh release upload --clobber`. Unsigned builds.
- BUG FOUND by the first local `cargo tauri build`: `frontendDist: "dist"`
  resolved to crates/desktop/dist, but build.mjs writes frontend/dist. Dev mode
  hid it (devUrl). Fixed to `frontend/dist`. A release build had never worked.
- Release bundles ship data/catalog_top100.json via `bundle.resources`;
  local_catalog also looks in `{exe}/../Resources/` (macOS .app layout).
  Windows puts resources next to the exe, which was already a candidate.
- Lint baseline: ran `cargo fmt --all` over the whole workspace (190 diffs, all
  formatting) and fixed every clippy warning. One was a real bug: a doubled
  `#[test]` in catalog.rs left `ranking_is_by_weight_descending` unrun.

## catalog_top100.json is an override list (2026-11-29)

- User decision: keep data/catalog_top100.json only as download-link
  OVERRIDES. 86 of the top 100 games already resolve from the index's
  BuzzHeavier/Pixeldrain links; the other 14 are GoFile/MegaDB-only and need
  a pasted share link to download.
- Cleared the only pasted link (Schedule I, AeDxvd): it was a signed
  ts.bzzhr.to ?v= link, and a pasted link beats the index, so it would have
  broken once expired. The index has bzzhr.to/j5dej8wrl2cr (same id).
- The user said "then we can delete the catalog i think". NOT done: deleting
  the file also affects crates/api (seed), Dockerfile, release-api.yml, the
  two generator examples and the bundle resource. Needs a scoped decision.

## Catalog file and API server removed (2026-11-29)

- User decision ("File and API server"): every download link now comes from
  the game index's `download_links` only (`download::sources` / `ready`).
  SUPERSEDES the "catalog_top100.json is an override list" entry above and the
  "API crate (crates/api)" section: both are gone.
- Removed: crates/api (axum + sqlx server, seed bins), data/ (catalog_top100
  and metadata_top100 JSON), crates/backend/examples (both generators),
  crates/backend/src/local_catalog.rs, Dockerfile, fly.toml, .env.example,
  .github/workflows/release-api.yml, the tauri bundle resource. Not a git repo,
  so they were MOVED to ~/.Trash/reka-removed-2026-11-29/, not rm'd.
- crates/db kept (AGENTS.md layout) but trimmed to SCHEMA + GameEntry; sqlx
  dependency dropped. No server, no Postgres, no ports except dev 50101.
  SUPERSEDED later the same day: a new `crates/api` (accounts, keys, admin
  API) and Postgres came back. See "Accounts" and "Current state" below.
  SCHEMA and GameEntry themselves were deleted in #6 on 2026-11-30; the crate
  now holds only `account` and `admin_token`.
- Games whose index links are only GoFile/MegaDB/etc. show "Reka cannot
  download this game yet." (14 of the top 100 on 2026-11-29). The only way to
  enable them now is a new resolver, not a pasted link.
- scripts/api-anything (old link helper, unrelated to the API server) was
  deleted in the #6 dead-code removal on 2026-11-30, along with its 52 MB of
  gitignored node_modules. That copy is not recoverable from git; only the three
  tracked files are, from before 829c434.

## Decision: no Postgres until user features (2026-11-29)

SUPERSEDED: accounts were the first user feature, so Postgres and crates/api
exist again. Kept for the reasoning only.

- Reka reads the Ascendara index directly (`catalog.rs`, 3.1 MB JSON, 30 min
  disk cache). No server, no database.
- Postgres is planned for later, for user data: accounts, our own ratings,
  synced libraries, our own download links. It needs an API server in front;
  never ship database credentials in the desktop app.
- When it lands, the shape is a server that imports the Ascendara index on a
  schedule, adds our own rows, and serves the merged result.
- `crates/db` stays as the stub for that schema. The old `crates/api` and its
  sqlx code are in `~/.Trash/reka-removed-2026-11-29/` if a reference helps.

## Repository and app icon (2026-11-29)

- The project is a git repo now. Remote: git@github.com:rekabytes/reka-gaming.git,
  branch `main`. First commit eb4e876.
- The app icon is drawn by `scripts/make-icon.py` (standard library only), in the
  pixel style of the RekaBytes RO3 brand (`../rekabytes-brand`). To change it, edit
  the script, write `crates/desktop/icons/source.png`, then run
  `cargo tauri icon icons/source.png -o icons` in `crates/desktop`, and delete the
  `android/`, `ios/`, `Square*Logo.png` and `StoreLogo.png` it adds. Reka ships for
  desktop only.

## Release flow, Windows CI fixes, Defender exclusion (2026-11-29)

- release.yml now follows Hibiscus' release-desktop.yml: semver tag that matches
  tauri.conf.json and Cargo.toml, commit on main, one job per OS with fixed file
  names and SHA-256 receipts, actions/attest provenance, SHA256SUMS, and a draft
  release you publish by hand. Action SHAs are copied from Hibiscus. The updater
  signing was left out because Reka has no updater.
  SUPERSEDED: the workflow now publishes the release itself, and since v0.1.6
  it has the Tauri updater (sign_updates job, latest.json). See "Current
  state".
- The first CI run on GitHub showed the Windows build never compiled:
  `compat::is_executable` used `std::os::unix`, and `install::run_elevated`
  returned an `i32` exit code as `u32`. Newer clippy also flagged `sort_by` with a
  lowercase key. A local `cargo check --target x86_64-pc-windows-msvc` cannot
  catch this because `ring` and `unrar_sys` need the Windows SDK headers. Only the
  windows-latest CI job compiles the Windows code.
- `defender.rs` adds or removes the library folder as a Windows Defender exclusion,
  ported from Ascendara's `folder-exclusion` handler (commit 7379ebe). It checks
  `Get-MpComputerStatus`, runs Add/Remove-MpPreference elevated, and confirms the
  change by having the elevated process write the exclusion list to a temp file.
  Windows hides that list from non-admin processes. A declined UAC prompt exits 1223
  and maps to `Code::Cancelled`. The user opts in from Account (Windows only). The
  frontend remembers the excluded folder in localStorage `reka.excludedFolder`.
  It has not been run on Windows.

## Releases publish themselves (2026-11-29)

- v0.1.1 first went out as a draft. Publishing it by hand went wrong: "Draft a
  new release" on the existing tag made a second, empty published release while
  the draft with the files stayed hidden. The empty one was deleted and the
  draft published by ID.
- release.yml now publishes the release itself (`--latest`, no draft). An empty
  release on the tag is filled and published. Two releases on one tag, or a
  published release that already has files, stop the job with an error.
- `gh release view TAG` and `gh release delete TAG` are ambiguous when a tag has
  two releases. Use the release ID from `gh api repos/OWNER/REPO/releases`.

## Accounts: API server and Reka Bytes sign-in (2026-11-29)

- This replaces "no Postgres until user features": accounts are the first
  user feature. `crates/api` (reka-api) is back, axum + sqlx + Postgres, on
  port 50100. Every route is under `/v1`. Full write-up in `docs/accounts.md`.
- The pattern is copied from Rooxcode's Hibiscus device sessions, not a JS
  SDK. The "SDK" is the `openidconnect` crate on the server. The app does PKCE
  in the system browser with a loopback callback. The server redeems the code,
  verifies the ID token, upserts `users` by issuer + subject, and issues its
  own 43-char tokens (stored only as SHA-256).
- Loopback ports 50102 to 50104 at `/oauth/callback`. auth-rekabytes matches
  redirect URIs exactly, so all three must be registered for `reka-gaming` as a
  public client (no OIDC_CLIENT_SECRET). Not registered yet as of this note.
- `reka-db` holds the shared request/response types and the SQL in
  `migrations/`, applied with `sqlx::migrate!("../db/migrations")` from the
  api crate. Keep sqlx out of reka-db, or the desktop app ships a driver.
- Local Postgres tests: `REKA_TEST_DATABASE_URL=postgres://localhost/postgres
  cargo test -p reka-api`. Skipped when unset, so CI skips them.
- ureq 3 returns HTTP 4xx/5xx as errors unless the agent sets
  `http_status_as_error(false)`. account.rs needs that to read `{code}` bodies.
- clippy's MSRV lint fires on `Option::is_none_or` (1.82) because the workspace
  says 1.77.2. Use `matches!` instead of bumping the MSRV.

## reka-api Docker image (2026-11-29)

- The user self-hosts the API from a Docker image. release.yml builds it like
  Rooxcode's release.yml: an `api-test` job (postgres:17 service, sets
  REKA_TEST_DATABASE_URL) gates an `image` job that pushes
  ghcr.io/rekabytes/reka-api:{X.Y.Z, X.Y, latest} for linux/amd64. The publish
  job now needs `image` too. A manual run builds the image without pushing.
- `crates/api/Dockerfile` builds from the repo root and copies all of
  `crates/`, because the workspace needs every member to resolve. Only
  reka-api compiles. `.dockerignore` keeps node_modules, target and .env out.
- The runtime image has no curl. `reka-api healthcheck` does GET /health with
  std TcpStream; the Dockerfile HEALTHCHECK uses it.
- `compose.production.yaml` runs the image with its own Postgres, API on
  127.0.0.1:50100 only. Settings in crates/api/.env, POSTGRES_PASSWORD in .env.
  Verified 2026-11-29 with a locally built arm64 image: healthy, non-root,
  migrations applied, routes answer. The amd64 build has only run in CI.
- A new GHCR package from an org repo starts private: the server needs
  `docker login ghcr.io` with read:packages, or make the package public.

## Activation keys (2026-11-29)

- The user wants admin-made keys that users redeem to unlock the app, and an
  ADMIN WEB APP to create keys and see who uses them. Correction 2026-11-29:
  an earlier session read "ya i want to easily create key and check who use
  it" as agreement to a command-line-only admin. It was a request for the web
  app; the user had to repeat it. When a reply to "do we need X?" asks for
  what X provides, build X. The `reka-api keys` commands stay as a fallback.
- The admin must copy ROOXCODE's operator auth, not Reka Bytes sign-in (a
  session started on Reka Bytes OIDC for admin and the user stopped it).
  Rooxcode (`docs/admin-api.md`, `docs/environment.md`,
  `packages/backend/src/api/operator_auth.rs`): ADMIN_USERNAME, ADMIN_PASSWORD,
  ADMIN_TOKEN_SECRET, ADMIN_URL_KEY all set or admin returns 404; login page
  only at /login?key=<ADMIN_URL_KEY>; backend checks the password and issues
  an 8-hour HS256 token; sessions in Postgres for sign-out revocation; login
  rate limit; HttpOnly cookie; Origin check on writes; audit log. Rooxcode's
  admin is a separate Next.js service proxying /api/admin/v1/* to the backend.
  Before designing anything that has a Rooxcode or Hibiscus counterpart, read
  that counterpart first.
- A key belongs to one account (not one PC), with `--devices` PCs (default 3).
  A sign-in past the limit ends the idlest device session. `--days` counts
  from redemption. 5 wrong keys per 10 minutes per account.
- The lock is off unless the server sets REKA_ACTIVATION_REQUIRED=true, so the
  app is not locked before the `reka-gaming` client is registered. The app
  caches the flag in gate.json so blocking the server does not unlock it.
  Offline grace: 7 days after the last successful /v1/me (`Stored.checked`).
- Shared gate helpers live in `frontend/src/lib/activation.js` because App,
  Account and the activation feature all use them. A feature never imports
  another feature's file.
- Honest limit, told to the user: the app check can be patched out. Keys only
  protect what the server serves, and downloads do not go through it yet.

## Admin console built (2026-11-29)

- `crates/admin` (reka-admin) is the Rooxcode-style admin: a Rust axum server
  in place of Rooxcode's Next.js admin, serving Svelte pages from
  `frontend/dist` and forwarding an allow-list of `/api/admin/v1/*` to
  reka-api with the token from an HttpOnly cookie. Port 50105.
- reka-api has `/admin/v1/{session,overview,keys,keys/{id},keys/{id}/revoke,users,audit}`
  behind ADMIN_USERNAME/PASSWORD/TOKEN_SECRET/URL_KEY (all four or 404),
  ENV=production length rules, 5 logins a minute, `admin_sessions` and `audit`
  tables (migration 0003). The token code is `reka_db::admin_token`, shared by
  both crates.
- release.yml image job is a matrix: ghcr.io/rekabytes/reka-{api,admin}.
  compose.production.yaml runs postgres + api + admin. Self-hosting guide is
  `docs/self-hosting.md`. The user hosts on a home server and imports images
  themselves; they pick the API domain themselves.
- Verified: cargo tests on Postgres, a curl end-to-end run, and the compose
  stack with locally built arm64 images. The amd64 images only build in CI.
- Gotcha: `npm install` in a new frontend folder must run for real (not a
  copied node_modules) so package-lock.json exists for `npm ci` in Docker.

## Production on rkb (2026-11-29)

- The user's home server is `rkb` (`ssh rkb`, user rekabytes, docker group,
  no sudo for me). It runs Coolify for other projects, but Reka is NOT in
  Coolify: the user chose plain compose plus a Cloudflare tunnel, like RO3.
- Stack: `/mnt/storage/reka-gaming/compose.yaml` (project `reka-gaming`):
  postgres:17-alpine, reka-api on `10.0.0.1:50100` (admin API on 50110,
  internal only), reka-admin on `10.0.0.1:50105`, site (nginx:alpine) on
  `10.0.0.1:50106`. 10.0.0.1 is docker0, which the bridge-network cloudflared
  containers reach, the same pattern as `ro3-download` (10.0.0.1:5390).
- Secrets: `.env` (REKA_VERSION, POSTGRES_PASSWORD), `api.env`, `admin.env`,
  and `admin-login.txt` (admin URL with key, username, password), all 0600,
  generated on rkb. Never print them; tell the user to `cat` them.
- api.env: issuer https://auth.reka-bytes.my/api/auth, client `reka-gaming`
  (already registered with loopback 50102-50104), ENV=production,
  REKA_ACTIVATION_REQUIRED=true (turned on 2026-11-29).
- Public hostnames (Cloudflare Zero Trust, the user adds them in the
  dashboard; tunnel routes are not on rkb): api-rkb.submini.art ->
  http://10.0.0.1:50100, ad-game.submini.art -> http://10.0.0.1:50105,
  game.submini.art -> http://10.0.0.1:50106. They are on the tunnel run by
  the `blissful_williamson` cloudflared container (restart policy `no`, the
  same as RO3's tunnel `recursing_lamport`).
  submini.art is on Cloudflare nameservers.
- GHCR packages reka-api and reka-admin are public; rkb pulls without login.
- Upgrade: follow `.agents/skills/reka-release/SKILL.md` step 5 (backup,
  carry over compose changes, REKA_VERSION, pull, up -d, live checks).
- From v0.1.4, release.yml compiles `REKA_API_URL=https://api-rkb.submini.art`
  into the desktop app (top-level env) and greps the built app for it. Turn on
  REKA_ACTIVATION_REQUIRED on rkb only after users have v0.1.4 or later.

## PC lock, sharing alerts and bans (2026-11-29)

- The user asked to lock the app to one device ("mac address or etc") and see
  sharing in the admin with a ban. Chosen: the OS machine ID, not the MAC
  (randomised on Wi-Fi, changes with VPNs). macOS `ioreg -rd1 -c
  IOPlatformExpertDevice` IOPlatformUUID, Windows `reg query
  HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid /reg:64`. Sent as
  sha256("reka-gaming-machine-v1:" + lowercase raw), 64 hex.
- Sent in SessionRequest.machine_id and the `x-reka-machine` header on every
  bearer request. A session's tokens from another machine end the session
  (`copied_session` alert). Sessions with NULL machine_id (older apps) skip it.
- Keys bind PCs in `key_machines` up to max_devices (default now 1). The old
  "evict the idlest session" rule is gone. A PC past the limit gets
  `device_blocked: true` in /v1/me and a `second_pc` alert (one per day per
  account, PC, kind). Admin "Reset PCs" clears the binding.
- Bans: users.banned_at/ban_reason. authenticate() returns 403
  account_banned with the reason; sign-in is refused. The app saves the ban
  in account.json (`Stored.banned`) and locks even when activation is not
  required and even offline.
- Tests that call /v1/me for a session opened with a machine ID must send the
  header (`on_pc` helper in crates/api/tests/support/mod.rs), or the session is
  ended as copied. That is the rule working, not a bug.
- Process rule from the user (also in ~/.claude/CLAUDE.md): do only the named
  action. A question gets words only. No version bumps, tags, releases or
  deploys unless asked in that message. "Continue X" when X is done: say so,
  list what is left, wait.

## Releases: desktop updates itself, server is redeployed (2026-11-29)

- The user wants automatic update detection for the DESKTOP APP only (Tauri
  updater, copied from Hibiscus: sign_updates job, latest.json). Not for the
  server or admin. An earlier session built a cron auto-upgrade for rkb; the
  user rejected it ("the one i want update detect is desktop app not webapp").
- "Release new tag" = the whole procedure in `.agents/skills/reka-release/`:
  bump, tag, watch every job, check assets and images, then redeploy rkb by
  hand in the same turn (backup, carry over compose changes, REKA_VERSION,
  pull, up -d, live checks).
- Rooxcode and auth-rekabytes on rkb run `:latest` images in Coolify. Their
  repo compose files pin a version variable; the live setup does not. Check
  the live setup, not only the repo file, before copying a pattern.

## Loading flicker (2026-11-29)

- The user saw loaders "spin or pulse in under 0.2 s". The animation timings
  were 0.7 to 1.6 s; the real cause was loaders appearing for a split second
  because tab screens remount and reload on every switch. Fixed with
  `Delayed` (300 ms before any loader), module-level caches per tab, skeletons
  for cards and banners, `--motion-*` tokens, and `animation: none` for
  Reduce motion. Library got a hero banner (Steam hero + logo) and art cards.
- Do not name a Svelte prop or variable `state`: it shadows the `$state` rune
  and silently breaks reactivity (the build warns).

## Download page game.submini.art (2026-11-29)

- `site/` in the repo: static `public/` (index.html, site.css, site.js,
  detect.js, icon.png) plus `nginx.conf`, no build step. `detect.js` shows ONE
  installer: Windows setup .exe or the macOS .dmg (universal, Apple Silicon and
  Intel). Phones, tablets, Linux and iPad-as-Mac get a note. Links use
  `releases/latest/download/<file>`, so releases need no site change; version
  and size come from the GitHub latest-release API. Tests: `site/tests/`, run
  in CI.
- On rkb: files in `/mnt/storage/reka-gaming/site/`, compose service `site`
  on 10.0.0.1:50106, copied over by tar (macOS tar warns about
  `com.apple.provenance` xattrs; harmless). Cloudflare: game.submini.art.
  Verified live over HTTPS with CSP, DENY framing, nosniff, no-referrer.

## Windows extraction, Ascendara's rules (2026-11-29)

- A user on Windows got "The archive contains an unsafe path and was not
  extracted" for MECCHA CHAMELEON. Not antivirus: `extract.rs` refused any
  `\` in entry names, and unrar on Windows reports `Game\bin\game.exe`, so
  nearly every Windows RAR failed. The user asked to copy Ascendara.
- Now ported from Ascendara (`binaries/AscendaraDownloader/src/util.rs`
  `clean_member_name` + `member_path`, `archive.rs` extract_rar/zip, read
  through `gh api repos/ascendara/Ascendara/contents/...`; no local clone):
  `\` and `/` are separators; refuse empty, absolute, drive letter, and any
  part that is empty, `.`, `..`, ends in space or dot, has a control char or
  `:<>"|?*`, or is a device name (CON, PRN, AUX, NUL, CONIN$, CONOUT$,
  COM1-9, LPT1-9). No writing through symlinks or reparse points. Skip dirs,
  links (`rar_link`, zip `is_symlink`), split-before RAR parts, `.url` and
  `_CommonRedist`. RAR opens with password `steamrip.com`; each RAR file must
  match `unpacked_size`. Ascendara's own name tests are ported verbatim.
- Not checked on a real Windows RAR. A failed download keeps its archive
  parts; the user re-downloads after updating.

## Current state (2026-11-29, end of session)

- Released and live: v0.1.8 (tag on 2961ad4; commits 866e90b extraction fix,
  ecadbbd loading fixes, 000c3e8 Library art, 0afe70e download site, eed6076
  docs). Everything is committed and pushed; the working tree was clean.
- rkb: api and admin 0.1.8, site (nginx:alpine, files identical to the tag),
  Postgres with migrations 0001-0004, REKA_ACTIVATION_REQUIRED=true. Backups
  `backups/reka-before-0.1.7.sql.gz` and `reka-before-0.1.8.sql.gz`; old
  files `compose.yaml.before-0.1.7`, `compose.yaml.before-site`,
  `.env.before-0.1.7`, `.env.before-0.1.8`.
- Live and checked: api-rkb.submini.art (admin API 404 there),
  ad-game.submini.art (keyed login, sign-in works), game.submini.art (200,
  links resolve to the latest release).
- v0.1.6 is a tag with NO published release: its api-test failed on a test
  database drop race (fixed with `DROP DATABASE ... WITH (FORCE)`).
- Updater: the user generated the key (`~/.tauri/reka-gaming.key`, private,
  never touch it) and set the TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) secrets;
  the public key is in tauri.conf.json. Apps before v0.1.6 have no updater;
  v0.1.8 is the first release a v0.1.7 install can update to by itself.
- Not done or not checked: the admin URL key from a user screenshot is NOT
  rotated (user said "not now"). Downloads still come straight from the
  Ascendara index (option 2, our own links behind the API, not started).
  Nobody has tested the in-app update 0.1.7 -> 0.1.8, the Windows extraction
  fix on a real RAR, the Windows machine ID on Windows, or the download page
  and Library redesign in a real browser or app window.
- Shell gotcha: macOS `shasum` and Linux `sha256sum` print paths
  differently, so compare site files one by one, not as one combined hash.

## Download site restyle: Launcher dark + three.js (2026-11-29)

- User picked direction A (match the app palette) and a background-only scene.
  site/public/scene.js: pure gates shouldRender/pixelRatio + start(); one
  Points cloud (1400) + GridHelper horizon, DPR capped 1.5, pauses on
  visibilitychange and when scrolled out, disposes on stop.
- three.js r180 vendored at site/public/vendor/ (three.module.min.js +
  three.core.min.js, 708K). The min build is NOT standalone: it imports
  ./three.core.min.js, so both files must ship. No CDN, so nginx CSP unchanged.
- Loaded by dynamic import in site.js AFTER the download button is wired;
  failure returns null and body keeps the CSS glow (no .has-scene class).
  Canvas hidden by CSS under 768px and for prefers-reduced-motion, and the JS
  gate refuses those too. Tests: site/tests/scene.test.js (8), CI command
  node --test site/tests/*.test.js unchanged.
- Do: keep every id (download, download-label, download-detail, version,
  other-link) and the exact SmartScreen / xattr wording; the builds are
  unsigned, so those steps are load-bearing. Trap: `new THREE.GridHelper?.()`
  is a SyntaxError (optional chain after new). Why: it broke the whole module,
  so even the pure tests failed to import.
- PointsMaterial without a map draws hard SQUARES (looked like pixel noise).
  Fixed with a 32px radial-gradient CanvasTexture + AdditiveBlending,
  depthWrite false, size 0.16; generated in-page so CSP needs no data: img-src.
  map.dispose() added to stop().
- Verified in a real browser at 127.0.0.1:50107: scene renders, no console
  errors, live version 0.1.8 filled in, only the visitor's OS install panel
  visible, no-WebGL path returns null with the button intact.

## Download page redesign (2026-11-29)

- game.submini.art redesigned from a mockup the user approved: floating top
  bar, hero with one OS download button, a Library app window drawn in CSS
  (no screenshots yet), feature cards, Pricing (RM 58 lifetime key, one PC
  per key), how to order via Discord https://discord.gg/cQsJX5gbt or Telegram
  https://t.me/rekagaming_official, install help, closing download button.
- The user asked to remove GitHub from the page: no GitHub links or text.
  The installer URLs still point at GitHub release assets, which is fine.
- nginx CSP is `style-src 'self'`: inline `style=""` attributes are blocked,
  so every style lives in site.css. Icons are an inline SVG sprite.
- A three.js particle background (`scene.js`, `vendor/`, `tests/scene.test.js`)
  was tried, never committed, and deleted at the user's request. Keep the page
  free of heavy libraries; the CSS glow is the background.

## Sellers: resellers and the free seller (2026-11-29)

- The user's terms: RM 20 a key for resellers, paid up front on Discord or
  Telegram (no online payment: Stripe will not take a game site). One free
  seller at RM 0 with a cap of 20 keys a month. Only the admin resets PCs or
  revokes keys.
- Built: migration `0005_sellers.sql`; `crates/api/src/sellers.rs` (seller
  API `/seller/v1` and admin `/admin/v1/sellers*`, both on the internal admin
  listener); `reka_db::admin_token::{issue_seller, verify_seller}` with
  audience `reka-seller`; reka-admin `Side::{Admin, Seller}` in `lib.rs` with
  `/seller/login?key=<SELLER_URL_KEY>`, its own cookie and allow-list; Svelte
  `features/sellers/Sellers.svelte` (admin) and `features/seller/` (seller).
- Balance is in keys, not ringgit. Prices are stored in sen. A seller's
  monthly cap resets at midnight Malaysia time (UTC+8), `sellers::month_start`.
- The free seller is not a separate role: a seller with price 0.
- Going live needs `SELLER_URL_KEY` in `admin.env` on rkb (16+ characters,
  different from ADMIN_URL_KEY). Until it is set, the seller page is 404 but
  the Sellers admin page works.

## Library art: how a folder becomes an appId (2026-11-29)

- Issue #15 fix. Search cards carry `steamAppId` from the index, Library items
  often do not, so `catalog_cover` fell straight to Steam store search, which
  accepts only an exact name match and cached its `0` miss forever.
- `crates/backend/src/library_match.rs` owns folder-to-index matching: `fold`
  (punctuation to `_`, bracketed groups dropped) then `fold_bare`, which also
  drops packer tags, `v1.2.3`, `Build 123`. Two keys per title, exact and bare.
- Art may come from a stripped name match, but `catalogId` (the link to the game
  page) only from an exact title match. A packer name must never open a wrong
  game's page.
- Ambiguity answers with nothing. Verified against the live index cache on
  2026-11-29: 5,024 rows carry an appId, 3,014 of them hold bracketed text, and
  30,144 decorated lookups returned 0 wrong games. Three folded keys are shared
  by two different games (`final_fantasy_iii`, `final_fantasy_iv`,
  `mr_president`: originals plus remasters) and are retired on purpose.
- A folder named `[Title] [Online Fix]` stays unmatched. The whole title sits in
  brackets, so group-stripping erases it. Measured: a bracket-recovery fallback
  added 0 correct answers on the real index, so it buys risk and nothing else.
- Do: put the cheap local lookup first and the network one behind a `match`, not
  `Option::or`. Trap: `a.or(network_call()?)` reads like a fallback but Rust
  evaluates the argument eagerly, so the call happens on every card. Why: the
  point of the index lookup is to stop per-card Steam requests. Fix: `match a {
  Some(id) => id, None => network()? }`.
- `catalog::with_titles` caches the built table for 10 minutes and backs off 60
  seconds after an empty build, so an offline Library cannot start one 3 MB
  index fetch per card. It holds its lock during a rebuild on purpose, so
  callers share one fetch, which means it may only be called from a blocking
  thread. `catalog_refresh` sets the `TITLES_STALE` flag instead of taking the
  lock, so a refresh never waits behind a fetch. Reach for this instead of
  calling `titles_by_folder_name` per item.
- Offline, the title table falls back to `index.json` of any age
  (`stale_index`). `load_index` itself still ignores a copy older than 30
  minutes and goes to the network, so anything new that must work offline
  needs the same fallback.
- The issue text named `frontend/src/ipc.js` for the cover queue. The file is
  `frontend/src/lib/covers.js`. Other issues in the #14 map may carry the same
  kind of stale path, so read the file before editing from an issue.

## PR #16 review: three bugs and how they were found (2026-11-29)

- Bug 1, wrong art. `fold_bare` dropped any run of 2+ numbers, so `Portal 2
  1.0.2` folded to `portal` and showed Portal's art. Rule now: in a run after a
  title word, the first number is the instalment unless it is 0 or 1 (versions
  start there, sequels do not). A run that opens a title stays whole
  (`1-2-Switch`). A version marker (`v1`) only swallows the numbers right after
  it. A sequel the index lacks (`Some Game 3 1.0`) now matches nothing instead
  of the first game.
- Bug 2, freeze. `with_titles` held a `std::sync::Mutex` across a 60 second
  index fetch, and `catalog_cover` ran it inside an `async fn`. Fixed by
  running `catalog_cover`, `scan_library` and `import_folder` through
  `off_runtime` (in `crates/desktop/src/lib.rs`), a `spawn_blocking` wrapper.
- Bug 3, offline. The title table read `load_index(30 min)`, which skips a
  stale file and fetches, so an app started offline never matched a folder
  that session even with a valid index on disk.
- How to find this kind of bug in a matcher. Trace one concrete input token by
  token through the code, then try the cases a happy-path test set skips: a
  sequel with a version (`X 2 1.0.2`), a version starting above 1
  (`Cyberpunk 2077 2.1`), a title that opens with numbers (`1-2-Switch`), a
  sequel the index lacks, and words after a version marker. Write each as a
  test that names the wrong game it would have shown. A miss costs a picture.
  A wrong match costs trust, so when a rule is ambiguous, pick the one that
  misses.
- How to find this kind of freeze. For every lock, ask what runs while it is
  held. Any network call, file read or wait under a lock is fine only on a
  blocking thread. Then check which commands reach that lock and whether they
  run on the async runtime.
- How to find this kind of offline gap. Follow each "works offline" comment to
  the read it depends on and check what that read does when the network is
  down and the cache is old.

## Do not repeat: `async` does not mean the blocking pool (2026-11-29)

- A Tauri `async fn` command runs on the async runtime (tokio), not on a
  blocking pool. Blocking work inside it (`std::fs`, `ureq`, a
  `std::sync::Mutex` wait) holds a runtime thread. With more calls than CPU
  cores, every runtime thread is stuck and every other async command hangs.
- Do: wrap blocking work in `off_runtime("what", move || ...)` or
  `tauri::async_runtime::spawn_blocking`, as `download_game`, `play_game`,
  `catalog_cover` and `scan_library` do.
- AGENTS.md, Installing dependencies, says an `async` command runs "on the
  blocking pool". That is wrong: `async` only keeps the work off the main
  thread. Trust this note over that line.


## Do not repeat: a fixed admin bundle under the old URL (2026-11-30)

After v0.1.10 the admin still could not add a seller: the Sellers page had no
Add form. The server and the live `/assets/main.js` were both correct. The
browser was running the 0.1.9 bundle, because the asset names never change
and Cloudflare sends `cache-control: max-age=14400` on them whatever
reka-admin says. The old bundle routed `/sellers` to the seller home.

- `crates/admin/frontend/stamp.mjs` now adds `?v=<sha256 prefix>` to each
  `/assets/` link in `dist/index.html` on a one-shot build. index.html is
  served `no-store`, so the new links always arrive.
- When a user says a deployed UI fix "did nothing", compare what their
  browser runs with what the server serves before reading code. Check the
  asset's `cache-control` through the public hostname, not on rkb.
- The site (`site/`) has the same 4-hour cache and no stamp yet.

## Do not repeat: `git stash` in a shared checkout (2026-11-30)

Another session can be editing this checkout at the same time. A
`git stash` / `git stash pop` to compare against HEAD also took that
session's work, and `pop` without `--index` turned its staged `git mv`
renames into staged adds plus unstaged deletes. To compare against HEAD,
use `git worktree add /tmp/reka-head HEAD` or `git show HEAD:path`, never
stash.
