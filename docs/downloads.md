# How game downloads work

Reka downloads a game from a share link and gets a fresh file URL every time
a download starts. This page explains that flow, where each step lives in the
code, and what to check when a download fails.

Written 2026-11-29. The design copies the approach of Ascendara's downloader
at commit `7379ebe`, mainly `binaries/AscendaraDownloader/src/providers.rs`
and `electron/modules/app/ipc-handlers.js`.

## The problem it solves

BuzzHeavier hands out signed file URLs such as
`https://ts.bzzhr.to/d/{id}?v=...`. A signed URL expires soon after BuzzHeavier
issues it. Reka used to read pasted URLs like that from a local catalog file,
so each link stopped working a short while after someone pasted it.

The share page, such as `https://buzzheavier.com/{id}` or
`https://bzzhr.to/{id}`, does not expire. Reka now starts from the share page
and asks BuzzHeavier for a new signed URL at the moment the download starts.
The local catalog file and the API server that served it were removed on
2026-11-29.

## Where the link comes from

Every link comes from the game's `download_links` in the public game index at
`https://api.ascendara.app/json/v2/games`. `download::sources` takes the
BuzzHeavier links first and the Pixeldrain links second.

Reka skips GoFile, MegaDB, 1fichier and the other providers, because it has no
resolver for them. A game with only those links shows "Reka cannot download
this game yet. Its links are on hosts Reka does not support." On 2026-11-29,
86 of the 100 most popular games had a BuzzHeavier or Pixeldrain link.

When a provider lists several links for one game, each link is one part of the
same release. God of War Ragnarök has two BuzzHeavier links for a 94 GB
release, for example.

The Download button on the game page is enabled when `download::sources` would
succeed. `detail.rs` sets `downloadReady` from `download::ready`.

## Getting a fresh file URL

`crates/backend/src/download/resolve.rs` resolves one share page. It tries a
plain HTTP request first and opens a hidden webview only when that request is
blocked.

### Step 1: plain HTTP

The resolver does what the Download button on the share page does:

1. It requests the share page with `Referer: https://steamrip.com/`.
   BuzzHeavier redirects visitors to SteamRIP when that header is missing.
2. It reads the button's `hx-get="/{id}/download?t=TOKEN"` attribute. The
   endpoint must be on the share page's own host.
3. It sends `HEAD` to that endpoint with `HX-Request: true`,
   `HX-Current-URL` and `Referer` set to the share page.
4. BuzzHeavier answers with an `hx-redirect` header. That header holds the
   signed file URL.

A 404 or 410 means the uploader removed the file, and the download fails with
that message. A 429 means BuzzHeavier is rate limiting, and the download fails
with the `rate-limited` code. Any other non-2xx status sends the resolver to
step 2, and so does a page with no Download button.

As of 2026-11-29, BuzzHeavier answers every plain HTTP client with a Cloudflare
challenge: HTTP 403, a `cf-mitigated: challenge` header and a page titled
"Just a moment...". So step 2 is the path that runs in practice.

### Step 2: the hidden webview

`crates/desktop/src/provider_window.rs` opens a webview window with
`visible(false)`, so the user never sees it. The webview is a real browser
engine, so it passes the Cloudflare check the same way Safari or Edge would.

Tauri 2.12 cannot set a Referer header on a page load. Electron can, which is
how Ascendara does it. Reka gets the header another way:

1. The window opens `https://steamrip.com/robots.txt`. That page is small and
   loads fast.
2. A script sets `location.href` to the share page. The webview then sends
   `Referer: https://steamrip.com/` on its own.
3. When the share page finishes loading, a second script calls the button's
   `hx-get` endpoint and follows `HX-Redirect`. If that fails, the script
   clicks the button instead.
4. The file download starts. The `on_download` handler reads the file URL,
   returns `false` so the webview saves nothing, and sends the URL back to the
   Rust worker.
5. Reka destroys the window.

The window gives up after 60 seconds and checks the cancel flag every 250 ms.
The webview may only go to SteamRIP, BuzzHeavier and
`challenges.cloudflare.com`. The rule is `download::provider_window_allows`.
The window label `provider-N` is not in any Tauri capability, so the remote
page cannot call Reka's commands.

The backend never imports Tauri. `download::download` takes the webview step as
a `browser` closure, and the `download_game` command in
`crates/desktop/src/lib.rs` passes `provider_window::file_url` as that closure.

### Which file URLs Reka trusts

BuzzHeavier serves the file from a storage host outside its own domains. The
first live test failed for that reason. The fix is in
`providers::public_https`. Reka accepts a handed-over file URL when the URL
meets all of these rules:

- The scheme is HTTPS on the default port.
- The URL has no username or password.
- The host is a domain name with a dot, not an IP address.
- The host is not `localhost` or a name under `.local`, `.internal`, `.lan`
  or `home.arpa`.

During the transfer, Reka follows a redirect only to the provider's own
domains or to the same host as the file URL. The error for a refused URL
names the host, so the Downloads card shows which host to look at.

