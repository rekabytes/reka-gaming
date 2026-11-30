# Accounts and the API server

Reka Gaming signs users in with their Reka Bytes account (Google or GitHub
through `auth.reka-bytes.my`). The API server in `crates/api` saves each user
in Postgres and serves them at `GET /v1/me`.

Written 2026-11-29. The flow is the one Rooxcode uses for the Hibiscus desktop
app: `packages/backend/src/api/accounts/hibiscus.rs` in Rooxcode and
`src/engine/reka.rs` in Hibiscus.

## How sign-in works

1. The user presses Sign in in Account. The app asks `GET /v1/auth` for the
   issuer and client ID, then reads the issuer's discovery document.
2. The app listens on `http://127.0.0.1:{port}/oauth/callback`, on the first
   free port of 50102, 50103 and 50104. It opens the system browser at the
   issuer's authorization endpoint with PKCE (S256), `state` and `nonce`.
3. The user signs in. The browser comes back to the loopback port with a
   code. The app checks `state` and ignores callbacks that do not match.
4. The app posts the code, the PKCE verifier, the nonce, the redirect URI, a
   device name and this PC's machine ID to `POST /v1/auth/session`.
5. The server redeems the code with the issuer. It verifies the ID token
   (signature from JWKS, issuer, audience, nonce and `at_hash`) and reads
   userinfo. It saves or updates the user, keyed by issuer and `sub`, never
   by email.
6. The server returns its own access token (30 minutes) and refresh token.
   A device session lasts 30 days. Only SHA-256 hashes of the tokens are
   stored.
7. The app saves the tokens in `account.json` in its settings folder:
   `~/Library/Application Support/RekaGaming` on macOS (mode 0600) and
   `%APPDATA%\RekaGaming` on Windows. The tokens only go to the Reka API.

The ID token and the issuer's tokens never leave the server. The app never
holds database credentials.

The machine ID identifies the PC. The app reads the operating system's ID
(`IOPlatformUUID` from `ioreg` on macOS, `MachineGuid` from the registry on
Windows) and sends only a salted SHA-256 of it, 64 hex characters. It does not
use the MAC address, which macOS and Windows randomise on Wi-Fi and which
changes with VPNs and network adapters. The code is `machine_id` in
`crates/backend/src/account.rs`.

## API

Every route except `/health` is under `/v1`. Each failure has the same shape:
`{code, message, action}`.

| Route | What it does |
| --- | --- |
| `GET /health` | Returns `ok`. |
| `GET /v1/auth` | Returns `enabled` and `activation_required`, plus `issuer` and `client_id` when sign-in is on. |
| `POST /v1/auth/session` | Takes `code`, `code_verifier`, `nonce`, `redirect_uri`, `device_name` and `machine_id`. Returns `access_token`, `refresh_token`, `token_type` and `expires_in`. A banned account gets `403 account_banned`. |
| `POST /v1/auth/refresh` | Takes `refresh_token`. Rotates both tokens. |
| `POST /v1/auth/sign-out` | Takes `refresh_token`, current or already rotated, and ends that device session. |
| `GET /v1/me` | Needs `Authorization: Bearer <access_token>`. Returns `id`, `name`, `email`, `email_verified`, `picture`, `device_name`, `first_sign_in`, `last_sign_in`, `activation` (null until a key is redeemed) and `device_blocked` (true when the key is bound to other PCs). |
| `POST /v1/activate` | Needs the bearer token. Takes `key`. Redeems it and returns the account. |

Every request with a bearer token also sends the PC's machine ID in the
`x-reka-machine` header. A session belongs to the PC that signed in. If its
tokens arrive with a different machine ID, or none, the server ends the
session and records a `copied_session` alert.

A `401` with `session_expired` means the access token expired but the device
is still signed in: refresh, then send again. A `401` with `sign_in_required`
means the user has to sign in again. A `403` with `account_banned` means the
admin banned the account; the message carries the reason.

