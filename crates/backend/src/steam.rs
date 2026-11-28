//! Official Steam store search: resolve a title to its appId when the
//! Ascendara index has none. Verified 2026-11-28 against
//! store.steampowered.com/api/storesearch (public, no key).
//!
//! Only exact, case-insensitive name matches are accepted, so "Minecraft"
//! never resolves to "Minecraft Dungeons". Results (including misses) are
//! cached on disk; the network is touched at most once per title.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use crate::catalog::cache_dir;
use crate::error::{Code, Error, Result};

const SEARCH: &str = "https://store.steampowered.com/api/storesearch/";

#[derive(Debug, Deserialize)]
pub(crate) struct SearchReply {
    #[serde(default)]
    items: Vec<Item>,
}

#[derive(Debug, Deserialize)]
struct Item {
    #[serde(default)]
    name: String,
    #[serde(default)]
    id: u64,
    #[serde(rename = "type", default)]
    kind: String,
}

/// The first app whose name equals the title, ignoring case and surrounding
/// whitespace. DLC/bundles ("type" != "app") are skipped. Pure for tests.
pub(crate) fn pick_app_id(title: &str, reply: &SearchReply) -> Option<u64> {
    let needle = title.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    reply
        .items
        .iter()
        .find(|i| i.id != 0 && i.kind == "app" && i.name.trim().to_lowercase() == needle)
        .map(|i| i.id)
}

fn cache_file(title: &str) -> Result<PathBuf> {
    let dir = cache_dir()?.join("steam-search");
    std::fs::create_dir_all(&dir).map_err(|e| {
        Error::new(Code::Io, "Reka could not create its search cache.")
            .with_detail(format!("{}: {e}", dir.display()))
    })?;
    let key: String = title
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    // A hash of the full normalized title, not a truncated prefix: two titles
    // sharing a first 80 characters ("X" and "X Collector's Edition") would
    // otherwise collide and poison each other's answers forever.
    let mut sum: u64 = 0xcbf29ce484222325;
    for b in key.bytes() {
        sum ^= b as u64;
        sum = sum.wrapping_mul(0x100000001b3);
    }
    Ok(dir.join(format!("t{sum:016x}.id")))
}

/// Resolve a title to an official Steam appId, or None when Steam has no
/// exact match. Cached forever (both outcomes); a throttle surfaces as
/// RateLimited so the caller can back off instead of hammering.
pub fn resolve_title(title: &str) -> Result<Option<u64>> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(None);
    }
    let path = cache_file(title)?;
    if let Ok(text) = std::fs::read_to_string(&path) {
        let text = text.trim().to_string();
        if text == "0" {
            return Ok(None);
        }
        if let Ok(id) = text.parse::<u64>() {
            if id != 0 {
                return Ok(Some(id));
            }
        }
        // Corrupt cache entry: fall through and refetch once.
    }

    let encoded = percent_encoding::utf8_percent_encode(title, percent_encoding::NON_ALPHANUMERIC)
        .to_string();
    let url = format!("{SEARCH}?term={encoded}&l=english&cc=US");
    let bytes = crate::catalog::fetch(&url, 1024 * 1024, 15)?;
    let reply: SearchReply = serde_json::from_slice(&bytes).map_err(|e| {
        Error::new(Code::Internal, "Steam search returned an unreadable reply.")
            .with_detail(e.to_string())
    })?;
    let id = pick_app_id(title, &reply);
    let _ = std::fs::write(&path, id.unwrap_or(0).to_string());
    let _ = SystemTime::now().duration_since(UNIX_EPOCH); // mtime is enough
    Ok(id)
}

