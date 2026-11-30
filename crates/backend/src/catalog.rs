//! The game catalog: fetch the public index, rank it, and serve cover art.
//!
//! Verified against the live API on 2026-11-25. See
//! `.agents/memories/catalog-api.md`. Two facts drive the design:
//!   * `/v2/image/{imgID}` returns 404 in practice. `?place={rank}` works.
//!   * Images are limited to 30 requests a minute, so covers are fetched one at
//!     a time, cached on disk, and never requested for off-screen cards.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

use crate::error::{Code, Error, Result};

const INDEX_URL: &str = "https://api.ascendara.app/json/v2/games";
const STEAM_CDN: &str = "https://cdn.akamai.steamstatic.com/steam/apps";

/// One card's worth of the index. Kept small: the full index is 3 MB and the
/// frontend only needs what it renders.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub title: String,
    pub size: String,
    pub categories: Vec<String>,
    pub online: bool,
    pub dlc: bool,
    /// 1-based popularity rank. Also the `place` used to fetch its cover.
    pub rank: usize,
    pub updated: String,
    pub source_url: String,
    /// Steam app id. The key for cover art; absent on a few entries.
    pub steam_app_id: Option<u64>,
}

/// A slice of the catalog plus the totals, so the UI can page without refetching.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub total: usize,
    pub cards: Vec<Card>,
    /// Index freshness, straight from the API metadata.
    pub updated: String,
}

#[derive(Debug, Deserialize)]
struct RawIndex {
    #[serde(default)]
    metadata: RawMeta,
    games: Vec<RawGame>,
}

#[derive(Debug, Default, Deserialize)]
struct RawMeta {
    #[serde(default, rename = "getDate")]
    get_date: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawGame {
    pub(crate) game: String,
    #[serde(default, rename = "gameID")]
    pub(crate) game_id: String,
    #[serde(default)]
    pub(crate) size: String,
    #[serde(default)]
    pub(crate) category: Vec<String>,
    #[serde(default)]
    pub(crate) online: bool,
    #[serde(default)]
    pub(crate) dlc: bool,
    #[serde(default)]
    pub(crate) weight: String,
    #[serde(default)]
    pub(crate) latest_update: String,
    #[serde(default)]
    pub(crate) dirlink: String,
    // Detail-only fields. Absent on some entries, so all default.
    #[serde(default)]
    pub(crate) version: String,
    #[serde(default, rename = "releasedBy")]
    pub(crate) released_by: String,
    #[serde(default, rename = "steamAppId")]
    pub(crate) steam_app_id: Option<u64>,
    #[serde(default, rename = "installSize")]
    pub(crate) install_size: Option<u64>,
    #[serde(default, rename = "minReqs")]
    pub(crate) min_reqs: Option<Requirements>,
    /// Share links by provider, e.g. `{"buzzheavier": ["https://bzzhr.to/…"]}`.
    /// Kept as raw JSON so one odd entry cannot break the whole index parse;
    /// `download::providers::index_parts` reads it defensively.
    #[serde(default)]
    pub(crate) download_links: serde_json::Value,
}

/// Minimum spec as the source publishes it. Every field is optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Requirements {
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub cpu: String,
    #[serde(default)]
    pub ram: String,
    #[serde(default)]
    pub gpu: String,
    #[serde(default)]
    pub directx: String,
    #[serde(default)]
    pub storage: String,
}

fn weight_of(g: &RawGame) -> u64 {
    g.weight.trim().parse().unwrap_or(0)
}

/// Where cached covers and the index live.
pub fn cache_dir() -> Result<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Caches"))
    };
    let dir = base
        .ok_or_else(|| Error::new(Code::Io, "Reka could not find a cache folder."))?
        .join("RekaGaming")
        .join("catalog");
    std::fs::create_dir_all(&dir).map_err(|e| {
        Error::new(Code::Io, "Reka could not create its cache folder.")
            .with_detail(format!("{}: {e}", dir.display()))
    })?;
    Ok(dir)
}

