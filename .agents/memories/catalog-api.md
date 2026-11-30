# Catalog API facts (verified 2026-11-25)

Live-tested against `https://api.ascendara.app`. Public, no key, CORS `*`.
Non-commercial use only per the API's own root response.

## Game list

`GET /json/v2/games` returns `{metadata, games: [...]}`. 5086 games, ~3.1 MB.
Fields used by a catalog card: `game`, `gameID`, `imgID`, `size`, `weight`
(popularity, a numeric string), `category` (array), `online` (bool), `dlc`,
`dirlink`, `download_links`, `latest_update`, `steamAppId`, `installSize`.

`weight` is the popularity rank source. Sorting descending gives Schedule I,
Elden Ring Deluxe Edition, BeamNG.drive, Cyberpunk 2077, matching Ascendara's
own "Top Games" row.

## Cover art: use the Steam CDN by steamAppId

CORRECTED 2026-11-25 after a visible bug: Elden Ring rendered GTA V artwork.

`?place={rank}` is **not** ordered by `weight`. GTA V has the LOWEST weight
(rank 5086 of 5086) yet its art came back at place 2, where Elden Ring belongs.
So place is some other server-side ordering and cannot be paired with our
weight-sorted cards. Never map our rank onto `place`.

`/v2/image/{imgID}` still 404s for every real imgID, with or without a signature.

Use Steam's public CDN with the `steamAppId` already in every index entry
(5022 of 5086 games have one). No key, no rate limit worth worrying about:

| Use | URL | Size |
| --- | --- | --- |
| Card / banner | `https://cdn.akamai.steamstatic.com/steam/apps/{appId}/header.jpg` | 460x215 |
| Hero backdrop (preferred) | `.../library_hero_2x.jpg` | 3840x1240 |
| Hero backdrop (fallback) | `.../library_hero.jpg` | 1920x620 |
| Transparent logo overlay | `.../logo.png` | 640x360 RGBA |
| Wide capsule | `.../capsule_616x353.jpg` | 616x353 |
| Portrait | `.../library_600x900_2x.jpg` | 600x900 |

Verified 200 + image/jpeg for Elden Ring (1245620), Schedule I (2322010) and
Ghost of Tsushima (2215430).

Do: key art on `steamAppId`, and fall back to a placeholder when it is absent.
Trap: `?place={rank}` looks like it works because it returns a real JPEG.
Why: it returns the WRONG GAME's JPEG, which is worse than a 404.

## Limits

Images are rate limited to **30 per minute**, shared across image endpoints.
So: never fetch a whole page of covers at once. Fetch only what is on screen,
cap concurrency, cache bytes on disk, and back off on 429. Ascendara trips a
circuit breaker for this exact reason.

Cover sizes seen: 1280x720 and 1920x1080 JPEG, 30 KB to 410 KB.

## Game detail (verified 2026-11-25)

The index entry already carries most of a detail page: `version`, `releasedBy`
(crack group), `minReqs` {os,cpu,ram,gpu,directx,storage}, `steamAppId`,
`installSize` (bytes), `latest_update`, `dirlink`, `download_links`. So detail
needs no extra fetch for the core facts; read it from the cached index by gameID.

Two optional extras, both live-tested:

- `GET /app/v2/gamerating/{gameID}` -> `{gameName, rating, ratingCount, reviews[]}`.
  A game with no ratings returns `rating: 0` and `reviews: []`, NOT a 404. So zero
  means "unrated", not "missing". Reviews carry username, rating, comments,
  createdAt, likeCount; comments is often an empty string.
- `GET /v3/verifiedgames` -> a flat array of gameID strings. Membership is the
  Verified badge.

`/app/v2/gameratings` returns a dict keyed by gameID (586 entries at the time of
writing), useful if a bulk view ever needs it.

## Catalog links and file downloads

- 2026-11-25. The live `/json/v2/games` entry for Geometry Dash, build
  `26002420`, lists a BuzzHeavier share page and a SteamRIP release page.
  Ascendara documents the public API as a game index. Its app handles BuzzHeavier
  link resolution separately. See the public endpoint reference and
  `binaries/AscendaraDownloader/src/providers.rs` at Ascendara commit `ebfbbc3`.
- 2026-11-25. BuzzHeavier documents a file URL on its canonical domain in its
  [landing page guide](https://buzzheavier.com/help/landing_page). Reka streams
  that URL when the catalog supplies it. Ordinary share links keep the
  provider-page flow.

- 2026-11-25. The BuzzHeavier **Download** button now calls the local API
  Anything helper in `scripts/api-anything`. It reads public links from the
  catalog's SteamRIP page and, when linked there, the selected provider page.
  The helper needs Node.js 22.13 or later and the npm dependencies in its own
  directory. It uses the call-only host API with plain HTTPS and keeps no
  browser session. If the tool finds no file URL for the selected release,
  the Downloads page reports that result.
  SUPERSEDED: the app stopped calling this helper on 2026-11-29, and #6
  deleted `scripts/api-anything` on 2026-11-30.

## Composition (implemented 2026-11-25)

Steam's hero is deliberately LOGO-FREE background art; Steam overlays the game
logo on it. Using the hero raw made Schedule I look like an empty night street.

So a banner = `library_hero_2x.jpg` backdrop + `logo.png` overlay, with the text
title as the fallback when no logo exists. Cards keep `header.jpg`, which already
has the logo baked in.

Verified across the top 12 games: all have a 2x hero and a logo except
MECCHA CHAMELEON (appId 4704690, every asset 404) and Forza Horizon 6 (no logo).
So both fallbacks are load-bearing, not theoretical.

`capsule_1846x692.jpg` is 404 on every game tried. Do not use it.

A missing asset is remembered with an empty `<appId>-<kind>.missing` marker so a
logo-less game is not re-requested on every visit. Only `Code::Io` writes that
marker; a throttle or other error must propagate instead.
