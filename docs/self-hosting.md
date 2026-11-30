# Self-hosting the server

Reka's server is three containers: Postgres, `reka-api` and `reka-admin`.
Each release tag pushes the two Reka images to GHCR for linux/amd64:

- `ghcr.io/rekabytes/reka-api:X.Y.Z`: sign-in, accounts and activation keys
  on 50100, the public port. The admin API listens on a second port, 50110,
  set by `ADMIN_BIND_ADDR`. Do not publish 50110: only reka-admin talks to it,
  over the Docker network.
- `ghcr.io/rekabytes/reka-admin:X.Y.Z`: the admin console pages. It forwards
  `/api/admin/v1/*` to reka-api's admin port and listens on 50105.

`compose.production.yaml` runs all three. The admin follows Rooxcode's operator
console: a keyed login URL, a username and password that only reka-api knows,
and an eight-hour session in an HttpOnly cookie.

## 1. Get the images

If the GHCR packages are private, log in once with a GitHub token that has
`read:packages`:

```sh
docker login ghcr.io
docker pull ghcr.io/rekabytes/reka-api:0.1.3
docker pull ghcr.io/rekabytes/reka-admin:0.1.3
```

To import the images on a machine without registry access, save them on
another machine and load them on the server:

```sh
docker save ghcr.io/rekabytes/reka-api:0.1.3 ghcr.io/rekabytes/reka-admin:0.1.3 -o reka-0.1.3.tar
docker load -i reka-0.1.3.tar
```

## 2. Make the secrets

```sh
openssl rand -hex 24      # Postgres password
openssl rand -base64 48   # ADMIN_TOKEN_SECRET
openssl rand -hex 16      # ADMIN_URL_KEY
openssl rand -hex 16      # SELLER_URL_KEY, for the seller link
```

Choose the admin username and password yourself. The password needs 8 or more
characters.

## 3. Write the settings

Lay the files out like this on the server:

```
reka/
  compose.production.yaml
  .env                    POSTGRES_PASSWORD only
  crates/api/.env         reka-api settings
  crates/admin/.env       reka-admin settings
```

`.env`:

```sh
POSTGRES_PASSWORD=<postgres password>
```

`crates/api/.env`, from `crates/api/.env.example`:

```sh
DATABASE_URL=postgres://reka:<postgres password>@postgres:5432/reka
REKA_AUTH_ISSUER=<your issuer, ending in /api/auth>
REKA_AUTH_CLIENT_ID=<the client ID you registered>
REKA_ACTIVATION_REQUIRED=false
ENV=production
ADMIN_USERNAME=<your username>
ADMIN_PASSWORD=<your password>
ADMIN_TOKEN_SECRET=<token secret>
ADMIN_URL_KEY=<URL key>
```

`crates/admin/.env`, from `crates/admin/.env.example`. The two values must
match `crates/api/.env` exactly. The username and password do not go here:

```sh
ADMIN_TOKEN_SECRET=<token secret>
ADMIN_URL_KEY=<URL key>
ENV=production
```

Quote a value that contains `$` with single quotes. If any of the four admin
values is missing or too short, the admin answers 404 everywhere and reka-api
logs why.

## 4. Start it

```sh
REKA_VERSION=0.1.3 docker compose -f compose.production.yaml up -d
docker compose -f compose.production.yaml ps
```

reka-api applies its migrations at startup. Both Reka containers have a Docker
health check.

## 5. Put HTTPS in front

The compose file publishes both services on 127.0.0.1 only. Route two
hostnames through your reverse proxy or tunnel (Caddy, nginx, Cloudflare
Tunnel):

| Hostname | Goes to |
| --- | --- |
| Your API domain | `127.0.0.1:50100` |
| Your admin domain | `127.0.0.1:50105` |

The admin needs HTTPS in production: its cookie is `Secure`, and writes are
refused unless the page came from the same HTTPS origin. Keep the proxy's Host
header as the browser sent it.

## Download page

`site/` is the public download page, served at `game.submini.art` on `rkb`.
It is plain HTML, CSS and JavaScript with no build step:

- `site/public/detect.js` reads the browser's platform and shows one
  installer: the Windows setup `.exe` or the macOS `.dmg` (Apple Silicon and
  Intel). Phones, tablets and Linux get a note instead. Tests are in
  `site/tests/`.
