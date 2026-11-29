//! reka-admin settings. ADMIN_TOKEN_SECRET and ADMIN_URL_KEY must match
//! reka-api exactly. The username and password live only on reka-api.

use std::path::PathBuf;

#[derive(Clone)]
pub struct Config {
    /// reka-api's origin, such as `http://api:50100`.
    pub backend: String,
    pub token_secret: String,
    pub url_key: String,
    pub production: bool,
    pub bind_addr: String,
    /// The built admin pages (`frontend/dist`).
    pub static_dir: PathBuf,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("backend", &self.backend)
            .field("production", &self.production)
            .finish_non_exhaustive()
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let value = |key: &str| get(key).unwrap_or_default();
        let production = match value("ENV").trim() {
            "" | "development" => false,
            "production" => true,
            _ => return Err("ENV must be development or production.".into()),
        };
        let backend = value("BACKEND_URL");
        let url = reqwest::Url::parse(backend.trim())
            .map_err(|_| "BACKEND_URL is required, such as http://api:50100.".to_string())?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
        {
            return Err(
                "BACKEND_URL must be an HTTP(S) origin without a path or credentials.".into(),
            );
        }
        let token_secret = value("ADMIN_TOKEN_SECRET");
        let url_key = value("ADMIN_URL_KEY");
        if production && (token_secret.len() < 32 || url_key.len() < 16) {
            return Err(
                "Production admin needs ADMIN_TOKEN_SECRET of 32+ characters and ADMIN_URL_KEY of 16+ characters.".into(),
            );
        }
        Ok(Self {
            backend: url.as_str().trim_end_matches('/').to_owned(),
            token_secret,
            url_key,
            production,
            bind_addr: Some(value("BIND_ADDR"))
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "0.0.0.0:50105".into()),
            static_dir: Some(value("STATIC_DIR"))
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("crates/admin/frontend/dist")),
        })
    }

    /// Both shared values set. Otherwise every page and API path is 404.
    pub fn configured(&self) -> bool {
        !self.token_secret.is_empty() && !self.url_key.is_empty()
    }

    pub fn cookie_name(&self) -> &'static str {
        if self.production {
            "__Host-reka_admin_token"
        } else {
            "reka_admin_token"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(pairs: &[(&str, &str)]) -> Result<Config, String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
    }

    #[test]
    fn the_backend_must_be_a_plain_origin() {
        assert!(config(&[]).is_err());
        assert!(config(&[("BACKEND_URL", "http://api:50100/v1")]).is_err());
        assert!(config(&[("BACKEND_URL", "http://u:p@api:50100")]).is_err());
        let ok = config(&[("BACKEND_URL", "http://api:50100")]).unwrap();
        assert_eq!(ok.backend, "http://api:50100");
        assert!(!ok.configured());
        assert_eq!(ok.bind_addr, "0.0.0.0:50105");
    }

    #[test]
    fn production_needs_strong_shared_values() {
        let weak = [
            ("BACKEND_URL", "http://api:50100"),
            ("ENV", "production"),
            ("ADMIN_TOKEN_SECRET", "short"),
            ("ADMIN_URL_KEY", "short"),
        ];
        assert!(config(&weak).is_err());
        let strong = [
            ("BACKEND_URL", "http://api:50100"),
            ("ENV", "production"),
            ("ADMIN_TOKEN_SECRET", "0123456789abcdef0123456789abcdef"),
            ("ADMIN_URL_KEY", "0123456789abcdef"),
        ];
        let ok = config(&strong).unwrap();
        assert!(ok.configured());
        assert_eq!(ok.cookie_name(), "__Host-reka_admin_token");
    }
}
