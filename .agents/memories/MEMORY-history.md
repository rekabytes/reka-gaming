# Memory history

Superseded sections moved out of `MEMORY.md` on 2026-12-01 (issue #13). Nothing
here is true of the code today; the file exists so a later session can see why
a decision changed. `MEMORY.md` holds the current facts.

## Downloads (superseded: single-button flow, then index links)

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

