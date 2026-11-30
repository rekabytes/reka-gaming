---
name: reka-guide
description: Reka Gaming project guide - layout, ports, Rust dependencies, releases and debugging. Read before running, releasing, or diagnosing anything in this repo.
---

# Reka Gaming guide

Verified against the repo on 2026-12-01. Every port, version and command was
read from the code, a manifest or a workflow. If code changes, re-verify
before trusting this file. Earlier claims that there is "no server" are
superseded: `crates/api`, `crates/admin` and `site/` arrived with the accounts
work (see docs/accounts.md and docs/self-hosting.md).

## Layout

Cargo workspace, five crates. The desktop app runs on the user's machine; the
api, admin console and download page run on the server.

| Path | Job |
| --- | --- |
| crates/desktop | Tauri 2 shell + Svelte 5 frontend (Ascendara-style app) |
| crates/backend | catalog fetch, download, extract, runtimes, install, sign-in client |
| crates/db | account types shared by api and app, `time::now()`, SQL migrations. No driver. |
| crates/api | the server: Reka Bytes sign-in, sessions, activation keys, sellers, admin API. Axum + sqlx + Postgres. |
| crates/admin | admin console: Svelte pages + a server forwarding `/api/admin/v1` to reka-api:50110 |
| site/ | the public download page, static files served by nginx, no build step |

Dependency direction: desktop -> backend -> db; api -> db; admin -> db, and
admin reaches api over HTTP only. The desktop never links the api crate.

The game list and download links come from the public game index at
https://api.ascendara.app/json/v2/games (see .agents/memories/catalog-api.md).

Other paths that matter:

- docs/accounts.md - sign-in flow, key activation, local dev server commands.
- docs/self-hosting.md - the three containers, secrets, nginx, updates.
- docs/downloads.md + .agents/skills/reka-downloads/SKILL.md - how a share
  link becomes a download. Read the skill before touching download code.
- .agents/skills/reka-release/SKILL.md - what "release new tag" means,
  including the rkb redeploy. Read it before tagging.
- .github/workflows/ci.yml - rustfmt; clippy -D warnings and cargo test on
  macOS and Windows; frontend tests and builds on Ubuntu.
- .github/workflows/release.yml - tag v* builds the desktop installers, the
  two Docker images and the signed updater files. See Releases.
- .agents/memories/MEMORY.md - decisions and traps. Read before editing.
- .agents/memories/MEMORY-log.md - dated notes per feature. Read the section
  for the area you change.

## Ports

| Service | Port | Where it is set |
| --- | --- | --- |
| reka-api public | 50100 | BIND_ADDR default in crates/api/src/config.rs, EXPOSE in crates/api/Dockerfile |
| reka-api admin (internal, never published) | 50110 | ADMIN_BIND_ADDR in crates/api/src/config.rs |
| reka-admin console | 50105 | BIND_ADDR default in crates/admin/src/main.rs, Dockerfile |
| site (nginx) | 50106 | docs/self-hosting.md; nginx maps it to the public domain |
| Desktop dev frontend | 50101 | PORT in crates/desktop/frontend/build.mjs, devUrl in tauri.conf.json |
| App sign-in loopback callback | 50102-50104 | `PORTS` in crates/backend/src/account/mod.rs |

The desktop production build loads frontend/dist from disk; 50101 is dev only.
The callback ports are where the app's browser sign-in lands on the user's own
machine. The api refuses any callback that is not http loopback on
/oauth/callback.

## Rust dependencies (locked versions)

Workspace (root Cargo.toml, version 0.1.12): serde 1.0.229, serde_json 1.0,
ureq 3.5.2, zip 9.8.2 (deflate only), url 2.5.9, percent-encoding 2.3.2,
tauri-plugin-dialog 2.8.4, tauri-plugin-updater 2.14.1.

- reka-desktop: tauri 2.12.7, tauri-build 2.7.6, tauri-plugin-updater.
- reka-backend: ureq (blocking HTTP, https_only, redirects handled manually),
  zip, unrar 0.5.8 (unrar_sys compiles the UnRAR C++ in build.rs; needs a C++
  toolchain, works on macOS arm64), url, percent-encoding, libc (cfg(unix)).
