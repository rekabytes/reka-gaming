# Reka Gaming

Greenfield project. Nothing here predates 2026-11-25. Do not import assumptions,
file names, or findings from any other repo or earlier session.

## Memory

All project memory lives inside this directory.

- Read `.agents/memories/MEMORY.md` before you change code.
- Append lessons, failures, and decisions to that file when you learn something
  a later session would otherwise get wrong.
- Do not write project notes outside this directory. Do not rely on global or
  external memory for facts about this project. If a note here conflicts with a
  note elsewhere, this directory wins.

## Skills

`.agents/skills/unslop/SKILL.md` is installed verbatim from
https://github.com/cursor/plugins/blob/main/pstack/skills/unslop/SKILL.md.
Do not edit it.

Use unslop on everything this project produces that a human reads: prose, UI
copy, commit messages, docs, comments, and the text in error messages. Its front
matter sets `disable-model-invocation: true`, so the runtime will not load it on
its own. Read it yourself before writing user-facing text. When unslop and
another house style disagree, unslop wins.

`.agents/skills/reka-release/SKILL.md` is what "release new tag" means: bump,
tag, watch the release, then redeploy reka-api and reka-admin on `rkb`. Read it
before tagging or touching the production server. Only the desktop app updates
itself; the server is redeployed as part of each release.

`.agents/skills/reka-downloads/SKILL.md` covers how a share link becomes a
download: the BuzzHeavier resolver, the hidden webview, split releases and
extraction. Read it before changing download code. `docs/downloads.md` has the
same flow written for people.

The one exception: never apply unslop to code identifiers, API field names, shell
commands, or config keys. Those must stay accurate, not pleasant.

## Layout

One Cargo workspace. Five crates under `crates/`. No pnpm, no JS workspace.

| Path | Crate | Purpose |
| --- | --- | --- |
| `crates/desktop` | `reka-desktop` | Tauri 2 shell. Rust in `src/`, Svelte frontend in `frontend/`. |
| `crates/backend` | `reka-backend` | Rust backend logic, called in-process by the desktop app. |
| `crates/db` | `reka-db` | Account types shared by the API and the app, and the SQL migrations. No driver. |
| `crates/api` | `reka-api` | The API server: Reka Bytes sign-in, accounts, activation keys and the admin API, in Postgres. See `docs/accounts.md`. |
| `crates/admin` | `reka-admin` | The admin console: Svelte pages in `frontend/` and a server that forwards `/api/admin/v1` to reka-api. Follows Rooxcode's operator console. See `docs/self-hosting.md`. |

Dependencies flow one way: `desktop` depends on `backend`, `backend` depends on
`db`, and `api` and `admin` depend on `db`. Nothing depends on `desktop`, `api`
or `admin`; `admin` reaches `api` over HTTP. The
desktop app reaches the API over HTTP, never as a crate, and `db` stays free of
sqlx so the app does not ship a database driver. Do not add a cycle to save a line.

`site/` is the public download page (`game.submini.art`): static HTML, CSS and
JS, no build step, served by nginx. See `docs/self-hosting.md`, Download page.

The frontend is Svelte 5 in plain `.js`, not TypeScript. It talks to Rust through
`frontend/src/ipc.js`, which calls the shell's injected `window.__TAURI_INTERNALS__`
bridge. There is no `@tauri-apps/api` dependency.

Node is still required for one reason: Svelte's compiler is a Node program. So
`crates/desktop/frontend/` and `crates/admin/frontend/` each hold their own
small `package.json` with the same five pinned packages, and nothing else. No
Vite, no TypeScript, no svelte-check, no root JS package. The admin imports the
desktop's tokens from `design/tokens.css` rather than keeping a copy, so a colour
is one edit for both. What is still copied is the admin's `Button.svelte`,
`Card.svelte` and `ErrorNote.svelte`: sharing Svelte components would need a JS
workspace, which this section rules out. Leave them copied and edit both.

## Project structure

Organise by feature, not by file type. A feature owns its markup, its styles and its
logic in one folder. Do not create catch-all `components/`, `styles/`, `utils/` or
`hooks/` dumping grounds.