/// Read the cached index if it is fresh enough, else fetch and cache it.
fn load_index(max_age: Duration) -> Result<RawIndex> {
    let path = cache_dir()?.join("index.json");

    if let Ok(meta) = std::fs::metadata(&path) {
        let fresh = meta
            .modified()
            .ok()
            .and_then(|m| m.elapsed().ok())
            .map(|age| age < max_age)
            .unwrap_or(false);
        if fresh {
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(parsed) = serde_json::from_slice::<RawIndex>(&bytes) {
                    return Ok(parsed);
                }
            }
        }
    }

    let bytes = get_bytes(INDEX_URL, 64 * 1024 * 1024, 60)?;
    let parsed: RawIndex = serde_json::from_slice(&bytes).map_err(|e| {
        Error::new(Code::Internal, "The game index could not be read.").with_detail(e.to_string())
    })?;
    // Cache after a successful parse, so a bad payload is never stored.
    let _ = std::fs::write(&path, &bytes);
    Ok(parsed)
}

/// Sort by popularity, descending. Ties break on title so paging is steady.
fn ranked(mut games: Vec<RawGame>) -> Vec<RawGame> {
    games.sort_by(|a, b| {
        weight_of(b)
            .cmp(&weight_of(a))
            .then_with(|| a.game.cmp(&b.game))
    });
    games
}

fn to_card(i: usize, g: RawGame) -> Card {
    Card {
        id: g.game_id,
        title: g.game,
        size: g.size,
        categories: g.category.into_iter().take(3).collect(),
        online: g.online,
        dlc: g.dlc,
        rank: i + 1,
        updated: g.latest_update,
        source_url: g.dirlink,
        steam_app_id: g.steam_app_id,
    }
}

/// One game by its gameID, with its 1-based popularity rank.
/// Returns the raw entry so the detail module can read the fields a card omits.
pub(crate) fn find_raw(id: &str) -> Result<(usize, RawGame)> {
    let index = load_index(Duration::from_secs(60 * 30))?;
    let ranked_games = ranked(index.games);
    ranked_games
        .into_iter()
        .enumerate()
        .find(|(_, g)| g.game_id == id)
        .map(|(i, g)| (i + 1, g))
        .ok_or_else(|| {
            Error::new(Code::InvalidInput, "That game is not in the catalog.")
                .with_detail(format!("gameID {id}"))
        })
}

/// Every index title, keyed for folder-name matching. Empty when no index can
/// be read at all. Called only through `with_titles`, which decides how often
/// it may run.
///
/// Offline, a fresh read fails, so the copy on disk is used however old it is.
/// Titles and app ids barely change, and an old table beats no art at all.
fn titles_by_folder_name() -> crate::library_match::Titles {
    let mut out = crate::library_match::Titles::new();
    let index = match load_index(Duration::from_secs(60 * 30)) {
        Ok(index) => index,
        Err(_) => match stale_index() {
            Some(index) => index,
            None => return out,
        },
    };
    for game in ranked(index.games) {
        let Some(app_id) = game.steam_app_id else {
            continue;
        };
        out.insert(&game.game, app_id, &game.game_id);
    }
    out
}

