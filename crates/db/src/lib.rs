//! Schema and row mapping. `account` holds the shapes the API server and the
//! desktop app share; the SQL for them is in `migrations/`. The local game
//! library schema below has no driver attached yet.

pub mod account;
pub mod admin_token;

use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS games (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  size_bytes INTEGER NOT NULL,
  provider TEXT NOT NULL,
  source_url TEXT NOT NULL
);";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEntry {
    pub id: String,
    pub title: String,
    pub size_bytes: u64,
    pub provider: String,
    pub source_url: String,
}

impl GameEntry {
    /// Positional parameters matching the column order in SCHEMA.
    pub fn to_row(&self) -> (&str, &str, u64, &str, &str) {
        (
            &self.id,
            &self.title,
            self.size_bytes,
            &self.provider,
            &self.source_url,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> GameEntry {
        GameEntry {
            id: "AubUgv".into(),
            title: "Phantom Blade Zero".into(),
            size_bytes: 150_877_052_714,
            provider: "gofile".into(),
            source_url: "https://gofile.io/d/4gYLZDsM".into(),
        }
    }

    #[test]
    fn row_order_matches_schema_columns() {
        let game = sample();
        let (id, title, size, provider, url) = game.to_row();
        assert_eq!(id, "AubUgv");
        assert_eq!(title, "Phantom Blade Zero");
        assert_eq!(size, 150_877_052_714);
        assert_eq!(provider, "gofile");
        assert_eq!(url, "https://gofile.io/d/4gYLZDsM");
    }

    #[test]
    fn schema_declares_every_column_the_row_writes() {
        for column in ["id", "title", "size_bytes", "provider", "source_url"] {
            assert!(SCHEMA.contains(column), "schema is missing {column}");
        }
    }

    #[test]
    fn serializes_to_camel_case_for_the_frontend() {
        let json = serde_json::to_string(&sample()).expect("serialization failed");
        assert!(json.contains("\"sizeBytes\""));
        assert!(json.contains("\"sourceUrl\""));
    }
}