```
crates/desktop/frontend/
  build.mjs                # esbuild (Svelte) + Tailwind CLI, one entry point
  index.html               # links app.css then main.css, in that order
  src/
    app.css                # Tailwind entry: @theme tokens, resets, h1/lede base
    main.js                # mount point only
    App.svelte             # screen switcher + data load. No feature markup.
    lib/
      ipc.js               # shared: the Tauri bridge, normalises every failure
      folderPicker.js      # shared: native folder dialog via the dialog plugin
      errors.js            # shared: AppError, Code, toAppError, report
      theme.svelte.js      # shared: the theme hook
      ui/                  # shared primitives reused by 2+ features
        Screen.svelte      # glow + scroll area + centring
        Button.svelte
        Card.svelte
        Badge.svelte
        NumBadge.svelte
        StatusLine.svelte
        ErrorNote.svelte   # the one way to render a failure
        Field.svelte
        Select.svelte      # dropdown for a fixed list of choices
        Skeleton.svelte    # grey placeholder in the shape of what is loading
        Delayed.svelte     # shows a loader only after 300 ms (lib/delay.js)
    features/
      welcome/
        Welcome.svelte
        steps.js           # feature-local copy
      onboarding/
        Onboarding.svelte
        steps.js
      library/             # future feature, same shape
  tests/
    errors.test.js         # normalisation + validation failure paths
```

Two CSS outputs, both linked from `index.html`:

- `app.css` from the Tailwind CLI. Tokens, resets, utilities.
- `main.css` from esbuild. Svelte's scoped component styles.

Tailwind loads first so a component rule can override a utility. Component styles
stay in the `.svelte` file; do not move them into `app.css`.

Rules:

- One folder per feature under `features/`. New screen means new folder, not a new
  file in a shared pile.
- A file used by exactly one feature stays inside that feature's folder. Move it to
  `lib/` only when a second feature needs it. Do not pre-extract "just in case".
- `lib/ui/` holds primitives with no feature knowledge. A primitive takes props and
  renders. It never imports from `features/` and never calls `invoke`.
- Feature code may import from `lib/`. `lib/` may not import from `features/`. That
  direction is the whole point.
- Keep a feature's own styles in its `.svelte` `<style>` block. Global tokens belong
  in `app.css`; anything else in a global sheet is a leak.
- Reach for a Tailwind utility for spacing, layout and colour. Write a scoped rule
  only for what utilities cannot express, such as a gradient or a keyframe.
- A primitive that needs a variant takes a prop. Do not style a primitive from a
  feature with `:global()`; that defeats the scoping.
- Rust follows the same idea: one module per feature inside a crate, with `mod.rs`
  wiring them. Do not grow a single `lib.rs` past the command surface.
- `crates/backend/src/setup.rs` owns onboarding facts: real install locations per
  OS and the runtime dependency probe. The frontend never guesses a drive letter
  or a home path.

### Native dialogs

`tauri-plugin-dialog` 2.8.4 provides the folder picker. Registered in
`crates/desktop/src/lib.rs`, allowed by `dialog:allow-open` in
`capabilities/default.json`. `lib/folderPicker.js` calls `plugin:dialog|open`
through the same bridge as every other command, so no `@tauri-apps` JS package is
needed.

- The plugin resolves with a path, or `null` when the user cancels. A cancel is a
  normal outcome, never an error.
- Adding a plugin means three edits: the workspace dependency, the `.plugin()`
  call, and the capability permission. Miss the third and the call fails at
  runtime, not at build time.

## Error handling

One error shape end to end. A failure is classified where it happens, normalised at
the boundary, and rendered by one shared component. Features do not invent their own
error format and they never swallow a failure.

```
crates/backend/src/error.rs        # Rust: Code, Error, Result. The single type.
crates/desktop/src/lib.rs          # commands return Result<T, Error>
src/lib/errors.js                  # JS: Code, appError, toAppError, report
src/lib/ipc.js                     # the boundary. Normalises every rejection.
src/lib/ui/ErrorNote.svelte        # the one way to show a failure
src/features/<name>/               # feature-local validation, returns an AppError
```

### Rules for every new feature

- Every feature handles its own failures. A new screen with an async call or user
  input ships with a failure path, not just a happy path.
