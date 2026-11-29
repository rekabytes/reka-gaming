---
name: reka-release
description: What "release new tag" means for Reka Gaming - bump, tag, watch the release run, then redeploy the server (reka-api, reka-admin, Postgres) on rkb. Read before tagging a release or touching the production server.
---

# Reka release and redeploy

Written 2026-11-29. When the user says "release new tag" (or "release new
patch"), do every step below, in order, and stop at the first failure. That
one instruction covers the tag, the GitHub release, the images and the server
redeploy. It does not cover anything else, such as turning on activation or
rotating secrets.

Who updates what:

- The desktop app updates itself. Each release publishes `latest.json` and
  signed update files, and installed apps offer "Restart to update". Nothing
  to do by hand.
- The server does not update itself. There is no cron job, watcher or
  auto-upgrade. The redeploy in step 5 is the only way a release reaches
  `rkb`, and it runs only as part of "release new tag".

## 1. Before tagging

- The working tree is clean and `main` is pushed.
- CI on `main` is green for the commit you will tag:
  `gh run list --repo rekabytes/reka-gaming --branch main --limit 3`.
- The version is bumped in two places, to the same `X.Y.Z`: `version` in the
  root `Cargo.toml` (workspace) and `version` in
  `crates/desktop/tauri.conf.json`. Run `cargo check --workspace` so
  `Cargo.lock` follows. Commit as `chore(release): bump version to X.Y.Z`.
  The new version must be higher than the last tag: `git tag --sort=-v:refname | head -1`.
- The updater is set up: `plugins.updater.pubkey` in `tauri.conf.json` is a
  real key, and the repository has the secrets `TAURI_SIGNING_PRIVATE_KEY` and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Without them the `verify` or
  `sign_updates` job fails. Only the user can create the key and the secrets
  (see "Updater key" below). Never handle the private key.

## 2. Tag

```sh
git tag vX.Y.Z <commit> && git push origin vX.Y.Z
```

Never use "Draft a new release" on GitHub; the workflow publishes the release
itself.

## 3. Watch the release run until it is completed

```sh
id=$(gh run list --repo rekabytes/reka-gaming --limit 5 --json databaseId,headBranch \
  -q '[.[] | select(.headBranch=="vX.Y.Z")][0].databaseId')
until [ "$(gh run view $id --repo rekabytes/reka-gaming --json status -q .status)" = completed ]; do sleep 30; done
gh run view $id --repo rekabytes/reka-gaming --json conclusion,jobs -q '.conclusion, (.jobs[] | "\(.name): \(.conclusion)")'
```

`gh run watch` can exit early; wait on `status` instead. It takes about 20
minutes. Every job must be `success`: verify, macos, windows, sign_updates,
api-test, api image, admin image, provenance, publish. If one fails, read
`gh run view --job <id> --log-failed`, report it, and do not redeploy.

## 4. Check what was published

- The release is published (not a draft) with: the `.dmg`, the macOS
  `.app.tar.gz` and its `.sig`, the Windows `-setup.exe` and its `.sig`, the
  `.msi`, `latest.json`, `SHA256SUMS` and `reka-gaming-provenance.sigstore.json`.
  `gh release view vX.Y.Z --repo rekabytes/reka-gaming --json isDraft,assets`.
- `latest.json` names `X.Y.Z`:
  `curl -sL https://github.com/rekabytes/reka-gaming/releases/latest/download/latest.json`.
- The images exist: the image job logs push `ghcr.io/rekabytes/reka-api:X.Y.Z`
  and `ghcr.io/rekabytes/reka-admin:X.Y.Z` (plus `X.Y` and `latest`). The
  packages are public; `rkb` pulls without a login.

## 5. Redeploy the server on rkb

Everything is in `/mnt/storage/reka-gaming/` on `rkb` (`ssh rkb`, user
`rekabytes`, docker group, no sudo). The stack is the compose project
`reka-gaming`: `postgres`, `api` (reka-api on `10.0.0.1:50100`) and `admin`
(reka-admin on `10.0.0.1:50105`). Cloudflare tunnel public hostnames route
`api-rkb.submini.art` and `ad-game.submini.art` to those two ports.

Secrets are in `.env` (`POSTGRES_PASSWORD`), `api.env`, `admin.env` and
`admin-login.txt`, all mode 600. Never print them, never copy them off `rkb`,
and never replace them during a redeploy.

1. Back up the database:

   ```sh
   ssh rkb 'cd /mnt/storage/reka-gaming && mkdir -p backups && \
     docker compose exec -T postgres pg_dump -U reka reka | gzip > backups/reka-before-X.Y.Z.sql.gz && \
     chmod 600 backups/reka-before-X.Y.Z.sql.gz'
   ```

2. Compare `compose.yaml` on `rkb` with `compose.production.yaml` in the
   tagged release. Carry over any change to services, environment, ports or
   health checks, keeping rkb's differences: the project name `reka-gaming`,
   ports on `10.0.0.1`, `env_file: ./api.env` and `./admin.env`. Example: from
   v0.1.5 on, the api needs `ADMIN_BIND_ADDR: 0.0.0.0:50110` (not published)
   and the admin needs `BACKEND_URL: http://api:50110`; production reka-api
   refuses to start without it. Edit the file in place with Python, keep it
   mode 600.
3. Set `REKA_VERSION=X.Y.Z` in `.env` (Python, in place, mode 600).
4. Pull and recreate: `docker compose pull && docker compose up -d`.
   reka-api applies new migrations from `crates/db/migrations` at startup.
5. Wait until `docker compose ps` shows `api`, `admin` and `site` healthy.
6. If `site/` changed since the last release, copy the tagged `site/public/`
   and `site/nginx.conf` to `/mnt/storage/reka-gaming/site/` and run
   `docker compose restart site`. The download links follow the latest
   release by themselves; only page changes need this.

If it does not come up healthy: put the old `REKA_VERSION` and the old
compose lines back, `docker compose up -d`, report the logs
(`docker compose logs --tail 60 api admin`), and stop. If the new version
already ran migrations, the old version may refuse to start; then restore the
backup from step 1 and say so.

## 6. Check the live server

From this machine:

```sh
curl -s https://api-rkb.submini.art/health                                # ok
curl -s https://api-rkb.submini.art/v1/auth                               # enabled, activation_required
curl -s -o /dev/null -w '%{http_code}\n' https://api-rkb.submini.art/admin/v1/session  # 404 from v0.1.5 on
curl -s -o /dev/null -w '%{http_code}\n' https://ad-game.submini.art/login             # 404 without the key
curl -s https://ad-game.submini.art/health                                # ok
curl -s -o /dev/null -w '%{http_code}\n' https://game.submini.art/          # 200
```

Then sign in to the admin from `rkb` itself, reading the key and password from
`api.env` inside a Python script on `rkb`, never printing them: the login page
with the key is 200, `POST /api/admin/v1/session` with
`Origin: https://ad-game.submini.art` is 200, `/api/admin/v1/overview` is 200,
`DELETE /api/admin/v1/session` is 204.

## 7. Report

One short message: the version, each release job's result, the published
files, the images, and the live checks. Say plainly anything not checked, such
as the desktop update path on a real installed app.

## Updater key

Set up once by the user, copied from Hibiscus' `docs/desktop/release.md`:

1. `cd crates/desktop && cargo tauri signer generate -w ~/.tauri/reka-gaming.key`
   and pick a password.
2. Add the repository secrets `TAURI_SIGNING_PRIVATE_KEY` (the contents of
   `~/.tauri/reka-gaming.key`) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
3. Put the contents of `~/.tauri/reka-gaming.key.pub` in
   `plugins.updater.pubkey` in `crates/desktop/tauri.conf.json`. The public key
   is safe to commit.
4. Back up the private key and its password. If they are lost, installed apps
   can never update again and users must reinstall by hand.
