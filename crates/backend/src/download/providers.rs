use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Host {
    Pixeldrain,
    Gofile,
    Buzzheavier,
    Fileditch,
    ProviderPage(&'static str),
}

fn at_domain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn host_kind(host: &str) -> Option<Host> {
    if matches!(host, "pixeldrain.com" | "www.pixeldrain.com") {
        Some(Host::Pixeldrain)
    } else if at_domain(host, "gofile.io") {
        Some(Host::Gofile)
    } else if [
        "buzzheavier.com",
        "bzzhr.co",
        "bzzhr.to",
        "fafda.to",
        "fuckingfast.net",
        "fuckingfast.co",
    ]
    .iter()
    .any(|domain| at_domain(host, domain))
    {
        Some(Host::Buzzheavier)
    } else if ["fileditchfiles.me", "itsfileditchfiles.st", "fileditch.com"]
        .iter()
        .any(|domain| at_domain(host, domain))
    {
        Some(Host::Fileditch)
    } else if at_domain(host, "megadb.net") || at_domain(host, "megadb.xyz") {
        Some(Host::ProviderPage("megadb"))
    } else {
        ["datanodes.to", "1fichier.com", "vikingfile.com", "qiwi.gg"]
            .into_iter()
            .find(|domain| at_domain(host, domain))
            .map(Host::ProviderPage)
    }
}

fn trusted_host(url: &Url) -> Option<Host> {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    host_kind(url.host_str()?)
}

pub struct Source {
    pub page: Url,
    pub direct: Option<Url>,
    host: Host,
}

impl Source {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let normalized = if let Some(rest) = raw.strip_prefix("http://") {
            format!("https://{rest}")
        } else if raw.starts_with("//") {
            format!("https:{raw}")
        } else {
            raw.to_owned()
        };
        let mut page = Url::parse(&normalized).ok()?;
        let host = trusted_host(&page)?;
        page.set_fragment(None);
        let path = page.path().trim_end_matches('/');
        let direct = match host {
            Host::Pixeldrain => path
                .strip_prefix("/u/")
                .or_else(|| path.strip_prefix("/api/file/"))
                .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                .and_then(|id| {
                    Url::parse(&format!("https://pixeldrain.com/api/file/{id}?download")).ok()
                }),
            Host::Gofile if path.starts_with("/download/direct/") => Some(page.clone()),
            Host::Buzzheavier if is_buzzheavier_file(&page, path) => Some(page.clone()),
            Host::Fileditch if path.rsplit('/').next().is_some_and(is_archive) => {
                Some(page.clone())
            }
            _ => None,
        };
        Some(Self { page, direct, host })
    }

    pub(crate) fn accepts_redirect(&self, url: &Url) -> bool {
        trusted_host(url) == Some(self.host)
    }

    /// A BuzzHeavier share page. Its file URL is signed and short-lived, so it
    /// is fetched fresh at download time instead of being stored.
    pub(crate) fn is_buzzheavier_page(&self) -> bool {
        self.host == Host::Buzzheavier && self.direct.is_none()
    }
}

/// A file URL a provider handed over: plain HTTPS on the default port, a
/// public domain name, no embedded login. BuzzHeavier serves files from
/// storage hosts outside its own domains, so its handover is trusted on this
/// basis rather than by domain list. IP addresses and local names never pass.
pub(crate) fn public_https(url: &Url) -> bool {
    let Some(url::Host::Domain(host)) = url.host() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && host.contains('.')
        && !["localhost", "local", "internal", "home.arpa", "lan"]
            .iter()
            .any(|local| at_domain(&host, local))
}

/// The share links the game index lists for one release, as parts of one
/// download. BuzzHeavier wins over Pixeldrain; other providers (GoFile,
/// MegaDB, 1fichier…) need resolvers Reka does not have, so they are skipped.
/// A release split across several links lists every part, in order.
pub(crate) fn index_parts(links: &serde_json::Value) -> Option<Vec<Source>> {
    ["buzzheavier", "pixeldrain"]
        .into_iter()
        .find_map(|provider| {
            let parts = links
                .get(provider)?
                .as_array()?
                .iter()
                .map(|link| link.as_str().and_then(Source::parse))
                .collect::<Option<Vec<_>>>()?;
            let usable = !parts.is_empty()
                && parts.len() <= 50
                && parts
                    .iter()
                    .all(|s| s.direct.is_some() || s.is_buzzheavier_page());
            usable.then_some(parts)
        })
}

/// Where the hidden provider window may navigate: SteamRIP (the referring
/// site BuzzHeavier expects), BuzzHeavier's own domains and Cloudflare's
/// challenge host. Anything else, such as an ad redirect, is refused.
pub fn provider_window_allows(url: &Url) -> bool {
    if url.scheme() != "https" {
        return url.as_str() == "about:blank";
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    trusted_host(url) == Some(Host::Buzzheavier)
        || at_domain(host, "steamrip.com")
        || host == "challenges.cloudflare.com"
}

fn is_buzzheavier_file(url: &Url, path: &str) -> bool {
    let Some(id) = path.strip_prefix("/d/").filter(|id| !id.is_empty()) else {
        return false;
    };
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return false;
    }

    // The host documents this as a file URL. Short-host share links are separate.
    match url.host_str() {
        Some("buzzheavier.com") => true,
        Some("ts.bzzhr.to") => url.query().is_some_and(|query| !query.is_empty()),
        _ => false,
    }
}

