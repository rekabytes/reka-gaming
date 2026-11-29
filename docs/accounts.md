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
4. The app posts the code, the PKCE verifier, the nonce, the redirect URI and
   a device name to `POST /v1/auth/session`.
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

## API

Every route except `/health` is under `/v1`. Each failure has the same shape:
`{code, message, action}`.

| Route | What it does |
| --- | --- |
| `GET /health` | Returns `ok`. |
| `GET /v1/auth` | Returns `enabled`, plus `issuer` and `client_id` when sign-in is on. |
| `POST /v1/auth/session` | Takes `code`, `code_verifier`, `nonce`, `redirect_uri` and `device_name`. Returns `access_token`, `refresh_token`, `token_type` and `expires_in`. |
| `POST /v1/auth/refresh` | Takes `refresh_token`. Rotates both tokens. |
| `POST /v1/auth/sign-out` | Takes `refresh_token`, current or already rotated, and ends that device session. |
| `GET /v1/me` | Needs `Authorization: Bearer <access_token>`. Returns `id`, `name`, `email`, `email_verified`, `picture`, `device_name`, `first_sign_in` and `last_sign_in`. |

A `401` with `session_expired` means the access token expired but the device
is still signed in: refresh, then send again. A `401` with `sign_in_required`
means the user has to sign in again.

Refresh tokens rotate. If the app lost a refresh response, it can replay the
old token within 60 seconds and gets a new pair. A replay after that is
treated as a leaked token, and the device is signed out.

The request and response types live in `crates/db/src/account.rs`. The server
and the app both use them, so a renamed field fails the build.

## Tables

`crates/db/migrations/0001_accounts.sql`, applied by the server at startup.

- `users`: issuer, subject, name, email, email_verified, picture, and the
  first and last sign-in times. Unique on issuer and subject.
- `device_sessions`: one row per signed-in copy of the app, with the token
  hashes and expiry times.
- `used_refresh_tokens`: rotated refresh tokens, for the replay rule.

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
`REKA_API_URL=https://api.example.com cargo tauri build`. The same variable at
run time overrides it.

## Host it on your own server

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
`crates/api/tests/accounts.rs` need a server where the user may create
databases. Each test makes its own database and drops it afterwards:

```sh
REKA_TEST_DATABASE_URL=postgres://localhost/postgres cargo test -p reka-api
```

Without that variable they are skipped, as they are in CI.

## Not done yet

- Nobody has signed in end to end against `auth.reka-bytes.my`. The
  `reka-gaming` client is not registered there yet.
- The tests do not cover the issuer half (redeeming the code and checking the
  ID token). Rooxcode tests that half with a mock issuer that signs tokens.
- The server is not deployed, and the release build has no `REKA_API_URL`.
- The image is built for linux/amd64 only. An arm64 server needs a
  `linux/arm64` entry in the image job's `platforms`.
- The Windows browser launch (`rundll32 url.dll,FileProtocolHandler`) has not
  been run on Windows.
