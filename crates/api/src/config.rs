//! Settings from the environment. Only `DATABASE_URL` is required; without
//! `REKA_AUTH_ISSUER` and `REKA_AUTH_CLIENT_ID` the server runs with sign-in
//! turned off and `GET /v1/auth` says so.

use openidconnect::{ClientId, IssuerUrl};

#[derive(Clone, Debug)]
pub struct Login {
    pub issuer: IssuerUrl,
    pub client_id: ClientId,
}

/// The admin console's credentials. Present only when all four ADMIN_*
/// settings are set with valid lengths; otherwise every admin route is 404.
#[derive(Clone)]
pub struct AdminCredentials {
    pub username: String,
    pub password: String,
    pub token_secret: String,
    pub url_key: String,
}

impl std::fmt::Debug for AdminCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AdminCredentials { .. }")
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub login: Option<Login>,
    /// `REKA_ACTIVATION_REQUIRED=true` locks the app until the account
    /// redeems a key. Off by default, so turning it on is a choice.
    pub activation_required: bool,
    /// `ENV=production` enforces strong admin values. Default development.
    pub production: bool,
    pub admin: Option<AdminCredentials>,
    /// `ADMIN_BIND_ADDR`: a second, internal listener for `/admin/v1`. When
    /// set, the public listener on BIND_ADDR has no admin routes at all, so the
    /// admin API is reachable only from where reka-admin runs. Required in
    /// production when the admin is on.
    pub admin_bind_addr: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let database_url = value("DATABASE_URL")
            .ok_or("DATABASE_URL is not set. Point it at the Postgres database.")?;
        let bind_addr = value("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:50100".into());
        let login = match (value("REKA_AUTH_ISSUER"), value("REKA_AUTH_CLIENT_ID")) {
            (Some(issuer), Some(client)) => Some(Login {
                issuer: IssuerUrl::new(issuer)
                    .map_err(|_| "REKA_AUTH_ISSUER is not a valid URL.".to_string())?,
                client_id: ClientId::new(client),
            }),
            (None, None) => None,
            _ => {
                return Err("Set both REKA_AUTH_ISSUER and REKA_AUTH_CLIENT_ID, or neither.".into())
            }
        };
        let activation_required = match value("REKA_ACTIVATION_REQUIRED").as_deref() {
            None | Some("false") | Some("0") => false,
            Some("true") | Some("1") => true,
            Some(_) => return Err("REKA_ACTIVATION_REQUIRED must be true or false.".into()),
        };
        if activation_required && login.is_none() {
            return Err("REKA_ACTIVATION_REQUIRED needs REKA_AUTH_ISSUER and REKA_AUTH_CLIENT_ID, because a key belongs to an account.".into());
        }
        let production = match value("ENV").as_deref() {
            None | Some("development") => false,
            Some("production") => true,
            Some(_) => return Err("ENV must be development or production.".into()),
        };
        // Admin values are used as typed: a password may start with a space.
        let raw = |key: &str| get(key).unwrap_or_default();
        let (username, password, token_secret, url_key) = (
            raw("ADMIN_USERNAME"),
            raw("ADMIN_PASSWORD"),
            raw("ADMIN_TOKEN_SECRET"),
            raw("ADMIN_URL_KEY"),
        );
        let minimums = [
            (&username, 1),
            (&password, if production { 8 } else { 1 }),
            (&token_secret, if production { 32 } else { 1 }),
            (&url_key, if production { 16 } else { 1 }),
        ];
        let configured = minimums.iter().all(|(v, min)| v.len() >= *min);
        if !configured && minimums.iter().any(|(v, _)| !v.is_empty()) {
            eprintln!(
                "Admin console disabled: set all four ADMIN_* settings with valid lengths \
                 (production: password 8+, token secret 32+, URL key 16+)."
            );
        }
        let admin = configured.then_some(AdminCredentials {
            username,
            password,
            token_secret,
            url_key,
        });
        let admin_bind_addr = value("ADMIN_BIND_ADDR");
        if production && admin.is_some() && admin_bind_addr.is_none() {
            return Err(
                "ENV=production with the admin on needs ADMIN_BIND_ADDR, an internal address \
                        such as 0.0.0.0:50110 that is not published, so the admin API is not on \
                        the public API address."
                    .into(),
            );
        }
        if admin_bind_addr.as_deref() == Some(bind_addr.as_str()) {
            return Err("ADMIN_BIND_ADDR must differ from BIND_ADDR.".into());
        }
        Ok(Self {
            database_url,
            bind_addr,
            login,
            activation_required,
            production,
            admin,
            admin_bind_addr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(pairs: &[(&str, &str)]) -> Result<Config, String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|key| map.get(key).cloned())
    }

    #[test]
    fn the_database_is_required_and_sign_in_is_optional() {
        assert!(config(&[]).is_err());
        let plain = config(&[("DATABASE_URL", "postgres://x")]).unwrap();
        assert!(plain.login.is_none());
        assert_eq!(plain.bind_addr, "0.0.0.0:50100");
    }

    #[test]
    fn half_a_login_config_is_an_error() {
        assert!(config(&[
            ("DATABASE_URL", "x"),
            ("REKA_AUTH_CLIENT_ID", "reka-gaming")
        ])
        .is_err());
        let full = config(&[
            ("DATABASE_URL", "x"),
            ("REKA_AUTH_ISSUER", "https://auth.reka-bytes.my/api/auth"),
            ("REKA_AUTH_CLIENT_ID", "reka-gaming"),
        ])
        .unwrap();
        assert_eq!(full.login.unwrap().client_id.as_str(), "reka-gaming");
        assert!(!full.activation_required);
    }

    #[test]
    fn admin_needs_all_four_values_and_strong_ones_in_production() {
        let base = [("DATABASE_URL", "x")];
        assert!(config(&base).unwrap().admin.is_none());
        let partial = [("DATABASE_URL", "x"), ("ADMIN_USERNAME", "root")];
        assert!(config(&partial).unwrap().admin.is_none());
        let weak = [
            ("DATABASE_URL", "x"),
            ("ENV", "production"),
            ("ADMIN_USERNAME", "root"),
            ("ADMIN_PASSWORD", "short"),
            ("ADMIN_TOKEN_SECRET", "s"),
            ("ADMIN_URL_KEY", "k"),
        ];
        assert!(config(&weak).unwrap().admin.is_none());
        let strong = [
            ("DATABASE_URL", "x"),
            ("ENV", "production"),
            ("ADMIN_USERNAME", "root"),
            ("ADMIN_PASSWORD", "long enough"),
            ("ADMIN_TOKEN_SECRET", "0123456789abcdef0123456789abcdef"),
            ("ADMIN_URL_KEY", "0123456789abcdef"),
            ("ADMIN_BIND_ADDR", "0.0.0.0:50110"),
        ];
        let admin = config(&strong).unwrap().admin.unwrap();
        assert_eq!(admin.username, "root");
        assert_eq!(format!("{admin:?}"), "AdminCredentials { .. }");
        assert!(config(&[("DATABASE_URL", "x"), ("ENV", "staging")]).is_err());
        // Production refuses to put the admin API on the public listener.
        let public_admin: Vec<_> = strong
            .iter()
            .filter(|(k, _)| *k != "ADMIN_BIND_ADDR")
            .copied()
            .collect();
        assert!(config(&public_admin)
            .unwrap_err()
            .contains("ADMIN_BIND_ADDR"));
        let same: Vec<_> = strong
            .iter()
            .map(|(k, v)| {
                if *k == "ADMIN_BIND_ADDR" {
                    (*k, "0.0.0.0:50100")
                } else {
                    (*k, *v)
                }
            })
            .collect();
        assert!(config(&same).is_err());
    }

    #[test]
    fn activation_needs_sign_in_and_a_clear_value() {
        assert!(config(&[("DATABASE_URL", "x"), ("REKA_ACTIVATION_REQUIRED", "true")]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("REKA_ACTIVATION_REQUIRED", "yes")]).is_err());
        let on = config(&[
            ("DATABASE_URL", "x"),
            ("REKA_AUTH_ISSUER", "https://auth.reka-bytes.my/api/auth"),
            ("REKA_AUTH_CLIENT_ID", "reka-gaming"),
            ("REKA_ACTIVATION_REQUIRED", "true"),
        ])
        .unwrap();
        assert!(on.activation_required);
    }
}