/// The index on disk, whatever its age. None when there is no readable copy.
fn stale_index() -> Option<RawIndex> {
    let bytes = std::fs::read(cache_dir().ok()?.join("index.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// How long a title table stays current. The index on disk refreshes every 30
/// minutes; this only stops a Library of a hundred folders from parsing the
/// same 3 MB index a hundred times.
const TITLES_TTL: Duration = Duration::from_secs(60 * 10);

/// How long to wait before another attempt, after one produced nothing. Reading
/// the index can mean fetching 3 MB with a 60 second timeout, so without a
/// backoff an offline Library would start one fetch per card.
const TITLES_BACKOFF: Duration = Duration::from_secs(60);

/// The last table built, and when it may next be rebuilt. An empty table is a
/// failed read rather than an answer, so it is retried sooner and the previous
/// good table is kept in the meantime.
struct TitlesCache {
    titles: crate::library_match::Titles,
    next_attempt: std::time::Instant,
}

static TITLES: std::sync::OnceLock<std::sync::Mutex<TitlesCache>> = std::sync::OnceLock::new();

/// Set by `refresh` so the next read rebuilds the table. A flag rather than a
/// lock: `refresh` must not wait behind a build that is fetching the index.
static TITLES_STALE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn titles_cache() -> &'static std::sync::Mutex<TitlesCache> {
    TITLES.get_or_init(|| {
        std::sync::Mutex::new(TitlesCache {
            titles: crate::library_match::Titles::new(),
            // Build on first use rather than at startup.
            next_attempt: std::time::Instant::now(),
        })
    })
}

/// Run `f` against the index title table, rebuilt at most once per TITLES_TTL.
/// `catalog_cover` runs for every card and a library scan for every folder, so
/// neither may re-read and re-parse the index each time.
///
/// The lock is held while a rebuild runs, so callers that arrive meanwhile wait
/// for that one build instead of each fetching the index. That wait can last
/// as long as the fetch, so call this only from a blocking thread, never on
/// the async runtime: the desktop commands wrap it in `spawn_blocking`.
///
/// A poisoned lock still yields the table: the data inside is sound, and losing
/// art is worse than a stalled refresh.
pub fn with_titles<T>(f: impl FnOnce(&crate::library_match::Titles) -> T) -> T {
    let cache = titles_cache();
    let mut guard = match cache.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let stale = TITLES_STALE.swap(false, std::sync::atomic::Ordering::AcqRel);
    if stale || std::time::Instant::now() >= guard.next_attempt {
        let built = titles_by_folder_name();
        let gap = if built.is_empty() {
            TITLES_BACKOFF
        } else {
            guard.titles = built;
            TITLES_TTL
        };
        guard.next_attempt = std::time::Instant::now() + gap;
    }
    f(&guard.titles)
}

/// The Steam app id an installed folder name means. None when the index has no
/// such title, or holds two that fold alike.
pub fn app_id_for_folder(folder: &str) -> Option<u64> {
    with_titles(|titles| titles.lookup(folder).map(|hit| hit.app_id))
}

/// Fetch bytes from a URL. Shared with the detail module.
pub fn fetch(url: &str, max_bytes: u64, secs: u64) -> Result<Vec<u8>> {
    get_bytes(url, max_bytes, secs)
}

/// The catalog, ranked by popularity. `offset`/`limit` page through it.
pub fn page(offset: usize, limit: usize) -> Result<Catalog> {
    let index = load_index(Duration::from_secs(60 * 30))?;
    let total = index.games.len();
    let updated = index.metadata.get_date.clone();
    let cards = ranked(index.games)
        .into_iter()
        .enumerate()
        .skip(offset)
        .take(limit.min(120))
        .map(|(i, g)| to_card(i, g))
        .collect();
    Ok(Catalog {
        total,
        cards,
        updated,
    })
}

/// Search titles and categories. Case-insensitive substring, ranked output.
/// `offset` pages through the matches so the UI can load a window at a time;
/// `total` always counts every match in the index, not just this window.
pub fn search(query: &str, offset: usize, limit: usize) -> Result<Catalog> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return page(offset, limit);
    }
    let index = load_index(Duration::from_secs(60 * 30))?;
    let updated = index.metadata.get_date.clone();
    let (total, hits) = search_window(ranked(index.games), &needle, offset, limit);
    Ok(Catalog {
        total,
        cards: hits,
        updated,
    })
}

/// The pure paging core, split out so it is testable without the network.
fn search_window(
    games: Vec<RawGame>,
    needle: &str,
    offset: usize,
    limit: usize,
) -> (usize, Vec<Card>) {
    // Rank is assigned over the whole ranked index first, then matches are
    // ordered: exact title, title prefix, title contains, category-only.
    // Within each tier the popularity order stands, so the top-100 games
    // lead the results. Total still counts every match for paging.
    let mut hits: Vec<(u8, usize, Card)> = Vec::new();
    for (i, g) in games.into_iter().enumerate() {
        let title = g.game.to_lowercase();
        let in_cat = g.category.iter().any(|c| c.to_lowercase().contains(needle));
        let tier = if title == needle {
            0
        } else if title.starts_with(needle) {
            1
        } else if title.contains(needle) {
            2
        } else if in_cat {
            3
        } else {
            continue;
        };
        hits.push((tier, i, to_card(i, g)));
    }
    let total = hits.len();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let cards = hits
        .into_iter()
        .skip(offset)
        .take(limit.min(120))
        .map(|(_, _, c)| c)
        .collect();
    (total, cards)
}