fn is_archive(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".zip", ".rar", ".7z", ".001"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_pages_and_authorized_file_urls_are_distinct() {
        let pixel = Source::parse("//www.pixeldrain.com/u/AbC321").unwrap();
        assert_eq!(
            pixel.direct.unwrap().as_str(),
            "https://pixeldrain.com/api/file/AbC321?download"
        );
        for page in [
            "https://gofile.io/d/example",
            "https://bzzhr.to/example",
            "https://buzzheavier.com/example",
            "https://buzzheavier.com/d/example/nested",
            "https://ts.bzzhr.to/d/example",
            "https://ts.bzzhr.to/d/example?",
            "https://megadb.net/example",
        ] {
            assert!(Source::parse(page).unwrap().direct.is_none());
        }
        for url in [
            "https://store.gofile.io/download/direct/example/game.zip",
            "https://buzzheavier.com/d/example",
            "https://ts.bzzhr.to/d/example?v=1",
            "https://itsfileditchfiles.st/alpha47/game.part1.rar",
        ] {
            assert!(Source::parse(url).unwrap().direct.is_some());
        }
    }

    #[test]
    fn rejects_untrusted_origins_and_redirects() {
        let pixel = Source::parse("https://pixeldrain.com/u/Example").unwrap();
        for url in [
            "https://pixeldrain.com.example.com/u/Example",
            "https://name@pixeldrain.com/u/Example",
            "https://pixeldrain.com:8443/u/Example",
            "http://localhost/secret",
            "file:///here",
        ] {
            assert!(Source::parse(url).is_none());
        }
        assert!(!pixel.accepts_redirect(&Url::parse("https://gofile.io/d/example").unwrap()));
        assert!(!pixel.accepts_redirect(&Url::parse("http://pixeldrain.com/u/Example").unwrap()));
    }

    #[test]
    fn only_buzzheavier_share_pages_need_resolving() {
        assert!(Source::parse("https://buzzheavier.com/abc123")
            .unwrap()
            .is_buzzheavier_page());
        assert!(Source::parse("https://bzzhr.to/abc123")
            .unwrap()
            .is_buzzheavier_page());
        assert!(!Source::parse("https://ts.bzzhr.to/d/abc?v=1")
            .unwrap()
            .is_buzzheavier_page());
        assert!(!Source::parse("https://megadb.net/abc")
            .unwrap()
            .is_buzzheavier_page());
    }

    #[test]
    fn index_links_pick_a_supported_provider_and_keep_every_part() {
        let links = serde_json::json!({
            "megadb": ["https://megadb.net/x"],
            "buzzheavier": ["https://bzzhr.to/part1", "https://bzzhr.to/part2"],
            "pixeldrain": ["https://pixeldrain.com/u/abc"]
        });
        let parts = index_parts(&links).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].page.as_str(), "https://bzzhr.to/part2");

        let pixel = serde_json::json!({"pixeldrain": ["https://pixeldrain.com/u/abc"]});
        assert!(index_parts(&pixel).unwrap()[0].direct.is_some());

        for links in [
            serde_json::json!({"megadb": ["https://megadb.net/x"]}),
            serde_json::json!({"buzzheavier": []}),
            serde_json::json!({"buzzheavier": ["https://evil.example/x"]}),
            serde_json::json!({"buzzheavier": "https://bzzhr.to/x"}),
            serde_json::Value::Null,
        ] {
            assert!(index_parts(&links).is_none(), "{links}");
        }
    }

    #[test]
    fn handed_over_file_urls_must_be_public_https() {
        for url in [
            "https://storage.example-cdn.net/f/abc?sig=1",
            "https://ts.bzzhr.to/d/abc?v=1",
        ] {
            assert!(public_https(&Url::parse(url).unwrap()), "{url}");
        }
        for url in [
            "http://storage.example-cdn.net/f/abc",
            "https://127.0.0.1/f",
            "https://[::1]/f",
            "https://localhost/f",
            "https://nas.local/f",
            "https://intranet/f",
            "https://cdn.example.net:8443/f",
            "https://user:pw@cdn.example.net/f",
        ] {
            assert!(!public_https(&Url::parse(url).unwrap()), "{url}");
        }
    }

    #[test]
    fn the_provider_window_stays_on_known_hosts() {
        for url in [
            "https://steamrip.com/robots.txt",
            "https://buzzheavier.com/abc",
            "https://ts.bzzhr.to/d/abc?v=1",
            "https://challenges.cloudflare.com/cdn-cgi/x",
            "about:blank",
        ] {
            assert!(provider_window_allows(&Url::parse(url).unwrap()), "{url}");
        }
        for url in [
            "http://buzzheavier.com/abc",
            "https://ads.example.com/",
            "https://steamrip.com.example.com/",
            "file:///etc/passwd",
        ] {
            assert!(!provider_window_allows(&Url::parse(url).unwrap()), "{url}");
        }
    }
}
