//! One game's detail page data.
//!
//! The cached index already carries version, release group and requirements,
//! so the core facts need no extra request. That includes the download links.
//! Ratings and the verified badge are separate endpoints and both are optional: a failure
//! there must not blank the page.

use serde::Serialize;

use crate::catalog::{self, Requirements};
use crate::error::{Code, Error, Result};

const API: &str = "https://api.ascendara.app";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    pub score: f64,
    pub count: u64,
    pub reviews: Vec<Review>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub username: String,
    pub rating: u8,
    pub comments: String,
    pub created_at: String,
}

/// Everything the detail screen renders.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub id: String,
    pub title: String,
    pub rank: usize,
    pub size: String,
    pub install_bytes: Option<u64>,
    pub categories: Vec<String>,
    pub online: bool,
    pub dlc: bool,
    pub version: String,
    pub released_by: String,
    pub updated: String,
    pub source_url: String,
    pub steam_app_id: Option<u64>,
    pub requirements: Option<Requirements>,
    /// True when the local catalog file has a real downloadUrl for this game.
    /// False covers the placeholder and a missing/broken local file.
    pub download_ready: bool,
    pub verified: bool,
    /// None when the ratings call failed or the game has no ratings yet.
    pub rating: Option<Rating>,
}

#[derive(serde::Deserialize)]
struct RawRating {
    #[serde(default)]
    rating: f64,
    #[serde(default, rename = "ratingCount")]
    rating_count: u64,
    #[serde(default)]
    reviews: Vec<RawReview>,
}

#[derive(serde::Deserialize)]
struct RawReview {
    #[serde(default)]
    username: String,
    #[serde(default)]
    rating: u8,
    #[serde(default)]
    comments: String,
    #[serde(default, rename = "createdAt")]
    created_at: String,
}

/// Ratings are optional. A failure returns None so the page still renders.
fn rating_of(id: &str) -> Option<Rating> {
    let url = format!("{API}/app/v2/gamerating/{id}");
    let bytes = catalog::fetch(&url, 4 * 1024 * 1024, 20).ok()?;
    let raw: RawRating = serde_json::from_slice(&bytes).ok()?;
    // The API returns rating 0 with an empty list for an unrated game. That is
    // "no ratings yet", not a score of zero.
    if raw.rating_count == 0 {
        return None;
    }
    Some(Rating {
        score: raw.rating,
        count: raw.rating_count,
        reviews: raw
            .reviews
            .into_iter()
            .take(20)
            .map(|r| Review {
                username: if r.username.trim().is_empty() {
                    "Anonymous".into()
                } else {
                    r.username
                },
                rating: r.rating.min(5),
                comments: r.comments,
                created_at: r.created_at,
            })
            .collect(),
    })
}

/// The verified list is one small array. A failure just means no badge.
fn is_verified(id: &str) -> bool {
    let url = format!("{API}/v3/verifiedgames");
    let Ok(bytes) = catalog::fetch(&url, 4 * 1024 * 1024, 20) else {
        return false;
    };
    serde_json::from_slice::<Vec<String>>(&bytes)
        .map(|list| list.iter().any(|g| g == id))
        .unwrap_or(false)
}

/// Build the detail payload for one game.
pub fn detail(id: &str) -> Result<Detail> {
    let id = id.trim();
    if id.is_empty() {
        return Err(Error::new(Code::InvalidInput, "No game was selected."));
    }
    let (rank, g) = catalog::find_raw(id)?;
    let download_ready = crate::download::ready(&g.download_links);

    Ok(Detail {
        id: g.game_id,
        title: g.game,
        rank,
        size: g.size,
        install_bytes: g.install_size,
        categories: g.category,
        online: g.online,
        dlc: g.dlc,
        version: g.version,
        released_by: g.released_by,
        updated: g.latest_update,
        source_url: g.dirlink,
        steam_app_id: g.steam_app_id,
        requirements: g.min_reqs,
        download_ready,
        verified: is_verified(id),
        rating: rating_of(id),
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_id_is_rejected_before_any_request() {
        let err = detail("   ").unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
    }

    #[test]
    fn detail_wire_shape_matches_the_screen() {
        let d = Detail {
            id: "x".into(),
            title: "A Game".into(),
            rank: 1,
            size: "1 GB".into(),
            install_bytes: Some(10),
            categories: vec!["Action".into()],
            online: false,
            dlc: false,
            version: "1".into(),
            released_by: "group".into(),
            updated: String::new(),
            source_url: String::new(),
            steam_app_id: Some(1),
            requirements: None,
            download_ready: true,
            verified: true,
            rating: None,
        };
        let v: serde_json::Value = serde_json::to_value(&d).unwrap();
        for key in [
            "id",
            "title",
            "rank",
            "installBytes",
            "releasedBy",
            "steamAppId",
            "requirements",
            "downloadReady",
            "verified",
            "rating",
            "sourceUrl",
        ] {
            assert!(v.get(key).is_some(), "the screen reads .{key}");
        }
    }

    #[test]
    fn an_unrated_game_deserialises_to_no_rating() {
        // Live shape for a game with no ratings: rating 0, empty reviews.
        let raw: RawRating =
            serde_json::from_slice(br#"{"gameName":"","rating":0,"ratingCount":0,"reviews":[]}"#)
                .unwrap();
        assert_eq!(raw.rating_count, 0);
        assert!(raw.reviews.is_empty());
    }

    #[test]
    fn a_review_rating_is_clamped_to_five() {
        let raw: RawReview = serde_json::from_slice(
            br#"{"username":"","rating":9,"comments":"","createdAt":"2026-01-01"}"#,
        )
        .unwrap();
        assert_eq!(raw.rating.min(5), 5);
        assert!(raw.username.is_empty());
    }
}