Refresh tokens rotate. If the app lost a refresh response, it can replay the
old token within 60 seconds and gets a new pair. A replay after that is
treated as a leaked token, and the device is signed out.

The request and response types live in `crates/db/src/account.rs`. The server
and the app both use them, so a renamed field fails the build.

## Activation keys

An admin makes keys on the server and gives one to each user. The user signs
in, types the key, and the app unlocks. The key logic is in
`crates/api/src/keys.rs`, and the commands are in `crates/api/src/cli.rs`.

The lock is off until the server sets `REKA_ACTIVATION_REQUIRED=true`. That
setting needs sign-in configured, because a key belongs to an account.

### Making and checking keys

Use the admin console. `docs/self-hosting.md` covers setting it up. The admin
API is not on the public API address: reka-api serves `/admin/v1` only on
`ADMIN_BIND_ADDR`, an internal port that only reka-admin reaches. It
follows Rooxcode's operator console: open `/login?key=<ADMIN_URL_KEY>` on the
admin domain and sign in with `ADMIN_USERNAME` and `ADMIN_PASSWORD`. The
console lists keys and who used them, creates keys, revokes them, lists users
and shows an audit log.

The console also shows sharing alerts, bans and unbans accounts, and resets
the PCs bound to a key. See "One PC per key" below.

The key actions also work as commands inside the api container. They use
`DATABASE_URL`, so they need no admin login:

```sh
docker compose -f compose.production.yaml exec api reka-api keys create --label "Discord giveaway" --count 5 --days 365
docker compose -f compose.production.yaml exec api reka-api keys list
docker compose -f compose.production.yaml exec api reka-api keys list active
docker compose -f compose.production.yaml exec api reka-api keys show 12
docker compose -f compose.production.yaml exec api reka-api keys revoke 12
```

- `create` prints each key once, like `REKA-7KQ2-M9XD-4HTP-W3NB`. The database
  keeps only its SHA-256 hash, so save the printed keys. `--days` is how long
  an activation lasts after the user redeems the key. Leave it out for no end
  date. `--devices` sets how many PCs the key may be used on (default 1).
- `list` shows every key with its status (`unused`, `active`, `expired` or
  `revoked`), the account that used it, the activation and expiry dates, and
  the PCs bound to it. Add a status, part of a label or part of an email to
  filter.
- `show` adds the PCs the key is bound to, with the first 8 characters of each
  machine ID and when each was last seen.
- `revoke` stops a key. The account stays signed in but is no longer
  activated, and the app locks on its next check.

### The rules

- A key belongs to the first account that redeems it. Another account gets
  "This key is already in use on another account."
- An account that is already activated keeps its activation, and a second key
  it types is not used up.
- After 5 wrong keys in 10 minutes, the account must wait.
- A key is bound to the PCs that use it, up to its PC limit. See "One PC per
  key".
- Typing is forgiving. Case, spaces, dashes and the `REKA` prefix do not
  matter, and O, I and L read as 0 and 1.

### One PC per key

A key works on its PC limit of PCs, 1 by default. The logic is in
`crates/api/src/devices.rs`.

- The PC that redeems the key is bound to it. With a limit above 1, the next
  PCs that open Reka with the account are bound until the limit is reached.
- The same account on a PC past the limit can sign in, but `GET /v1/me`
  returns `device_blocked: true` and the app stays on "Your key is in use on
  another PC". The bound PC keeps working. The server records a `second_pc`
  alert.
- A copied `account.json` used on another PC ends that session and records a
  `copied_session` alert.
- The server records at most one alert a day per account, PC and kind.
- When a user changes computers, the admin presses Reset PCs on the key's
  page. The next PC that opens Reka with that account is bound instead.

### Bans

The admin bans an account from the Users or Alerts page with a reason, which
the user sees. A banned account:

- gets `403 account_banned` on every request, with the reason in the message;
- cannot sign in again;
- sees "Reka is blocked for this account" in the app, even when activation is
  not required, and even offline, because the app saves the ban.

