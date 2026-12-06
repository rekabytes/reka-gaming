# Project memory

Scope: this file and this directory only. See `AGENTS.md` for why. Read it before
editing code. Append, don't rewrite, unless an entry turns out wrong.

Last reviewed: 2026-12-01. This file holds the lasting rules: decisions,
failures, open questions and do-not-repeat traps. Two companions:

- `MEMORY-log.md`: dated notes per feature (downloads, accounts, releases,
  production on rkb, refactors). Still true unless a note says otherwise. Read
  the section for the area you are about to change.
- `MEMORY-history.md`: superseded sections, kept so a later session can see
  why a decision changed. Nothing there describes the code today.

Append new lasting rules here and new feature notes to `MEMORY-log.md`.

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


## Do not repeat: `.wcp` is not a container profile (2026-12-06)

The Android plan first assumed Reka could write a `.wcp` file and Winlator
would import it. Wrong, and the source says so: in Ludashi/WinLite `.wcp`
is a Wine/Proton component package and `.icp` is an input-controls profile.
No Winlator-family app imports a container from a file at all — containers
are `files/rootfs/home/user-{id}/.container` JSON in private app storage,
shortcuts are `.lnk` inside the container's Desktop dir. Another app cannot
write either. Any "automatic handoff" plan must go through a fork of the
runtime (official Winlator, LGPL-2.1) reading our `reka.json` sidecar, or
stay manual. Full spike notes: `MEMORY-log.md` "Winlator handoff spike",
`docs/android-plan.md`.

## Decisions

- 2026-12-06. Android gaming is DROPPED, not paused. The plan (repack
  catalog delivered to a phone, played through Winlator-class translation)
  died on a hard ceiling: Wine + Box64 cannot run modern AAA. Even the
  flagship route (DroidDeck ARM64 Proton) stutters or crashes on games
  like Spider-Man 2 / Miles Morales, and the catalog's big titles are
  exactly those. Reka's value is repacks; repacks need a Windows layer;
  the layer is the bottleneck. Research artifacts (QR pairing design,
  mobile page, Winlator container-format spike) were deleted, not
  committed; the spike facts remain in `MEMORY-log.md` under "Winlator
  handoff spike" as history. Do not re-open without a runtime that
  actually plays the catalog.
