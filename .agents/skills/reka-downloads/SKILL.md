---
name: reka-downloads
description: How Reka turns a share link into a game download (BuzzHeavier resolver, hidden webview fallback, multi-part releases, extraction). Read before changing download code, writing a resolver for a new file host, or debugging a failed download.
---

# Reka downloads

Verified against the code on 2026-11-29, after the first successful live
download. The full explanation for humans is in `docs/downloads.md`. This
file lists the rules, traps and steps an agent needs.

## Files

| File | Job |
| --- | --- |
| `crates/backend/src/download/providers.rs` | `Source::parse`, host lists, `index_parts`, `public_https`, `provider_window_allows`. |
| `crates/backend/src/download/resolve.rs` | Share page to file URL. `locate`, `finish` (resolver: takes a `Step`, returns `Located`), `Step::NeedsBrowser`. |
| `crates/backend/src/download/mod.rs` | The surface the shell calls: `download`, `download_file` over parts, `register`/`cancel`/`unregister`, `Progress`, `Stage`, `Receipt`. `sources` and `ready` read the index's `download_links`; `ready` drives the button. |
| `crates/backend/src/download/destination.rs` | `Destination`: the `{library}/Downloads/{title}` folder, `.reka.part` naming, publish on size match, delete-all on drop. |
| `crates/backend/src/download/filename.rs` | `disposition_name`, `filename_from_url`, `safe_filename`. Names a download may take on disk. |
| `crates/backend/src/download/transfer.rs` | `Part`, `fetch_part`, `finish` (transfer: takes the `Destination`, returns a `Receipt`). The read loop, the size ceiling, the page-instead-of-file check, extraction. |
| `crates/backend/src/download/test_support.rs` | `Fixture`, `never`. The fake ureq transport the download tests share. Test-only. |
| `crates/backend/src/extract.rs` | zip, rar and 7z (`sevenz-rust2`, pure Rust), `is_later_volume` for split RAR sets. |
| `crates/desktop/src/provider_window.rs` | Hidden webview fallback, `file_url`. |
| `crates/desktop/src/lib.rs` | `download_game` passes `provider_window::file_url` as the `browser` closure. |

## Rules

- Start from share links and never store a signed file link. A signed
  `ts.bzzhr.to/d/{id}?v=...` URL expires soon after BuzzHeavier issues it.
- Resolve right before each part downloads, never ahead of time. A 47 GB part
  takes hours.
- `reka-backend` never imports Tauri. Anything that needs a window goes
  through the `browser: FnMut(&str) -> Result<String>` closure.
- The provider window label is `provider-N` and must stay out of
  `capabilities/default.json`. A remote page must never reach `invoke`.
- `on_download` must return `false`. Reka streams the file itself, with
  progress, the disk check and extraction.
- Keep `RawGame.download_links` as `serde_json::Value`. One odd entry must not
  break the whole index parse.
- A Retry re-runs `download_game`, which resolves every link again. Do not
  cache a resolved URL anywhere, including the Downloads history.

## Traps

- Tauri 2.12 cannot set request headers, including Referer, on a webview page
  load. Do not search for an option. The window opens
  `https://steamrip.com/robots.txt`, then sets `location.href` to the share
  page, so the webview sends the SteamRIP origin as Referer.
- Jump only from SteamRIP's `robots.txt`. If the share page bounces back to
  another SteamRIP page, a second jump would loop. The 60 second timeout
  reports it instead.
- Cloudflare's check page has the same URL as the page behind it. The jump
  script skips a page titled "Just a moment..." and runs on the reload.
- BuzzHeavier serves files from a storage host outside its own domains. A
  domain allowlist for the file URL failed the first live test with "sent the
  download to a site Reka does not trust". `public_https` replaced it. Do not
  go back to a domain list for the file URL.
- The `hx-get` endpoint of the Download button is different: it must stay on
  the share page's host.
- In the page script, `fetch` needs `redirect: "manual"`. Without it, a 3xx
  makes `fetch` download the whole game into page memory.
- A plain HTTP client gets HTTP 403 with `cf-mitigated: challenge` from every
  BuzzHeavier URL, even `/`, as of 2026-11-29. A 403 from the resolver is
  normal and leads to the webview. It does not mean the resolver is broken.
