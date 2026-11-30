---
name: reka-guide
description: Reka Gaming project guide - layout, ports, Rust dependencies, releases and debugging. Read before running, releasing, or diagnosing anything in this repo.
---

# Reka Gaming guide

Verified against the repo on 2026-11-25. Updated 2026-11-29 when the API
server and the catalog file were removed. Every port, version and command below
was read from the manifests or executed. If code changes, re-verify before
trusting this file.

## Layout

Cargo workspace, three crates. Everything runs on the user's machine; there is
no server.

| Crate | Job |
| --- | --- |
| crates/desktop | Tauri 2 shell + Svelte 5 frontend |
| crates/backend | catalog fetch, download, extract, runtimes, install |
| crates/db | account and admin-token types shared by the API and the app, plus the SQL migrations. No driver. |

The game list and every download link come from the public game index at
https://api.ascendara.app/json/v2/games (see .agents/memories/catalog-api.md).

Other paths that matter:

- docs/downloads.md and .agents/skills/reka-downloads/SKILL.md - how a share
  link becomes a download. Read the skill before touching download code.
- .github/workflows/ci.yml - rustfmt, clippy with -D warnings and tests on
  macOS and Windows, plus frontend tests, on every push to main and every PR.
- .github/workflows/release.yml - tag v* builds the desktop installers (macOS
  universal .dmg, Windows -setup.exe and .msi) and attaches them to the release.
- .agents/memories/MEMORY.md - decisions and traps. Read before editing.

## Ports

| Service | Port | Where it is set |
| --- | --- | --- |
| Desktop dev frontend | 50101 | PORT in crates/desktop/frontend/build.mjs, devUrl in tauri.conf.json |

The desktop production build loads frontend/dist from disk; 50101 is dev only.

## Rust dependencies (locked versions)

Workspace (root Cargo.toml): serde 1.0.229, serde_json 1.0, ureq 3.5.2,
zip 9.8.2 (deflate only), url =2.5.9, percent-encoding =2.3.2,
tauri-plugin-dialog 2.8.4.

- reka-desktop: tauri 2.12.7, tauri-build 2.7.6.
- reka-backend: ureq (blocking HTTP, https_only, redirects handled manually),
  zip, unrar 0.5.8 (unrar_sys compiles the UnRAR C++ in build.rs; needs a C++
  toolchain, works on macOS arm64), url, percent-encoding.
- reka-db: serde only.

Frontend (crates/desktop/frontend/package.json): svelte 5.59.1, esbuild 0.28.2,
esbuild-svelte 0.9.5, tailwindcss 4.3.5. No Vite, no TypeScript. build.mjs is
the only Node build script.

Rules when adding deps: pin in [workspace.dependencies] if two crates use it;
HTTP in backend is ureq (blocking, inside spawn_blocking). Do not add an async
runtime to reka-backend.

## Run locally

Desktop app (from crates/desktop, NOT the repo root - see Debugging):

    cd crates/desktop && cargo tauri dev

Frontend only (no Tauri bridge; welcome screen shows no-bridge, that is the
error path working):

    cd crates/desktop/frontend && node build.mjs --watch   # serves :50101

## Releases

Modelled on Hibiscus' release-desktop.yml. To release:

1. Bump "version" in crates/desktop/tauri.conf.json and the workspace version in
   Cargo.toml, then run cargo check so Cargo.lock follows.
2. Commit on main and wait for ci to pass.
3. Tag and push:

       git tag v0.1.1 && git push origin v0.1.1

4. Wait for the run. It publishes the release with the files attached. Do not
   use "Draft a new release" on GitHub: that makes a second, empty release on
   the same tag.

release.yml stops before building when the tag is not vX.Y.Z, when it does not
match both versions, or when the commit is not on main. Each OS builds in its own
job: macos-15 makes the universal .dmg, and windows-latest makes the setup .exe
and the .msi. Each job writes its files under fixed names
(reka-gaming-<target>...) with a SHA-256 receipt. The provenance job checks the
receipts, signs the files with actions/attest, and writes SHA256SUMS. The publish
job publishes the release with a download table, once the image job has pushed
`ghcr.io/rekabytes/reka-api` (X.Y.Z, X.Y, latest). The image job runs after
api-test, which runs the API's Postgres tests against a postgres:17 service.
If a release already exists on
the tag with no files (made by hand), the publish job fills and publishes that
one. It stops
when the tag has two releases, or when the release is published and already has
files.

A manual run builds whatever branch it starts from, keeps the files as run
artifacts for 5 days, and publishes nothing. It uses the built-in GITHUB_TOKEN;
there are no secrets. The installers are not code-signed, and the release notes
explain the Gatekeeper and SmartScreen warnings. Rust (1.99.1) and the Tauri CLI
(2.12.6) are pinned in the workflow's env.

Not ported from Hibiscus: the updater signing and latest.json. Reka has no
updater plugin and no signing key yet.

To build the same bundle locally (macOS): cd crates/desktop && cargo tauri build.
Output: target/release/bundle/macos/Reka Gaming.app and bundle/dmg/*.dmg.

## Tests

    cargo fmt --all --check                    # what CI checks first
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace                     # all Rust
    cargo test -p reka-backend extract         # one module
    cd crates/desktop/frontend && npm test     # node --test tests/*.test.js

node --test tests/ (bare directory) fails on Node 22 with MODULE_NOT_FOUND.
Always use the glob.

## Debugging

Start with the error shape. Every failure in every layer is
{code, message, action, detail}. message is for the user, detail for the log.
Backend codes: invalid-input, io, storage, rate-limited, unsupported-platform,
internal. Frontend adds: no-bridge, command, bad-response, unknown.

Symptom -> cause -> fix:

1. Welcome screen says "Not running inside Tauri" (no-bridge).
   You opened :50101 in a browser. Expected outside the shell. Run
   cargo tauri dev from crates/desktop.

2. cargo tauri dev dies with MODULE_NOT_FOUND on the frontend build.
   beforeDevCommand runs with cwd set to the PARENT of frontendDist, which here
   is crates/desktop/frontend. So the command is `node build.mjs --watch`, not
   `node frontend/build.mjs`. Doubling the path is what fails. (Confirmed in
   tauri-cli-2.12.6/src/dev.rs, recorded in memory.)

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

Logs:

- Desktop: the terminal running cargo tauri dev shows Rust panics and
  eprintln. Frontend errors go through report() in lib/errors.js.
- Progress channel: download_game sends {bytesWritten, totalBytes, stage}
  every 250ms; stage is download or extract. If the UI shows no progress,
  check the transformCallback wiring in jobs.svelte.js first.

## Conventions that break things if ignored

- One error shape everywhere; add a Code variant, never a per-feature error
  type. Frontend Code mirror in lib/errors.js must stay in sync (there is a
  test for it).
- Colors only from app.css tokens. A hardcoded hex in a component is a bug.
- "Phase by phase" means wired-up-and-running + unit test + error handler.
  Verify the running bundle contains the change, not just green tests.
- All project memory goes in .agents/memories/MEMORY.md, nowhere else.