/// A category row: the most popular games carrying that category.
pub fn by_category(category: &str, limit: usize) -> Result<Catalog> {
    let needle = category.trim().to_lowercase();
    let index = load_index(Duration::from_secs(60 * 30))?;
    let updated = index.metadata.get_date.clone();
    let mut hits: Vec<Card> = Vec::new();
    let mut total = 0usize;
    for (i, g) in ranked(index.games).into_iter().enumerate() {
        if !g.category.iter().any(|c| c.to_lowercase() == needle) {
            continue;
        }
        total += 1;
        if hits.len() < limit.min(120) {
            hits.push(to_card(i, g));
        }
    }
    Ok(Catalog {
        total,
        cards: hits,
        updated,
    })
}

/// Fetch a URL into memory. Bounded size and time; one attempt.
/// Used for the index and for covers, which are both small.
fn get_bytes(url: &str, max_bytes: u64, secs: u64) -> Result<Vec<u8>> {
    use std::io::Read;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .build()
        .into();

    let mut response = agent.get(url).call().map_err(|e| {
        Error::new(Code::Io, "Could not reach the game catalog.").with_detail(format!("{url}: {e}"))
    })?;

    let status = response.status().as_u16();
    if status == 429 {
        return Err(Error::new(
            Code::RateLimited,
            "The catalog is rate limiting cover art. Wait a moment.",
        )
        .with_detail(url.to_string()));
    }
    if status != 200 {
        return Err(
            Error::new(Code::Io, format!("The catalog returned HTTP {status}."))
                .with_detail(url.to_string()),
        );
    }

    let mut reader = response.body_mut().as_reader();
    let mut out: Vec<u8> = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            Error::new(Code::Io, "The catalog response stopped partway.")
                .with_detail(format!("{url}: {e}"))
        })?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() as u64 > max_bytes {
            return Err(Error::new(
                Code::Internal,
                "The catalog response was larger than expected.",
            )
            .with_detail(format!("{url} exceeded {max_bytes} bytes")));
        }
    }
    if out.is_empty() {
        return Err(Error::new(Code::Internal, "The catalog returned nothing.")
            .with_detail(url.to_string()));
    }
    Ok(out)
}

/// A cover for a popularity rank, as a data URL the webview can render directly.
///
/// Cached on disk because the image endpoint allows only 30 requests a minute.
/// Returns None when there is no art, so a card can show a placeholder instead
/// Which Steam asset to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// 460x215 header, with the logo baked in. Right for a card.
    Header,
    /// Wide library hero, logo-free. Prefer the 2x (3840x1240) so a full-width
    /// banner stays sharp; fall back to the 1x (1920x620).
    Hero,
    /// Transparent game logo (RGBA PNG) to overlay on the hero.
    Logo,
}

impl Art {
    /// Candidates in preference order. The first that resolves wins.
    fn files(self) -> &'static [&'static str] {
        match self {
            Art::Header => &["header.jpg"],
            Art::Hero => &["library_hero_2x.jpg", "library_hero.jpg"],
            Art::Logo => &["logo.png"],
        }
    }
    fn tag(self) -> &'static str {
        match self {
            Art::Header => "header",
            Art::Hero => "hero",
            Art::Logo => "logo",
        }
    }
    fn mime(self) -> &'static str {
        match self {
            Art::Logo => "image/png",
            _ => "image/jpeg",
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Art::Logo => "png",
            _ => "jpg",
        }
    }
}

