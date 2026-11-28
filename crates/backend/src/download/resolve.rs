//! Turn a stored share link into a file URL at the moment the download starts.
//!
//! BuzzHeavier file URLs are signed and expire soon after they are issued, so
//! the catalog keeps the share page (`https://buzzheavier.com/{id}`) and Reka
//! asks for a fresh file URL on every attempt. That way a retry never reuses a
//! dead link.
//!
//! The plain HTTP path does what the page's Download button does: read the
//! htmx endpoint from the page, call it, and take the `hx-redirect` header.
//! When the provider's bot check stops that, the desktop shell loads the page
//! in a hidden webview instead and hands back the file URL it was about to
//! download. That fallback is passed in, so this crate never knows about Tauri.

use url::Url;

use super::providers::{public_https, Source};
use super::transfer_error;
use crate::{Code, Error, Result};

/// BuzzHeavier only serves its share pages to visitors coming from SteamRIP.
pub(crate) const BUZZHEAVIER_REFERER: &str = "https://steamrip.com/";

/// Where the file lives, and the Referer the provider expects with it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Located {
    pub url: Url,
    pub referer: Option<String>,
}

/// What the plain HTTP attempt found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    File(Url),
    /// The provider wants a real browser. The text goes to the log only.
    NeedsBrowser(String),
}

/// Pick the file URL for `source`. `browser` is called only for a BuzzHeavier
/// share page that the HTTP path could not resolve.
pub(crate) fn locate(
    agent: &ureq::Agent,
    source: &Source,
    browser: impl FnOnce(&str) -> Result<String>,
) -> Result<Located> {
    if let Some(url) = source.direct.clone() {
        return Ok(Located { url, referer: None });
    }
    if !source.is_buzzheavier_page() {
        let mut error = Error::new(
            Code::InvalidInput,
            "This download link points to a page Reka cannot read.",
        );
        error.action =
            "Its download links are on hosts Reka does not support yet. Pick another game.".into();
        return Err(error);
    }
    let step = resolve_buzzheavier(agent, &source.page)?;
    finish(source, step, browser)
}

/// Accept the HTTP result, or fall back to the browser and check what it
/// returned against the same provider.
pub(crate) fn finish(
    source: &Source,
    step: Step,
    browser: impl FnOnce(&str) -> Result<String>,
) -> Result<Located> {
    let raw = match step {
        Step::File(url) => url.to_string(),
        Step::NeedsBrowser(_) => browser(source.page.as_str())?,
    };
    let parsed = Url::parse(&raw).ok();
    let url = parsed
        .clone()
        .filter(|url| source.accepts_redirect(url) || public_https(url))
        .ok_or_else(|| {
            let host = parsed
                .as_ref()
                .and_then(|url| url.host_str())
                .unwrap_or("an unreadable address");
            transfer_error(
                &format!("BuzzHeavier sent the download to {host}, which Reka does not trust."),
                raw.clone(),
            )
        })?;
    Ok(Located {
        url,
        referer: Some(source.page.to_string()),
    })
}

fn resolve_buzzheavier(agent: &ureq::Agent, page: &Url) -> Result<Step> {
    let mut response = agent
        .get(page.as_str())
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", BUZZHEAVIER_REFERER)
        .call()
        .map_err(|_| transfer_error("Could not reach BuzzHeavier.", "share page request failed"))?;
    let status = response.status().as_u16();
    if let Some(step) = page_status(status)? {
        return Ok(step);
    }
    let html = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| transfer_error("Could not read the BuzzHeavier page.", "share page body"))?;
    let Some(endpoint) = download_endpoint(page, &html) else {
        // A challenge page can answer 200 too. The browser can still get past it.
        return Ok(Step::NeedsBrowser("no download button on the page".into()));
    };

    let response = agent
        .head(endpoint.as_str())
        .header("HX-Request", "true")
        .header("HX-Current-URL", page.as_str())
        .header("Referer", page.as_str())
        .call()
        .map_err(|_| {
            transfer_error(
                "Could not reach BuzzHeavier.",
                "download endpoint request failed",
            )
        })?;
    let status = response.status().as_u16();
    if let Some(step) = page_status(status)? {
        return Ok(step);
    }
    let redirect = response
        .headers()
        .get("hx-redirect")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    Ok(match redirect.and_then(|target| page.join(&target).ok()) {
        Some(url) if url != *page => Step::File(url),
        _ => Step::NeedsBrowser(format!("no hx-redirect (HTTP {status})")),
    })
}