/// Official appdetails header URL for an app, disk-cached. Newer Steam apps
/// (2025+) serve headers ONLY under a content-hashed store_item_assets path;
/// the legacy /steam/apps/{id}/header.jpg 404s for them. appdetails carries
/// the exact hashed URL, so it is the authoritative fallback.
pub fn header_url(app_id: u64) -> Result<Option<String>> {
    if app_id == 0 {
        return Ok(None);
    }
    let dir = cache_dir()?.join("steam-search");
    std::fs::create_dir_all(&dir).map_err(|e| {
        Error::new(Code::Io, "Reka could not create its Steam cache.").with_detail(e.to_string())
    })?;
    let path = dir.join(format!("{app_id}-header.url"));
    if let Ok(text) = std::fs::read_to_string(&path) {
        let text = text.trim().to_string();
        if text == "0" {
            return Ok(None);
        }
        if text.starts_with("https://") {
            return Ok(Some(text));
        }
    }
    let url = format!("https://store.steampowered.com/api/appdetails?appids={app_id}&l=english");
    let bytes = crate::catalog::fetch(&url, 4 * 1024 * 1024, 20)?;
    let parsed = parse_header_url(app_id, &bytes);
    let _ = std::fs::write(&path, parsed.as_deref().unwrap_or("0"));
    Ok(parsed)
}

/// Pull data.header_image out of an appdetails reply. Pure for tests.
pub(crate) fn parse_header_url(app_id: u64, bytes: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let entry = v.get(app_id.to_string())?;
    if !entry.get("success")?.as_bool()? {
        return None;
    }
    let url = entry.get("data")?.get("header_image")?.as_str()?.trim();
    // Only Steam's own CDN hosts; never follow an arbitrary URL from a reply.
    if url.starts_with("https://shared.akamai.steamstatic.com/")
        || url.starts_with("https://cdn.akamai.steamstatic.com/")
        || url.starts_with("https://shared.fastly.steamstatic.com/")
        || url.starts_with("https://cdn.fastly.steamstatic.com/")
    {
        Some(url.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(json: &str) -> SearchReply {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn appdetails_header_url_is_taken_only_from_steam_cdn_hosts() {
        let ok = br#"{"3527290":{"success":true,"data":{"header_image":"https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3527290/abc/header.jpg?t=1"}}}"#;
        assert_eq!(
            parse_header_url(3527290, ok).unwrap(),
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3527290/abc/header.jpg?t=1"
        );
        let evil =
            br#"{"3527290":{"success":true,"data":{"header_image":"https://evil.example/x.jpg"}}}"#;
        assert_eq!(parse_header_url(3527290, evil), None);
        let failed = br#"{"3527290":{"success":false}}"#;
        assert_eq!(parse_header_url(3527290, failed), None);
        assert_eq!(parse_header_url(999, ok), None);
    }

    #[test]
    fn an_exact_case_insensitive_match_wins_over_popular_neighbours() {
        // Live shape: searching "Red Dead Redemption" lists RDR2 first.
        let r = reply(
            r#"{"total":2,"items":[
                {"type":"app","name":"Red Dead Redemption 2","id":1174180},
                {"type":"app","name":"Red Dead Redemption","id":2668510}]}"#,
        );
        assert_eq!(pick_app_id("Red Dead Redemption", &r), Some(2668510));
        assert_eq!(pick_app_id("red dead redemption  ", &r), Some(2668510));
    }

    #[test]
    fn a_neighbour_only_reply_is_a_miss_not_a_wrong_game() {
        // Live shape: "Minecraft" only returns Dungeons spin-offs.
        let r = reply(
            r#"{"total":1,"items":[{"type":"app","name":"Minecraft Dungeons","id":1672970}]}"#,
        );
        assert_eq!(pick_app_id("Minecraft", &r), None);
    }

    #[test]
    fn non_app_items_and_zero_ids_are_skipped() {
        let r = reply(
            r#"{"items":[
                {"type":"bundle","name":"PEAK","id":99},
                {"type":"app","name":"PEAK","id":0},
                {"type":"app","name":"PEAK","id":3527290}]}"#,
        );
        assert_eq!(pick_app_id("PEAK", &r), Some(3527290));
    }

    #[test]
    fn empty_titles_and_empty_replies_resolve_to_nothing() {
        assert_eq!(pick_app_id("", &reply(r#"{"items":[]}"#)), None);
        assert_eq!(
            pick_app_id("Hytale", &reply(r#"{"total":0,"items":[]}"#)),
            None
        );
    }
}
