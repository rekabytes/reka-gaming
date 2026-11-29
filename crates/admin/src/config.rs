//! reka-admin settings. ADMIN_TOKEN_SECRET and ADMIN_URL_KEY must match
//! reka-api exactly. The username and password live only on reka-api.

use std::path::PathBuf;

#[derive(Clone)]
pub struct Config {
    /// reka-api's origin, such as `http://api:50100`.
    pub backend: String,
    pub token_secret: String,
    pub url_key: String,
    /// SELLER_URL_KEY: the key in the seller link, `/seller/login?key=...`.
    /// Empty turns the seller page off (404). Give sellers this link, never
    /// the admin one.
    pub seller_url_key: String,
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
        let seller_url_key = value("SELLER_URL_KEY");
        if production && !seller_url_key.is_empty() && seller_url_key.len() < 16 {
            return Err("Production SELLER_URL_KEY needs 16+ characters, or leave it empty to turn the seller page off.".into());
        }
        if !seller_url_key.is_empty() && seller_url_key == url_key {
            return Err("SELLER_URL_KEY must differ from ADMIN_URL_KEY, so a seller link never opens the admin login.".into());
        }
        Ok(Self {
            backend: url.as_str().trim_end_matches('/').to_owned(),
            token_secret,
            url_key,
            seller_url_key,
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

    /// The seller page is on: the admin is configured and SELLER_URL_KEY set.
    pub fn sellers_on(&self) -> bool {
        self.configured() && !self.seller_url_key.is_empty()
    }

    pub fn seller_cookie_name(&self) -> &'static str {
        if self.production {
            "__Host-reka_seller_token"
        } else {
            "reka_seller_token"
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
        assert!(!ok.sellers_on());
    }

    #[test]
    fn the_seller_link_has_its_own_strong_key() {
        let base = [
            ("BACKEND_URL", "http://api:50100"),
            ("ENV", "production"),
            ("ADMIN_TOKEN_SECRET", "0123456789abcdef0123456789abcdef"),
            ("ADMIN_URL_KEY", "0123456789abcdef"),
        ];
        let with = |key: &'static str| {
            let mut pairs = base.to_vec();
            pairs.push(("SELLER_URL_KEY", key));
            config(&pairs)
        };
        assert!(with("short").is_err());
        assert!(with("0123456789abcdef").is_err(), "same as the admin key");
        let ok = with("fedcba9876543210").unwrap();
        assert!(ok.sellers_on());
        assert_eq!(ok.seller_cookie_name(), "__Host-reka_seller_token");
    }
}