Unban restores the account. Bans, unbans and PC resets go into the admin's
audit log.

### Sellers

Resellers and the free seller make keys themselves on the seller page, so the
admin does not hand out each key.

- Sellers cannot sign themselves up. A seller asks on Discord or Telegram
  and the admin creates the account; `docs/self-hosting.md`, Becoming a
  seller, has the steps.
- The admin adds a seller on the Sellers page: username, name, password,
  price per key and an optional cap on keys per month. A price of RM 0 is a
  free seller.
- There is no online payment. A paid seller pays the admin on Discord or
  Telegram, for example RM 200 for 10 keys at RM 20. The admin records it as a
  top-up, which adds 10 keys to the seller's balance.
- Each key a paid seller makes takes one from the balance. A free seller has
  no balance and spends nothing. A monthly cap, if set, applies to both and
  resets on the 1st at midnight Malaysia time.
- The check and the spend run in one transaction with the seller's row
  locked, so two clicks at once cannot make more keys than allowed.
- Seller keys are lifetime keys for one PC. The seller writes who each key is
  for; the admin's key list shows which seller made it.
- A seller sees their balance or cap, makes 1 to 10 keys at a time, and sees
  their own keys with whether each was activated, but not the buyer's email.
  Only the admin can revoke a key, reset its PC or ban an account.
- Seller passwords are stored as Argon2 hashes. Sign-in allows 5 attempts per
  username per minute. Turning a seller off or setting a new password ends
  their sessions.
- The password the admin sets travels over chat, so it works once. At first
  sign-in the seller must choose their own before they can see or make keys;
  until then `/seller/v1/keys` answers 403 `password_change_required`. When
  the admin sets a new password (a reset), the seller chooses again at the
  next sign-in. The Sellers page marks these rows "waiting for first
  sign-in". Changing the password ends the seller's other sessions.

The seller API is `/seller/v1` (`session`, `me`, `keys`, `password`) on reka-api's internal
admin listener, reached through reka-admin's `/api/seller/v1`. Seller tokens
have their own audience, so a seller token never works on an admin route. The
admin side is `/admin/v1/sellers`, `/sellers/{id}`, `/sellers/{id}/topup`,
`/disable` and `/enable`.

### In the app

At launch the app calls `account_gate`. When the server requires activation,
setup comes first, then a sign-in screen, then a key screen, then the tabs.
A banned account sees the ban screen instead, and a PC the key is not bound to
sees the "in use on another PC" screen. Account shows the activation and its
end date.

The app remembers that the server requires activation, so blocking the server
does not unlock it. Without the server, a saved activation keeps working for 7
days after the last successful check. After that the app asks to go online.

The app runs on the user's computer, so a patched copy can skip this check.
The keys protect only what the server provides. Downloads still come straight
from the Ascendara index, so they need to move behind the API before the keys
protect them.

`POST /v1/activate` takes `{"key": "..."}` with `Authorization: Bearer`, and
returns the account as `GET /v1/me` does. It binds the key to the redeeming
PC. Failures use the codes `key_not_found`, `key_in_use`, `key_inactive` and
`too_many_attempts`.

## Tables

`crates/db/migrations/`, applied by the server at startup.

- `users`: issuer, subject, name, email, email_verified, picture, and the
  first and last sign-in times. Unique on issuer and subject.
- `device_sessions`: one row per signed-in copy of the app, with the token
  hashes, expiry times and the PC's machine ID.
- `used_refresh_tokens`: rotated refresh tokens, for the replay rule.
- `activation_keys`: one row per key: hash, label, device limit, days, who
  redeemed it and when, expiry and revocation. From
  `0002_activation_keys.sql`.
- `activation_attempts`: wrong keys, for the 5-per-10-minutes limit.
- `key_machines`: the PCs each key is bound to. From `0004_device_lock.sql`,
  which also adds `users.banned_at` and `users.ban_reason`.
- `device_alerts`: `second_pc` and `copied_session` alerts for the admin.
- `admin_sessions` and `audit`: the admin console's sessions and log. From
  `0003_admin.sql`.