- The Downloads history in localStorage does not keep the error `detail`.
  Put any fact needed for diagnosis, such as the refused host, in the
  `message`.
- Several links under one provider are parts of one release, not mirrors.
  Download all of them into one folder.

## Debugging a failed download

1. Read the message on the Downloads card, then check the table in
   `docs/downloads.md`.
2. To see what BuzzHeavier returns to plain HTTP, run this with a share id.
   Expect 403 while Cloudflare is on:

   ```sh
   curl -s -o /dev/null -w '%{http_code}\n' -H 'Referer: https://steamrip.com/' https://buzzheavier.com/SHARE_ID
   ```

3. To see the hidden window, temporarily change `.visible(false)` to
   `.visible(true)` in `provider_window.rs`, run `cargo tauri dev`, and start
   the download. Revert before committing.
4. If BuzzHeavier changed its page, check that the Download button still has
   an `hx-get` attribute containing `/download`. `START_SCRIPT` and
   `download_endpoint` both depend on it.
5. To read the stored history, open the `localstorage.sqlite3` files under
   `~/Library/WebKit/reka-desktop/WebsiteData/Default/`. The values are
   UTF-16LE JSON under the key `reka.downloadHistory`. Open them read-only.

## Writing a resolver

A resolver turns a link the catalog stores into a file URL Reka can stream.
Write one when a provider's stored link is a page, not a file. Follow these
steps in order.

### 1. Find out how the provider hands over the file

Do not guess. Use one of these sources:

- Ascendara's code. `binaries/AscendaraDownloader/src/providers.rs` has the
  Pixeldrain, BuzzHeavier and GoFile resolvers, and
  `electron/modules/app/ipc-handlers.js` has the window flow used for
  BuzzHeavier and MegaDB. Repository: https://github.com/ascendara/Ascendara.
  Clone it into an empty temp directory and read it there.
- A browser's developer tools. Open the share page, open the Network tab with
  "Preserve log" on, click Download, and find the request whose response
  carries the file URL. That can be a redirect, a header such as
  `hx-redirect`, or a JSON field. Note the method, the headers the page sends,
  and any token the page embeds.
- The provider's own documentation, when it has any. BuzzHeavier documents
  its file URL at https://buzzheavier.com/help/landing_page.

Then test with `curl` from the shell. Record what a plain client gets, such
as a 200 page, a 403 Cloudflare challenge, or a redirect. That decides
whether the provider needs the webview.

### 2. Pick the kind of resolver

| Kind | When | Where | Example |
| --- | --- | --- | --- |
| URL rewrite | The file URL can be built from the share URL alone. | `Source::parse` sets `direct`. No network call. | Pixeldrain: `/u/{id}` becomes `/api/file/{id}?download`. |
| HTTP resolver | A plain client can read the page or call an API. | A function in `resolve.rs` that returns `Step`. | BuzzHeavier's step 1. |
| API with a token | The provider wants a session or signed request first. | Same as the HTTP resolver, with the token step first. | GoFile in Ascendara: guest account token plus `X-Website-Token`. |
| Webview | A bot check or a click blocks plain clients. | `Step::NeedsBrowser` plus the window in `provider_window.rs`. | BuzzHeavier's step 2. |

Pick the simplest kind that works. A URL rewrite needs no resolver at all.

### 3. Register the host

In `crates/backend/src/download/providers.rs`:

1. Add a variant to `Host` and its domains to `host_kind`. `at_domain`
   matches the domain and its subdomains.
2. In `Source::parse`, set `direct` for links that already point at a file,
   and leave it `None` for share pages.
3. Add a `Source` method like `is_buzzheavier_page` that says when a link
   needs this resolver.
4. Add the provider key, as the index spells it, to the list in
   `index_parts`. The list order is the priority order.

### 4. Write the HTTP step

Add a function to `resolve.rs` with the same shape as `resolve_buzzheavier`:

```rust
fn resolve_example(agent: &ureq::Agent, page: &Url) -> Result<Step> {
    let mut response = agent
        .get(page.as_str())
        .header("Accept", "text/html,application/xhtml+xml")
        .call()
        .map_err(|_| transfer_error("Could not reach Example.", "share page request failed"))?;
    if let Some(step) = page_status(response.status().as_u16())? {
        return Ok(step);
    }
    let html = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| transfer_error("Could not read the Example page.", "share page body"))?;
    match file_url_from_page(page, &html) {
        Some(url) => Ok(Step::File(url)),
        None => Ok(Step::NeedsBrowser("no file link on the page".into())),
    }
}
```

Then route to it in `locate`, next to the BuzzHeavier branch, and pass its
`Step` to `finish`.

The contract:

- Return `Step::File(url)` when you have the file URL.
- Return `Step::NeedsBrowser(reason)` when a real browser could still get
  past whatever stopped you, such as a challenge page or a missing button.
  `reason` goes to the log only.
- Return `Err` when retrying cannot help. A removed file is HTTP 404 or 410.
  A rate limit is HTTP 429 with `Code::RateLimited`. `page_status` already
  maps these, so reuse it unless the provider uses different codes.
- Every error needs a `message` and an `action`. Use `transfer_error` for
  network failures. Name the provider in the message.

The agent rules:

- Use the `agent` passed in. It is HTTPS only, follows no redirects, and does
  not treat HTTP errors as failures, so you read the status yourself.
- Cap every body you read. Use 2 MB for a page.
- Parse with `str` methods and `url::Url`, as `download_endpoint` does. The
  backend has no `regex` dependency, and adding one needs a reason.
- Join relative links with `page.join(...)`, then check the result's host
  before you request it. An endpoint taken from a page must stay on the
  page's host.
- Send a session token or cookie only to the provider's own domains. Never
  attach it to the file URL if that is on another host.
- Never put a guessed or hard-coded file URL in code.

### 5. Add the webview step, if needed

The window in `crates/desktop/src/provider_window.rs` is written for
BuzzHeavier today. Its entry page, page script, timeout message and allowlist
name BuzzHeavier or SteamRIP. For a second provider, generalize it rather
than copying it:

1. Pass a per-provider plan into `file_url`: the entry URL, the page script,
   and the provider name for the timeout message.
2. Extend `provider_window_allows` with the provider's domains only.
3. Write a page script that does what the Download button does and lets the
   download start. `on_download` catches the URL and cancels the save, so the
   script never needs to read the file.
4. In page scripts, call `fetch` with `redirect: "manual"`. Otherwise a
   redirect to the file downloads the whole game into page memory.
5. Keep the window hidden. Keep the label `provider-N` and keep it out of
   every capability.

The webview is a real browser engine, and it passes bot checks the way a
browser does. Do not write code that fakes, solves or skips a CAPTCHA or a
challenge. If a provider needs a human click, report that to the user. The
option there is to show the window after a timeout, as Ascendara does.

### 6. Generalize what still says BuzzHeavier

These spots assume one provider. Change them when the second resolver lands:

- `locate` routes with `is_buzzheavier_page`.
- `finish` says "BuzzHeavier sent the download to...". Pass the provider
  name in.
- `provider_window::file_url` and its timeout message, from step 5.

### 7. Test it

Write unit tests in the same file, next to the code, as the BuzzHeavier
tests in `resolve.rs` do:

- The page parser: a real-shaped page snippet, a page with HTML entities
  such as `&amp;`, a challenge page, and a link on another host.
- The status mapping: 2xx, 403, 404, 429.
- `finish` with a fake `browser` closure: a good URL, a refused URL, and a
  cancelled error.
- `Source::parse` and `index_parts` for the new host.

Unit tests cannot reach the provider. Run `cargo test --workspace`, then ask
the user to download one real game from that provider. Report the result as
untested until they confirm it. Say that Windows is untested.

### 8. Document it

Add the provider to `docs/downloads.md`: where its links come from, how it
resolves, and its rows in the failure table. Add any new trap to the Traps
section of this skill, and record the decision in
`.agents/memories/MEMORY.md`.

## Checks

```sh
cargo test --workspace
cargo check -p reka-desktop
cd crates/desktop/frontend && npm test
```

Windows is untested. Say so when reporting download work.