- reka-db: serde only.
- reka-api: axum 0.8.9, tokio 1.52, sqlx 0.8 (postgres, rustls),
  openidconnect 4.0.1, reqwest 0.12.28.
- reka-admin: axum 0.8.9, tokio 1.52, reqwest 0.12.28. No database driver;
  it forwards to reka-api.

Frontend (both frontends' package.json): svelte 5.59.1, esbuild 0.28.2,
esbuild-svelte 0.9.5, tailwindcss and @tailwindcss/cli 4.3.5. No Vite, no
TypeScript. Each frontend's build.mjs is the only Node build script.

Rules when adding deps: pin in [workspace.dependencies] if two crates use it;
blocking HTTP in backend is ureq, inside spawn_blocking. Do not add an async
runtime to reka-backend; tokio belongs to api and admin only.

## Run locally

Desktop app (from crates/desktop, NOT the repo root - see Debugging):

    cd crates/desktop && cargo tauri dev

Frontend only (no Tauri bridge; welcome screen shows no-bridge, that is the
error path working):

    cd crates/desktop/frontend && node build.mjs --watch   # serves :50101

API server, against the local Homebrew Postgres (database `reka`, plus the
issuer settings; full list in docs/accounts.md):

    DATABASE_URL=postgres://localhost/reka \
    REKA_AUTH_ISSUER=https://auth.reka-bytes.my/api/auth \
    REKA_AUTH_CLIENT_ID=<client id> cargo run -p reka-api

Admin console forwards to it: `BACKEND_URL=http://localhost:50100 cargo run -p
reka-admin`. Production shape is the three containers in
compose.production.yaml; see docs/self-hosting.md.

## Releases

Full procedure with the rkb deploy steps: .agents/skills/reka-release/SKILL.md.
Summary:

1. Bump "version" in crates/desktop/tauri.conf.json and the workspace version
   in Cargo.toml, then cargo check so Cargo.lock follows.
2. Commit on main and wait for CI to pass.
3. `git tag vX.Y.Z && git push origin vX.Y.Z`. Do not create the release on the
   Releases page by hand.

Jobs: verify (tag matches both versions and is on main), macos (universal
.dmg) and windows (-setup.exe, .msi) build the installers; api-test runs the
API's Postgres tests on a postgres:17 service; image pushes
`ghcr.io/rekabytes/reka-api` and `ghcr.io/rekabytes/reka-admin` as X.Y.Z,
X.Y and latest; provenance attests the files; sign_updates signs with the
Tauri updater key and writes latest.json, which installed apps read to update
themselves; publish attaches everything to the release once both images are
pushed. Builds are not code-signed, so Gatekeeper and SmartScreen warn on first
launch. A manual run builds the branch it starts from, keeps artifacts for
5 days, builds the image without pushing, and publishes nothing.

To build the same bundle locally (macOS): cd crates/desktop && cargo tauri
build. Output: target/release/bundle/macos/Reka Gaming.app and bundle/dmg/*.dmg.

## Tests

    cargo fmt --all --check                    # what CI checks first
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace                     # all Rust
    cargo test -p reka-backend extract         # one module
    REKA_TEST_DATABASE_URL=postgres://localhost/postgres cargo test -p reka-api
    cd crates/desktop/frontend && npm test     # node --test tests/*.test.js
    cd crates/admin/frontend && npm test
    cd site && node --test tests/*.test.js     # palette and generated-copy guards
    node scripts/site-tokens.mjs --check       # site/public/tokens.css is current

CI does not run the API's Postgres integration tests; CI green says they
compile, the local run with REKA_TEST_DATABASE_URL says they pass. Without the
env var each integration test returns early. Each one creates its own
`reka_test_*` database and drops it with FORCE.

node --test tests/ (bare directory) fails on Node 22 with MODULE_NOT_FOUND.
Always use the glob.

## Debugging

Start with the error shape. Every failure in every layer is
{code, message, action, detail}. message is for the user, detail for the log.
Backend codes: invalid-input, io, storage, rate-limited, unsupported-platform,
internal. Frontend adds: no-bridge, command, bad-response, unknown. The API's
own failures are ApiError with wire codes like sign_in_required,
session_expired, key_not_found, too_many_attempts, account_banned;
reka_db::account defines the shared shapes.

Symptom -> cause -> fix:

1. Welcome screen says "Not running inside Tauri" (no-bridge).
   You opened :50101 in a browser. Expected outside the shell. Run
   cargo tauri dev from crates/desktop.

2. cargo tauri dev dies with MODULE_NOT_FOUND on the frontend build.
   beforeDevCommand runs with cwd set to the PARENT of frontendDist, which here
   is crates/desktop/frontend. So the command is `node build.mjs`, not
   `node frontend/build.mjs`. Doubling the path is what fails.

3. Frontend changes do not appear.
   The watcher serves dist/. Check node build.mjs --watch is running (tauri
   dev starts it via beforeDevCommand). Verify what is actually served:
   curl -s http://localhost:50101/main.js | grep SOME_NEW_STRING
   A green test suite does not prove the bundle contains the change.

4. Game page says "Reka cannot download this game yet".
   downloadReady is false: the index lists no BuzzHeavier or Pixeldrain link
   for the game. Games with only GoFile or MegaDB links stay disabled until
   Reka has a resolver for those hosts. See download::ready.

5. Download fails while getting the file URL.
   Read .agents/skills/reka-downloads/SKILL.md. BuzzHeavier share links are
   resolved fresh on every attempt, through a hidden webview when Cloudflare
   blocks plain HTTP.

6. Extraction fails but the archive is still on disk.
   Intended: archives are deleted only after every entry extracts. Read the
   error detail. Unsafe paths (../, absolute, backslash, drive letters) are
   refused. zip, rar and split rar (game.part1.rar + part2...) work; 7z does
   not. sniff() uses magic bytes, not the extension.

7. cargo tauri build says "Unable to find your web assets".
   frontendDist in tauri.conf.json must be frontend/dist, where build.mjs
   writes. Dev mode uses devUrl and never shows this.

8. Sign-in in the app fails before the browser opens, or the callback page
   errors.
   The app needs a free port among 50102-50104 and the issuer must list all
   three callback URLs. A stale session file on another PC ends the session
   with copied_session and the admin sees the alert; that is the device lock.

9. The admin console loads but every call is 502.
   reka-admin forwards to reka-api's ADMIN_BIND_ADDR (50110). On the server
   that port is Docker-internal on purpose; check BACKEND_URL and that both
   containers are on the same network.

10. docker build of the admin image fails resolving ../../../../design/tokens.css.
    The pages stage must COPY design/ as well as the crate; a frontend change
    that reads files outside its crate must be added to the Dockerfile too.
    site/tests/tokens.test.js guards this, CI's frontend job does not build
    images.

Logs:

- Desktop: the terminal running cargo tauri dev shows Rust panics and
  eprintln. Frontend errors go through report() in lib/errors.js.
- Progress channel: download_game sends {bytesWritten, totalBytes, stage}
  every 250ms; stage is download or extract. If the UI shows no progress,
  check the transformCallback wiring in jobs.svelte.js first.
- Server: docker compose -f compose.production.yaml logs -f api admin.

## Conventions that break things if ignored

- One error shape everywhere; add a Code variant, never a per-feature error
  type. Frontend Code mirror in lib/errors.js must stay in sync (there is a
  test for it).
- Colours only from design/tokens.css, which both frontends @import and
  scripts/site-tokens.mjs renders for the site. A hardcoded hex in a
  component is a bug; site/tests/tokens.test.js fails the build on it.
- Features own their files; lib/ never imports from features/. See AGENTS.md.
- "Phase by phase" means wired-up-and-running + unit test + error handler.
  Verify the running bundle contains the change, not just green tests.
- All project memory goes in .agents/memories/, nowhere else.