- `sellers`, `seller_topups` and `seller_sessions`: resellers, the payments
  the admin recorded, and seller page sessions. `activation_keys.seller_id`
  says which seller made a key. From `0005_sellers.sql`.
  `sellers.must_change_password` is from `0006_seller_password_change.sql`.

## Run it locally

```sh
createdb reka
DATABASE_URL=postgres://localhost/reka \
REKA_AUTH_ISSUER=https://auth.reka-bytes.my/api/auth \
REKA_AUTH_CLIENT_ID=reka-gaming \
cargo run -p reka-api
```

The server listens on `0.0.0.0:50100`. Set `BIND_ADDR` to change it. Without
the two `REKA_AUTH_` variables, sign-in is off and `GET /v1/auth` says so.

The desktop app talks to `http://127.0.0.1:50100`. For a release build, set
`REKA_API_URL` when building, for example
`REKA_API_URL=https://api.example.com cargo tauri build`. `release.yml` sets it
in its top-level `env`, and the build fails if the address is missing from the
app. The same variable at
run time overrides it.

## Host it on your own server

`docs/self-hosting.md` has the full setup with the admin console. The short
version for the API alone follows.

Each release tag builds the image and pushes it to GHCR as
`ghcr.io/rekabytes/reka-api`, tagged `X.Y.Z`, `X.Y` and `latest`. The image is
linux/amd64, runs as an unprivileged user, listens on 50100, and checks itself
with `reka-api healthcheck`. Migrations run when it starts.

On the server, copy `compose.production.yaml` and `crates/api/.env.example`
into the same layout, then:

1. Copy `crates/api/.env.example` to `crates/api/.env`. Set the database
   password in `DATABASE_URL`.
2. Create `.env` next to the compose file with `POSTGRES_PASSWORD=` and the
   same password.
3. If the GHCR package is private, log in once with a token that has
   `read:packages`: `docker login ghcr.io`.
4. Start it:

   ```sh
   REKA_VERSION=0.1.2 docker compose -f compose.production.yaml up -d
   ```

The compose file publishes the API on `127.0.0.1:50100` only. Put a TLS proxy
in front (Caddy, nginx or a Cloudflare tunnel) and point the app's
`REKA_API_URL` at the HTTPS address. Postgres stays on the internal network
with its data in the `postgres-data` volume.

To upgrade, change `REKA_VERSION` and run the same command again.

## Register the client with Reka Bytes

`reka-gaming` must be registered as a native public client, with no secret,
and all three loopback URIs. On the auth-rekabytes host:

```sh
docker compose exec backend node src/register-client.ts reka-gaming "Reka Gaming" \
  http://127.0.0.1:50102/oauth/callback \
  http://127.0.0.1:50103/oauth/callback \
  http://127.0.0.1:50104/oauth/callback
```

Leave `OIDC_CLIENT_SECRET` unset. A desktop app cannot keep a secret.

## Tests

`cargo test -p reka-api` runs the unit tests. The Postgres tests in
`crates/api/tests/` (one file per feature, helpers in `support/mod.rs`) need a server where the user may create
databases. Each test makes its own database and drops it afterwards:

```sh
REKA_TEST_DATABASE_URL=postgres://localhost/postgres cargo test -p reka-api
```

Without that variable they are skipped, as they are in CI.

## Not done yet

- The Windows machine ID (`reg query ... MachineGuid`) is tested only against
  sample output. Nobody has run it on Windows.
- Sessions from apps older than the PC lock have no machine ID, so the
  copied-sign-in check skips them until the user signs in again.
- The tests do not cover the issuer half (redeeming the code and checking the
  ID token). Rooxcode tests that half with a mock issuer that signs tokens.
- The image is built for linux/amd64 only. An arm64 server needs a
  `linux/arm64` entry in the image job's `platforms`.
- The Windows browser launch (`rundll32 url.dll,FileProtocolHandler`) has not
  been run on Windows.