- Classify at the source. Return `Err(Error::new(Code::…, "…"))` in Rust, or
  `appError(Code.…, …)` in JS. Do not throw a bare string across a layer.
- Normalise at the boundary. `invoke()` in `lib/ipc.js` converts any rejection into
  an AppError and logs it once. Features receive a shaped error, never a raw one.
- Render with `ErrorNote`. Pass the AppError and, when retrying is safe, an
  `onRetry`. Do not hand-roll a red paragraph in a feature.
- Every error carries `message` (what failed) and `action` (what to do next). An
  error with no next step is a bug. Both `Code::action()` and `DEFAULT_ACTION`
  supply a default so this cannot be forgotten.
- Keep `detail` for the log. Never show a raw OS or stack string as the only
  explanation the user gets.
- Validate feature input in the feature, in its own module, returning an AppError.
  `features/onboarding/steps.js` is the pattern. Shared code does not know what a
  given screen considers valid.
- Clear a shown error when the user edits the field it complained about.

### Rust

- Commands return `Result<T, reka_backend::Error>`. Tauri serialises the error, so
  the frontend gets `{code, message, action, detail}`.
- Never `unwrap()` or `expect()` inside a command. A panic kills the call with no
  usable message. `expect` is acceptable only in `run()` at startup and in tests.
- Add a variant to `Code` in `error.rs` rather than a per-feature error type. Use
  `From` impls for foreign errors, as `std::io::Error` already does.
- Use `.with_detail()` to keep the log specific while the message stays plain.

### JavaScript

- `Code` values are stable ids the UI branches on. Add one only when a screen needs
  to react differently, not for every possible message.
- `report(error, where)` logs once and returns the normalised error. Call it at the
  point of capture, then store the result in state.
- The log is bounded to 50 entries, so a repeating failure cannot grow forever.
- Retries must be safe to repeat. Retry a read; never blind-retry a write.

### Installing dependencies

Agreeing on the onboarding dependencies step really installs. The catalogue and the
install mechanism live in `crates/backend/src/runtimes.rs` and `install.rs`; see
`.agents/memories/dependency-map.md` for the research and the verified vendor URLs.

- Download from the vendor, never a third-party CDN. Read the URL off the vendor
  page; a guessed `download.microsoft.com` GUID returns 404.
- Windows exit codes are `u32`, not `i32`. `0`, `1638`, `1641`, `3010` and
  `0x80070666` all mean the runtime is present. Treating "already installed" as a
  failure makes a healthy PC look broken.
- Runtimes register in the registry; they are not on PATH. Detect them with a
  registry query, never `which`.
- Installs need elevation: UAC on Windows, the native admin dialog on macOS. That
  prompt cannot be suppressed, only triggered once.
- Any command that downloads or waits on an installer must be `async`, so Tauri
  runs it on the blocking pool instead of freezing the window.
- Report one outcome per item and keep going after a failure. Offer a retry for the
  item that failed, not for the whole batch.

## Commands

```sh
cargo install tauri-cli --version '^2' --locked   # once
cd crates/desktop/frontend && npm install        # once
cargo tauri dev           # full app; runs the frontend watcher itself
cargo test --workspace    # Rust unit tests
cargo check --workspace
cargo tauri build         # release bundle
cd crates/desktop/frontend && npm test   # frontend unit tests
```

To work on the frontend alone: `cd crates/desktop/frontend && node build.mjs --watch`
serves it on http://localhost:50101. Outside Tauri the IPC bridge is absent, so the
welcome screen shows the `no-bridge` failure with the `cargo tauri dev` hint. That is
the error path working, not a bug.

`node --test tests/` fails on Node 22 with MODULE_NOT_FOUND; it treats a bare
directory as a module. Use the glob: `node --test tests/*.test.js`, which is what
`npm test` runs.

## Conventions

- Svelte 5 runes (`$state`, `$derived`, `$effect`). No `stores` for local state.
- Frontend is `.js` and `.svelte`, ESM. No TypeScript anywhere.
- All logic lives in Rust under `crates/`. The frontend renders and calls commands.
- Every Rust crate ships its own unit tests in `#[cfg(test)]` in the same file.
- One workspace: root `Cargo.toml` `[workspace]` lists every crate in `members`.
  A new crate must be added there or cargo errors out.