- The buttons link to `https://github.com/rekabytes/reka-gaming/releases/latest/download/<file>`,
  so a new release needs no change here. The version and size come from
  GitHub's latest-release API when the page loads.
- `site/nginx.conf` serves it with a strict Content Security Policy.

Compose runs it as the `site` service on port 50106. On `rkb` the files live
in `/mnt/storage/reka-gaming/site/`, and the Cloudflare tunnel routes
`game.submini.art` to `http://10.0.0.1:50106`.

## 6. Open the admin

```
https://<admin domain>/login?key=<ADMIN_URL_KEY>
```

Without the right key the page is 404. Sign in with the username and password
from `crates/api/.env`. The console has these pages:

- Keys: counts by status, banned accounts and this week's sharing alerts, a
  form that creates keys and shows them once, and every key with the account
  that used it. New keys allow 1 PC unless you set more. Search by status,
  label or email.
- A page per key: the account, the PCs the key is bound to, Reset PCs (for a
  user who changed computers) and Revoke.
- Users: every account that has signed in, with its activation, ban status
  and alert count. Ban an account with a reason the user sees, or unban it.
- Alerts: possible key sharing, a key used on a second PC or a sign-in copied
  to another PC, with a Ban button on each. `docs/accounts.md` explains the
  rules.
- Sellers: resellers and the free seller. Add one with a username, a
  password, a price per key and an optional monthly cap; record each payment
  as a top-up; change the price, cap or password; turn a seller off.
  `docs/accounts.md`, Sellers, has the rules.
- Audit: the last 100 admin and seller sign-ins, key creations, revocations,
  PC resets, bans, unbans and seller changes.

The URL key can end up in browser history and proxy logs. Do not share it.
`reka-api keys list` and the other `keys` commands still work inside the api
container.

### The seller link

Set `SELLER_URL_KEY` in `crates/admin/.env` and recreate the admin container.
Sellers sign in at

```
https://<admin domain>/seller/login?key=<SELLER_URL_KEY>
```

with the username and password you gave them on the Sellers page. Give
sellers only this link, never the admin one. Without `SELLER_URL_KEY` the
seller page is 404.

`SELLER_URL_KEY` needs 16 or more characters in production and must differ
from `ADMIN_URL_KEY`. reka-admin refuses to start otherwise. On rkb it lives
in `/mnt/storage/reka-gaming/admin.env` (mode 600); add it there and run
`docker compose up -d admin`.

### Becoming a seller

There is no sign-up form. Anyone who could open a sign-up page could make
keys, so each seller is added by the admin:

1. The seller asks on Discord or Telegram, and you agree a price: RM 20 a
   key for a reseller, or RM 0 for the free seller with a monthly cap.
2. On the admin's Sellers page, fill in "Add a seller": username, name,
   a password of 10+ characters, the price per key, and the keys per month
   (empty means no cap).
3. Send the seller their username, the password and the seller link above,
   in a private message. Never post the link in a channel. The password works
   once: at first sign-in the seller must choose their own before they can
   make keys. Their row says "waiting for first sign-in" until they do.
4. A paid seller pays you on Discord or Telegram. Record it with Top up on
   their row; the keys they paid for are added to their balance.
5. The seller signs in on the link and makes keys for their buyers, 1 to 10
   at a time, up to their balance or monthly cap.

Only the admin can revoke a key or reset a key's PC. To stop a seller, use
Turn off on their row; that also signs them out. If a seller forgets their
password, set a new one with Edit on their row and send it to them; they
choose their own again when they sign in.

### When the Sellers page shows 404 errors

If the Sellers page is blank and the browser console shows
`GET /api/seller/v1/me 404`, the admin page is being routed to the seller
side, and the seller side is off. Both are covered in issue #17: the
frontend needs the exact `/seller` path check, and `SELLER_URL_KEY` must be
set. Setting the key alone is not enough.

## 7. Turn on activation

Once the app can sign in against your issuer, set
`REKA_ACTIVATION_REQUIRED=true` in `crates/api/.env` and run the `up -d`
command again. The app then locks until each user redeems a key.

The app reaches the API at the address built into it with `REKA_API_URL`.
`release.yml` sets it at the top of the file. Change it there when the API
domain changes, then make a new release.

## Upgrades and backups

Change `REKA_VERSION` and run `up -d` again. Postgres data is in the
`postgres-data` volume. Back it up with:

```sh
docker compose -f compose.production.yaml exec postgres pg_dump -U reka reka > reka-backup.sql
```
