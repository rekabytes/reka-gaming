//! Settings from the environment. Only `DATABASE_URL` is required; without
//! `REKA_AUTH_ISSUER` and `REKA_AUTH_CLIENT_ID` the server runs with sign-in
//! turned off and `GET /v1/auth` says so.

use openidconnect::{ClientId, IssuerUrl};

#[derive(Clone, Debug)]
pub struct Login {
    pub issuer: IssuerUrl,
    pub client_id: ClientId,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub login: Option<Login>,
    /// `REKA_ACTIVATION_REQUIRED=true` locks the app until the account
    /// redeems a key. Off by default, so turning it on is a choice.
    pub activation_required: bool,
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
        Ok(Self {
            database_url,
            bind_addr,
            login,
            activation_required,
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