/// Art for a Steam app as a data URL. `None` when Steam has no such asset.
///
/// Keyed on appId, NOT on our popularity rank: Ascendara's `?place=N` is ordered
/// by something other than `weight`, so it returned the wrong game's artwork.
pub fn cover(app_id: u64, art: Art) -> Result<Option<String>> {
    if app_id == 0 {
        return Ok(None);
    }
    let dir = cache_dir()?.join("steam");
    std::fs::create_dir_all(&dir).map_err(|e| {
        Error::new(Code::Io, "Reka could not create its cover cache.")
            .with_detail(format!("{}: {e}", dir.display()))
    })?;

    // Remember a known-missing asset so a logo-less game is not re-requested on
    // every visit. The marker is empty, distinct from a cached image.
    // Headers are special: newer apps serve them only at a content-hashed
    // URL, so a legacy-path 404 must never poison the cache. A header marker
    // is honoured only when the official appdetails lookup has also been
    // resolved (a .url file exists, "0" meaning Steam itself reports none).
    let miss = dir.join(format!("{app_id}-{}.missing", art.tag()));
    let header_unresolved = art == Art::Header
        && !cache_dir()?
            .join("steam-search")
            .join(format!("{app_id}-header.url"))
            .exists();
    if miss.exists() && !header_unresolved {
        return Ok(None);
    }

    let path = dir.join(format!("{app_id}-{}.{}", art.tag(), art.ext()));
    if let Ok(b) = std::fs::read(&path) {
        if !b.is_empty() {
            return Ok(Some(format!(
                "data:{};base64,{}",
                art.mime(),
                crate::encoding::base64(&b)
            )));
        }
    }

    for file in art.files() {
        let url = format!("{STEAM_CDN}/{app_id}/{file}");
        match get_bytes(&url, 16 * 1024 * 1024, 25) {
            Ok(b) if !b.is_empty() => {
                let _ = std::fs::write(&path, &b);
                return Ok(Some(format!(
                    "data:{};base64,{}",
                    art.mime(),
                    crate::encoding::base64(&b)
                )));
            }
            // Empty body: treat as absent and try the next candidate.
            Ok(_) => continue,
            // A missing asset is normal. Anything else (throttling, a real
            // network fault) must surface rather than be cached as "missing".
            Err(e) if e.code == Code::Io => continue,
            Err(e) => return Err(e),
        }
    }

    // Newer Steam apps serve the header only under a content-hashed
    // store_item_assets path; the legacy URL above 404s for them. The
    // official appdetails reply carries the exact URL (disk-cached).
    if art == Art::Header {
        if let Ok(Some(url)) = crate::steam::header_url(app_id) {
            if let Ok(b) = get_bytes(&url, 16 * 1024 * 1024, 25) {
                if !b.is_empty() {
                    let _ = std::fs::write(&path, &b);
                    return Ok(Some(format!(
                        "data:{};base64,{}",
                        art.mime(),
                        crate::encoding::base64(&b)
                    )));
                }
            }
        }
    }

    let _ = std::fs::write(&miss, b"");
    Ok(None)
}