- Rust versions come from `[workspace.dependencies]`, inherited with
  `{ workspace = true }`. Do not pin a version inside a member.
- `crates/desktop/src/lib.rs` is only the command surface. `main.rs` stays a
  three-line shim.
- Pin frontend dependency versions exactly. No `^` or `~` ranges. There are five:
  `svelte`, `esbuild`, `esbuild-svelte`, `tailwindcss`, `@tailwindcss/cli`.
- Do not reintroduce Vite, TypeScript, pnpm, or `@tauri-apps/api` without asking.
  The user asked for Rust-only plus Svelte.

## Platforms

Windows and macOS only. No Linux, no mobile, no web build.

- `bundle.targets` is `["app", "dmg", "nsis", "msi"]`. Do not set it back to `"all"`;
  that pulls in deb, rpm and AppImage.
- `reka_backend::platform()` reads `std::env::consts` and reports `supported: false`
  anywhere else. The welcome page shows a notice in that case rather than failing.
- Keep the `#[cfg_attr(mobile, ...)]` attribute off `run()`. There is no mobile target.
- Test on macOS locally. Windows paths and installers cannot be verified here, so say
  so instead of claiming they work.

## Design

Dark theme only. Tokens live in `design/tokens.css`, which both frontends
`@import` into their `app.css`; use the variables, never a raw hex value in a
component. `site/tests/tokens.test.js` fails if a frontend declares a colour
again, or if the download page's generated copy goes stale.

- Background `#0b0d12`, raised surfaces `#12151d`, accent `#5b8cff`.
- The window itself sets `theme: "Dark"` and a matching `backgroundColor`, so the
  first paint is dark before the CSS loads. No white flash.
- System font stack, no webfont download. The app must work offline.
- Keep motion subtle and honour `prefers-reduced-motion`. Reduce motion sets
  `animation: none`; never shorten infinite animations instead, which makes
  them flicker.
- Every looping animation reads a `--motion-*` duration from `app.css`
  (spin 1.2 s, sweep 2 s, pulse and shimmer 2.4 s). No raw durations.
- Wrap loading indicators in `Delayed` so loads under 300 ms show nothing.
  Prefer a `Skeleton` in the shape of the content over a spinner.
- Tab screens are rebuilt on every switch. Cache what a tab loaded in a
  `<script module>` variable (Home's catalog, Library's last scan, Account's
  Wine check) instead of loading it again on each visit.
- Every async surface needs a loading, success and failure state. The failure state
  names the next move.

### Styling: Tailwind v4

`tailwindcss` and `@tailwindcss/cli` 4.3.5, pinned. The CLI runs from `build.mjs`;
there is no PostCSS config and no `tailwind.config.js`. v4 reads `@theme` in
`app.css` instead.

- Tokens are declared once as `--color-*` / `--font-*` inside `@theme`. Tailwind
  turns each into utilities, so `text-dim`, `bg-surface`, `border-line` work with no
  config file.
- The same variables are available to plain CSS, so a scoped rule and a utility
  never disagree about a colour.
- `@tailwindcss/oxide` ships a native binary per platform. Windows and macOS are
  both covered. `npm install` in `frontend/` is required before the first build.

### Theme hook

`lib/theme.svelte.js` is the single owner of theme state. Components read it, they do
not invent their own colours.

- Exports `useTheme()`, a rune-based hook. `App.svelte` calls it and sets
  `data-theme` plus `color-scheme` on the document.
- `theme.ref("ok")` returns `var(--ok)` for a style attribute; `theme.value("ok")`
  resolves the actual colour when a real value is needed.
- `StatusLine.svelte` uses it for the dot colour. Copy that pattern rather than
  hardcoding a hex value or redefining a token in a component.
- Only one theme ships today, so the hook is the seam for a future one, not a
  promise of a light mode. Do not add a theme switcher unasked.
- A component needing a one-off value adds a named token to `app.css` first, then
  references it. That keeps every colour auditable in one file.

## Boundaries

The user runs and tests the app. Do not launch it, screenshot it, or drive a browser
to check the UI unless asked. Design requests mean: write the code, then hand it over.

Ask before: deleting files, adding a git remote, publishing a package, or adding
a runtime dependency that needs a native toolchain.
