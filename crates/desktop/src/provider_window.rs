//! Hidden webview that fetches a fresh BuzzHeavier file URL when the plain
//! HTTP resolver is stopped by the provider's Cloudflare check.
//!
//! The window is never shown. It runs the page the way a browser does, asks
//! the Download button's endpoint for the file URL, catches the download
//! before anything is saved, and closes. The URL then goes back to the Rust
//! transfer, which streams it with progress and extraction as usual.
//!
//! BuzzHeavier wants a SteamRIP Referer, and Tauri cannot set headers on a
//! page load. So the window opens SteamRIP's tiny robots.txt first and goes
//! to the share page from there, which makes the webview send
//! `Referer: https://steamrip.com/` on its own.
//!
//! The window label is `provider-N`. It is not in any capability, so the
//! remote page has no access to Reka's commands.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use reka_backend::{Code, Error, Result};
use tauri::webview::{DownloadEvent, PageLoadEvent};
use tauri::{AppHandle, Url, WebviewUrl, WebviewWindowBuilder};

const ENTRY: &str = "https://steamrip.com/robots.txt";

/// Enough for a Cloudflare check on both sites plus the provider's endpoint.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Leave the SteamRIP page for the share page, once the page is not a
/// Cloudflare check in progress.
fn jump_script(target: &str) -> String {
    let target = serde_json::to_string(target).unwrap_or_else(|_| "\"about:blank\"".into());
    format!(
        r#"(function () {{
  if (document.title.indexOf("Just a moment") !== -1) return;
  location.href = {target};
}})();"#
    )
}

/// Do what the Download button does: call its htmx endpoint and follow the
/// HX-Redirect to the file. Fall back to clicking the button. Either way the
/// download event below catches the file URL.
const START_SCRIPT: &str = r#"(async function () {
  if (window.__rekaStarted) return;
  const trigger = document.querySelector('[hx-get*="/download"]');
  if (!trigger) return;
  window.__rekaStarted = true;
  try {
    const response = await fetch(trigger.getAttribute("hx-get"), {
      headers: { "HX-Request": "true", "HX-Current-URL": location.href },
      credentials: "include",
      redirect: "manual",
    });
    const next = response.headers.get("HX-Redirect");
    if (next) {
      location.href = new URL(next, location.href).href;
      return;
    }
  } catch (error) {}
  trigger.click();
})();"#;

fn is_steamrip(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| host == "steamrip.com" || host.ends_with(".steamrip.com"))
}

/// Return the file URL the share page was about to download.
///
/// Blocks the calling thread, so call it from a worker, never from the main
/// thread. Checks `cancel` while it waits.
pub fn file_url(app: &AppHandle, page: &str, cancel: &AtomicBool) -> Result<String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let label = format!("provider-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let entry = Url::parse(ENTRY).map_err(|error| {
        Error::new(Code::Internal, "The provider window could not start.")
            .with_detail(error.to_string())
    })?;

    let (found, wait) = mpsc::channel::<Url>();
    let jump = jump_script(page);

    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(entry))
        .title("Reka provider")
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .on_navigation(reka_backend::download::provider_window_allows)
        .on_download(move |_, event| {
            if let DownloadEvent::Requested { url, .. } = event {
                let _ = found.send(url);
            }
            // Never let the webview save the file. Reka streams it itself.
            false
        })
        .on_page_load(move |window, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            let url = payload.url();
            if is_entry(url) {
                // Also fires for Cloudflare's check page at the same URL; the
                // script skips that one and runs on the reload after it.
                let _ = window.eval(&jump);
            } else if is_steamrip(url) {
                // The share page sent us back to SteamRIP. Jumping again
                // would loop, so let the timeout report it.
            } else if reka_backend::download::provider_window_allows(url) {
                let _ = window.eval(START_SCRIPT);
            }
        })
        .build()
        .map_err(|error| {
            Error::new(Code::Internal, "The provider window could not start.")
                .with_detail(error.to_string())
        })?;

    let deadline = Instant::now() + TIMEOUT;
    let outcome = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err(Error::new(Code::Cancelled, "The download was cancelled."));
        }
        match wait.recv_timeout(Duration::from_millis(250)) {
            Ok(url) => break Ok(url.to_string()),
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            Err(_) => {
                let mut error =
                    Error::new(Code::Io, "BuzzHeavier did not hand over the file in time.")
                        .with_detail(format!(
                            "provider window timed out after {}s",
                            TIMEOUT.as_secs()
                        ));
                error.action = "Try again in a minute. If it keeps failing, the share link may have been removed.".into();
                break Err(error);
            }
        }
    };
    let _ = window.destroy();
    outcome
}

/// SteamRIP's robots.txt, the only page the window jumps from.
fn is_entry(url: &Url) -> bool {
    is_steamrip(url) && url.path() == "/robots.txt"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jump_script_quotes_the_target() {
        let script = jump_script("https://buzzheavier.com/a\"b");
        assert!(script.contains(r#"location.href = "https://buzzheavier.com/a\"b";"#));
        assert!(script.contains("Just a moment"));
    }

    #[test]
    fn steamrip_is_matched_by_domain() {
        assert!(is_steamrip(
            &Url::parse("https://steamrip.com/robots.txt").unwrap()
        ));
        assert!(is_steamrip(
            &Url::parse("https://www.steamrip.com/").unwrap()
        ));
        assert!(!is_steamrip(
            &Url::parse("https://steamrip.com.example.com/").unwrap()
        ));
        assert!(is_entry(&Url::parse(ENTRY).unwrap()));
        assert!(!is_entry(&Url::parse("https://steamrip.com/").unwrap()));
    }

    #[test]
    fn the_entry_page_is_allowed_by_the_window_rules() {
        let entry = Url::parse(ENTRY).unwrap();
        assert!(reka_backend::download::provider_window_allows(&entry));
    }
}