## Downloading the parts

`download_file` in `crates/backend/src/download/mod.rs` handles one or more
parts:

1. It resolves each part right before downloading it. A 47 GB part takes
   hours, so a URL fetched at the start would expire before the last part.
2. It writes every part into one folder, `{library}/Downloads/{title}`. Reka
   creates that folder only after the first good response.
3. Before each part, it checks free space for this part's size times the
   number of parts left plus the number of parts in total. That covers the
   remaining downloads and the extraction.
4. It reports progress across the whole release. The total is an estimate: the
   bytes already written plus this part's size times the parts left.
5. It checks the cancel flag between 64 KB chunks.

If a part fails or the user cancels, `Destination` deletes every part it wrote
and the folder.

## Extraction

`finish` unpacks every zip, rar and 7z file into the game folder. It tells
them apart by their first bytes, not the file name. Any other file is saved as
it is and the download is marked not extracted, which leaves the game without
a Play button in the Library. Before 2026-12-05 that happened to every 7z
download.

Entry handling copies Ascendara's downloader (`util.rs` `clean_member_name`
and `member_path`, `archive.rs`). Both `\` and `/` separate folders, because
unrar on Windows reports names like `Game\bin\game.exe`. Before 2026-11-29
Reka refused `\`, so every RAR failed on Windows with "The archive contains an
unsafe path". A name is still refused when it is absolute, has a drive letter,
or has a part that is empty, `.` or `..`, ends in a space or a dot, holds a
control character or `:<>"|?*`, or is a Windows device name such as `CON` or
`COM1`. Nothing is written through a link inside the game folder. Folders,
links, `.url` shortcuts and `_CommonRedist` are skipped. RAR and 7z archives
open with SteamRIP's password, `steamrip.com`, and each extracted file must be
its stated size. A 7z split into raw volumes (`game.7z.001`, `game.7z.002`) is
not handled yet: only the first volume carries the 7z header, so extraction
fails and the parts stay on disk. For a split RAR
set such as `game.part1.rar` and `game.part2.rar`, it extracts only the first
volume, and unrar reads the rest. `extract::is_later_volume` decides which
volume comes first. Reka deletes the archive parts only after every entry
extracted. If extraction fails, the parts stay on disk.

A successful extract writes the library sidecar through
`installed::record_download`, so the game appears in the Library tab.

## Antivirus on Windows

Windows Security sometimes flags a game file by mistake and deletes or locks
it during a download or an extraction. In Account, on Windows, the user can add
the library folder as a Windows Defender exclusion. Reka never turns Defender
off. The code is `crates/backend/src/defender.rs`, ported from Ascendara's
`folder-exclusion` handler:

1. It checks that Defender is the antivirus doing the scanning. If another
   antivirus is in charge, it tells the user to add the exclusion there.
2. It runs `Add-MpPreference -ExclusionPath` in an elevated PowerShell, which
   raises one UAC prompt.
3. The elevated process writes the exclusion list to a temp file, because
   Windows hides that list from normal processes. Reka reads the file to
   confirm the folder is on the list. Tamper Protection or a company policy can
   block the change, and the error says so.

Downloads go to `{library}/Downloads`, so one exclusion on the library folder
covers both the downloads and the installed games. Nobody has run this on
Windows yet.

## Retry

The Retry button calls `download_game` again. That call resolves every link
again, so a retry never reuses an expired URL. Reka has no partial resume, so
a retry starts the download from zero.

## When a download fails

| Message on the Downloads card | Cause | What to do |
| --- | --- | --- |
| Reka cannot download this game yet. | The index has no BuzzHeavier or Pixeldrain link for the game. | Write a resolver for one of its hosts. See "Adding a provider". |
| BuzzHeavier did not hand over the file in time. | The hidden webview did not catch a download within 60 seconds. Cloudflare may want a click, or BuzzHeavier changed its page. | Retry once. If it keeps failing, see the debugging steps in `.agents/skills/reka-downloads/SKILL.md`. |
| BuzzHeavier sent the download to *host*, which Reka does not trust. | The file URL failed `public_https`. | Check the host. If it is a real BuzzHeavier storage host that the rules block, update `public_https`. |
| BuzzHeavier no longer has this file. | The share page returned 404 or 410. | Replace the link. |
| BuzzHeavier is rate limiting downloads. | HTTP 429. | Wait a few minutes. |

## Adding a provider

The steps for writing a resolver for a new file host are in the "Writing a
resolver" section of `.agents/skills/reka-downloads/SKILL.md`.

## What Reka does not support yet

- GoFile folders. Ascendara creates a guest account token and signs each
  request with an `X-Website-Token` header.
- MegaDB, 1fichier, DataNodes and the other providers that need a click
  through their own page.
- Resuming a partial download.
- Showing the hidden window when Cloudflare asks for a click. Ascendara shows
  its window after 30 seconds.
- Windows. Nobody has run the hidden webview on Windows yet.