/// `None` means the response is usable. A bot check or an unexpected redirect
/// goes to the browser; a removed file or a rate limit is a real failure.
fn page_status(status: u16) -> Result<Option<Step>> {
    match status {
        200..=299 => Ok(None),
        404 | 410 => {
            let mut error = transfer_error(
                "BuzzHeavier no longer has this file.",
                format!("HTTP {status}"),
            );
            error.action =
                "The uploader removed it. Replace the game's downloadUrl with a new share link."
                    .into();
            Err(error)
        }
        429 => Err(Error::new(
            Code::RateLimited,
            "BuzzHeavier is rate limiting downloads.",
        )),
        other => Ok(Some(Step::NeedsBrowser(format!("HTTP {other}")))),
    }
}

/// The endpoint behind the page's Download button: an `hx-get` attribute
/// ending in `/download?t=…`. It must stay on the page's own host.
fn download_endpoint(page: &Url, html: &str) -> Option<Url> {
    html.split("hx-get=\"").skip(1).find_map(|rest| {
        let value = rest.split('"').next()?.replace("&amp;", "&");
        let url = page.join(&value).ok()?;
        let token = url
            .query_pairs()
            .any(|(key, value)| key == "t" && !value.is_empty());
        (url.host_str() == page.host_str()
            && url.scheme() == "https"
            && url.path().ends_with("/download")
            && token)
            .then_some(url)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Url {
        Url::parse("https://buzzheavier.com/abc123").unwrap()
    }

    #[test]
    fn finds_the_download_button_endpoint() {
        let html = r#"<a hx-get="/other">x</a><button hx-get="/abc123/download?t=tok_9&amp;x=1" hx-swap="none">Download</button>"#;
        let url = download_endpoint(&page(), html).unwrap();
        assert_eq!(
            url.as_str(),
            "https://buzzheavier.com/abc123/download?t=tok_9&x=1"
        );
    }

    #[test]
    fn ignores_endpoints_without_a_token_or_on_another_host() {
        for html in [
            r#"<button hx-get="/abc123/download">D</button>"#,
            r#"<button hx-get="/abc123/download?t=">D</button>"#,
            r#"<button hx-get="https://evil.example/abc123/download?t=x">D</button>"#,
            r#"<button hx-get="/abc123/other?t=x">D</button>"#,
            "<title>Just a moment...</title>",
        ] {
            assert!(download_endpoint(&page(), html).is_none(), "{html}");
        }
    }

    #[test]
    fn a_bot_check_goes_to_the_browser_and_a_removed_file_does_not() {
        assert_eq!(page_status(200).unwrap(), None);
        assert!(matches!(
            page_status(403).unwrap(),
            Some(Step::NeedsBrowser(_))
        ));
        assert!(matches!(
            page_status(503).unwrap(),
            Some(Step::NeedsBrowser(_))
        ));
        assert!(matches!(
            page_status(302).unwrap(),
            Some(Step::NeedsBrowser(_))
        ));
        assert_eq!(page_status(404).unwrap_err().code, Code::Io);
        assert_eq!(page_status(429).unwrap_err().code, Code::RateLimited);
    }

    #[test]
    fn the_browser_result_must_come_from_buzzheavier() {
        let source = Source::parse("https://buzzheavier.com/abc123").unwrap();
        let blocked = || Step::NeedsBrowser("HTTP 403".into());

        let cdn = finish(&source, blocked(), |_| {
            Ok("https://storage.example-cdn.net/f/x".into())
        })
        .unwrap();
        assert_eq!(cdn.url.host_str(), Some("storage.example-cdn.net"));

        let found = finish(&source, blocked(), |page| {
            assert_eq!(page, "https://buzzheavier.com/abc123");
            Ok("https://ts.bzzhr.to/d/abc123?v=fresh".into())
        })
        .unwrap();
        assert_eq!(found.url.as_str(), "https://ts.bzzhr.to/d/abc123?v=fresh");
        assert_eq!(
            found.referer.as_deref(),
            Some("https://buzzheavier.com/abc123")
        );

        let error = finish(&source, blocked(), |_| {
            Ok("http://192.168.1.2/file.rar".into())
        })
        .unwrap_err();
        assert!(error.message.contains("192.168.1.2"), "{}", error.message);

        let error = finish(&source, blocked(), |_| {
            Err(Error::new(Code::Cancelled, "The download was cancelled."))
        })
        .unwrap_err();
        assert_eq!(error.code, Code::Cancelled);
    }

    #[test]
    fn an_http_result_skips_the_browser() {
        let source = Source::parse("https://buzzheavier.com/abc123").unwrap();
        let url = Url::parse("https://ts.bzzhr.to/d/abc123?v=1").unwrap();
        let found = finish(&source, Step::File(url.clone()), |_| {
            panic!("the browser must not open")
        })
        .unwrap();
        assert_eq!(found.url, url);

        let off_site = Url::parse("https://localhost/file.rar").unwrap();
        assert!(finish(&source, Step::File(off_site), |_| panic!("no browser")).is_err());
    }
}