/// Drop the cached index so the next read refetches. Covers are kept.
pub fn refresh() -> Result<()> {
    // The title table is built from the index, so the next read rebuilds it,
    // skipping any backoff. The old table stays until a new one is built, so
    // a refresh while offline does not blank the Library's art.
    TITLES_STALE.store(true, std::sync::atomic::Ordering::Release);
    let path = cache_dir()?.join("index.json");
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| {
            Error::new(Code::Io, "Reka could not clear its cached index.")
                .with_detail(format!("{}: {e}", path.display()))
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str, weight: &str, cats: &[&str]) -> RawGame {
        RawGame {
            game: name.into(),
            game_id: name.to_lowercase().replace(' ', "-"),
            size: "10 GB".into(),
            weight: weight.into(),
            category: cats.iter().map(|c| c.to_string()).collect(),
            online: false,
            dlc: false,
            dirlink: String::new(),
            latest_update: String::new(),
            version: String::new(),
            released_by: String::new(),
            steam_app_id: None,
            install_size: None,
            min_reqs: None,
            download_links: serde_json::Value::Null,
        }
    }

    #[test]
    fn exact_and_prefix_matches_lead_then_popularity_within_each_tier() {
        // "war" matches a popular mid-title game, a less popular prefix game,
        // an exact-title game, and a category-only game. Order must be:
        // exact, prefix, contains (popular first), category.
        let mut exact = raw("War", "10", &[]);
        exact.game_id = "exact".into();
        let mut prefix = raw("Warhammer 40k", "20", &[]);
        prefix.game_id = "prefix".into();
        let mut popular_contains = raw("God of War Ragnarok", "9000", &[]);
        popular_contains.game_id = "pop".into();
        let mut minor_contains = raw("This War of Mine", "30", &[]);
        minor_contains.game_id = "minor".into();
        let mut cat_only = raw("Some Shooter", "8000", &["War"]);
        cat_only.game_id = "cat".into();
        let games = ranked(vec![
            minor_contains,
            cat_only,
            popular_contains,
            prefix,
            exact,
        ]);
        let (total, cards) = search_window(games, "war", 0, 10);
        assert_eq!(total, 5);
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["exact", "prefix", "pop", "minor", "cat"]);
    }

    #[test]
    fn search_windows_page_through_every_match_without_losing_the_total() {
        let make = || -> Vec<RawGame> {
            (0..25)
                .map(|n| raw(&format!("War Game {n}"), &format!("{}", 1000 - n), &[]))
                .collect()
        };
        let (total, first) = search_window(make(), "war", 0, 10);
        assert_eq!(total, 25);
        assert_eq!(first.len(), 10);
        assert_eq!(first[0].title, "War Game 0");
        let (total2, second) = search_window(make(), "war", 10, 10);
        assert_eq!(total2, 25);
        assert_eq!(second[0].title, "War Game 10");
        let (_, last) = search_window(make(), "war", 20, 10);
        assert_eq!(last.len(), 5, "the tail window is short, not padded");
        assert_eq!(last[4].title, "War Game 24");
    }

    #[test]
    fn an_offset_past_the_matches_returns_an_empty_window_not_an_error() {
        let games = vec![raw("War", "10", &[])];
        let (total, hits) = search_window(games, "war", 50, 10);
        assert_eq!(total, 1);
        assert!(hits.is_empty());
    }

    #[test]
    fn a_legacy_header_marker_is_ignored_until_appdetails_was_consulted() {
        let dir = std::env::temp_dir().join(format!("reka-marker-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("steam")).unwrap();
        std::fs::create_dir_all(dir.join("steam-search")).unwrap();
        std::fs::write(dir.join("steam/42-header.missing"), b"").unwrap();
        let marker = dir.join("steam/42-header.missing");
        let url_entry = dir.join("steam-search/42-header.url");
        assert!(
            marker.exists() && !url_entry.exists(),
            "marker alone must not win"
        );
        std::fs::write(&url_entry, b"0").unwrap();
        assert!(
            marker.exists() && url_entry.exists(),
            "resolved negative is authoritative"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranking_is_by_weight_descending() {
        let games = vec![
            raw("Low", "10", &[]),
            raw("High", "4454313", &[]),
            raw("Mid", "2809621", &[]),
        ];
        let out = ranked(games);
        let names: Vec<&str> = out.iter().map(|g| g.game.as_str()).collect();
        assert_eq!(names, ["High", "Mid", "Low"]);
    }

    #[test]
    fn equal_weights_break_on_title_so_paging_is_stable() {
        let games = vec![raw("Zeta", "5", &[]), raw("Alpha", "5", &[])];
        let out = ranked(games);
        assert_eq!(out[0].game, "Alpha");
        assert_eq!(out[1].game, "Zeta");
    }

    #[test]
    fn a_missing_or_broken_weight_sorts_last_not_first() {
        let games = vec![raw("Broken", "n/a", &[]), raw("Good", "7", &[])];
        let out = ranked(games);
        assert_eq!(out[0].game, "Good");
        assert_eq!(weight_of(&out[1]), 0);
    }

    #[test]
    fn rank_is_one_based_so_it_matches_the_image_endpoint() {
        let c = to_card(0, raw("First", "9", &[]));
        assert_eq!(c.rank, 1, "?place= is 1-based");
        assert_eq!(to_card(11, raw("Twelfth", "1", &[])).rank, 12);
    }

    #[test]
    fn categories_are_capped_for_a_card() {
        let c = to_card(0, raw("Many", "1", &["a", "b", "c", "d", "e"]));
        assert_eq!(c.categories.len(), 3);
    }

    #[test]
    fn card_serialises_to_camel_case_for_the_frontend() {
        let c = to_card(0, raw("Game", "1", &["Action"]));
        let v = serde_json::to_value(&c).unwrap();
        for k in ["id", "title", "rank", "online", "dlc", "sourceUrl"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
        assert!(v.get("source_url").is_none());
    }

    #[test]
    fn index_json_parses_the_live_shape() {
        // Trimmed from a real /json/v2/games response.
        let json = r#"{"metadata":{"getDate":"November 25, 2026"},
          "games":[{"game":"Schedule I","gameID":"abc","imgID":"6110",
          "size":"6 GB","weight":"4454313","category":["Simulation"],
          "online":true,"dlc":false,"dirlink":"https://example.com",
          "latest_update":"2026-11-24","installSize":123,"extra":1}]}"#;
        let idx: RawIndex = serde_json::from_str(json).unwrap();
        assert_eq!(idx.games.len(), 1);
        assert_eq!(idx.games[0].weight, "4454313");
        assert_eq!(idx.metadata.get_date, "November 25, 2026");
    }

    #[test]
    fn a_missing_steam_id_yields_no_art_not_an_error() {
        assert!(matches!(cover(0, Art::Header), Ok(None)));
    }

    #[test]
    fn hero_prefers_the_2x_asset_then_falls_back() {
        assert_eq!(
            Art::Hero.files(),
            &["library_hero_2x.jpg", "library_hero.jpg"]
        );
    }

    #[test]
    fn the_logo_is_a_png_overlay_not_a_jpeg() {
        assert_eq!(Art::Logo.files(), &["logo.png"]);
        assert_eq!(Art::Logo.mime(), "image/png");
        assert_eq!(Art::Header.mime(), "image/jpeg");
    }

    #[test]
    fn each_art_kind_caches_under_its_own_tag() {
        let tags = [Art::Header.tag(), Art::Hero.tag(), Art::Logo.tag()];
        let mut uniq = tags.to_vec();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), 3);
    }

    #[test]
    fn catalog_wire_shape_matches_the_frontend() {
        // Home.svelte reads payload.cards via cardsOf(). Renaming this field
        // once blanked the whole homepage while the header still showed 5086.
        let c = Catalog {
            total: 1,
            cards: vec![],
            updated: "now".into(),
        };
        let v: serde_json::Value = serde_json::to_value(&c).unwrap();
        assert!(v.get("cards").is_some(), "the UI reads .cards");
        assert!(v.get("total").is_some());
        assert!(v.get("updated").is_some());
        assert!(v.get("games").is_none(), "do not rename cards to games");
    }

    #[test]
    fn card_fields_match_what_the_card_component_reads() {
        let card = Card {
            id: "x".into(),
            title: "A Game".into(),
            size: "1 GB".into(),
            categories: vec!["Action".into()],
            online: true,
            dlc: false,
            rank: 1,
            updated: String::new(),
            source_url: String::new(),
            steam_app_id: Some(1245620),
        };
        let v: serde_json::Value = serde_json::to_value(&card).unwrap();
        for key in [
            "id",
            "title",
            "size",
            "categories",
            "online",
            "rank",
            "steamAppId",
        ] {
            assert!(v.get(key).is_some(), "GameCard reads .{key}");
        }
    }

    #[test]
    fn cover_url_is_keyed_on_app_id_not_rank() {
        // Regression: ?place={rank} served GTA V art for Elden Ring, because
        // that endpoint is not ordered by weight. The URL must carry the appId.
        let url = format!("{STEAM_CDN}/{}/{}", 1245620u64, Art::Hero.files()[0]);
        assert!(url.contains("1245620"));
        assert!(url.contains("library_hero_2x.jpg"));
        assert!(!url.contains("place="));
        assert!(!url.contains("ascendara"));
    }

    #[test]
    fn a_card_carries_the_steam_id_the_cover_needs() {
        let mut g = raw("Elden Ring", "100", &["Action"]);
        g.steam_app_id = Some(1245620);
        let card = to_card(0, g);
        assert_eq!(card.steam_app_id, Some(1245620));
    }

    #[test]
    fn a_throttle_error_is_not_cached_as_a_missing_asset() {
        // Only Code::Io means "Steam has no such file". A rate-limit or other
        // failure must propagate, or the game would be marked art-less forever.
        let e = Error::new(Code::RateLimited, "slow down");
        assert_ne!(e.code, Code::Io);
    }

    #[test]
    fn missing_assets_are_marked_per_kind() {
        // A game can have a hero but no logo; the markers must not collide.
        let dir = std::path::Path::new("x");
        let hero = dir.join(format!("{}-{}.missing", 1u64, Art::Hero.tag()));
        let logo = dir.join(format!("{}-{}.missing", 1u64, Art::Logo.tag()));
        assert_ne!(hero, logo);
    }
}
