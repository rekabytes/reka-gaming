//! Talking to the issuer: Authorization Code + PKCE (S256) against a loopback
//! callback, ID token checks (JWKS, issuer, audience, nonce, at_hash) and the
//! userinfo read. Split out of `auth.rs` per issue #12; the Reka-side device
//! sessions live in `sessions.rs`.
//!
//! The app starts the flow in the system browser with a loopback callback on
//! `http://127.0.0.1:{port}/oauth/callback`, checks `state` itself, then posts
//! the code, verifier and nonce to `POST /v1/auth/session` (see
//! `sessions::exchange`).

use crate::config::Login;
use crate::error::ApiError;
use openidconnect::core::{CoreClient, CoreProviderMetadata, CoreUserInfoClaims};
use openidconnect::{
    AccessTokenHash, AuthorizationCode, EndpointMaybeSet, EndpointNotSet, EndpointSet, Nonce,
    OAuth2TokenResponse, PkceCodeVerifier, RedirectUrl, TokenResponse,
};
use reka_db::account::SessionRequest;
use std::time::Duration;

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// Only a native loopback callback, exactly as the app registered it.
pub fn loopback(uri: &str) -> Result<RedirectUrl, ApiError> {
    let invalid = || ApiError::invalid("Use an HTTP loopback callback on /oauth/callback.");
    let url = reqwest::Url::parse(uri).map_err(|_| invalid())?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
        || !matches!(url.port(), Some(port) if port != 0)
        || url.path() != "/oauth/callback"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || uri != url.as_str()
    {
        return Err(invalid());
    }
    RedirectUrl::new(uri.to_owned()).map_err(|_| invalid())
}

async fn oidc_client(
    login: &Login,
    callback: RedirectUrl,
) -> Result<(Client, reqwest::Client), ApiError> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| ApiError::auth_unavailable())?;
    let metadata = CoreProviderMetadata::discover_async(login.issuer.clone(), &http)
        .await
        .map_err(|_| ApiError::auth_unavailable())?;
    // Every endpoint the issuer advertises must be on the issuer's own origin.
    let origin = login.issuer.url().origin();
    if metadata.authorization_endpoint().url().origin() != origin
        || metadata.jwks_uri().url().origin() != origin
        || !metadata
            .token_endpoint()
            .is_some_and(|url| url.url().origin() == origin)
        || !metadata
            .userinfo_endpoint()
            .is_some_and(|url| url.url().origin() == origin)
    {
        return Err(ApiError::auth_unavailable());
    }
    let client = CoreClient::from_provider_metadata(metadata, login.client_id.clone(), None)
        .set_redirect_uri(callback);
    Ok((client, http))
}

/// What we keep from the issuer about a user.
pub struct Profile {
    pub issuer: String,
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
    pub picture: Option<String>,
}

fn failed<E>(_: E) -> ApiError {
    ApiError::sign_in_failed()
}

pub(crate) async fn redeem(login: &Login, request: &SessionRequest) -> Result<Profile, ApiError> {
    let (client, http) = oidc_client(login, loopback(&request.redirect_uri)?).await?;
    let tokens = client
        .exchange_code(AuthorizationCode::new(request.code.clone()))
        .map_err(|_| ApiError::auth_unavailable())?
        .set_pkce_verifier(PkceCodeVerifier::new(request.code_verifier.clone()))
        .request_async(&http)
        .await
        .map_err(failed)?;
    let token = tokens.id_token().ok_or_else(ApiError::sign_in_failed)?;
    let verifier = client.id_token_verifier();
    let claims = token
        .claims(&verifier, &Nonce::new(request.nonce.clone()))
        .map_err(failed)?;
    if let Some(expected) = claims.access_token_hash() {
        let algorithm = token.signing_alg().map_err(failed)?;
        let key = token.signing_key(&verifier).map_err(failed)?;
        let actual =
            AccessTokenHash::from_token(tokens.access_token(), algorithm, key).map_err(failed)?;
        if actual != *expected {
            return Err(ApiError::sign_in_failed());
        }
    }
    let user: CoreUserInfoClaims = client
        .user_info(
            tokens.access_token().to_owned(),
            Some(claims.subject().clone()),
        )
        .map_err(|_| ApiError::auth_unavailable())?
        .request_async(&http)
        .await
        .map_err(failed)?;
    let subject = claims.subject().as_str();
    if user.subject().as_str() != subject || subject.is_empty() || subject.len() > 255 {
        return Err(ApiError::sign_in_failed());
    }
    let picture = user
        .picture()
        .and_then(|v| v.get(None))
        .map(|v| v.as_str())
        .filter(|v| {
            v.len() <= 2048
                && reqwest::Url::parse(v)
                    .is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some())
        });
    let email = user
        .email()
        .map(|v| v.as_str())
        .filter(|v| v.len() <= 320)
        .map(str::to_owned);
    Ok(Profile {
        issuer: login.issuer.as_str().to_owned(),
        subject: subject.to_owned(),
        name: user
            .name()
            .and_then(|v| v.get(None))
            .map(|v| v.as_str())
            .filter(|v| v.len() <= 256)
            .map(str::to_owned),
        email_verified: user.email_verified().unwrap_or(false) && email.is_some(),
        email,
        picture: picture.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_native_loopback_callbacks_are_accepted() {
        assert!(loopback("http://127.0.0.1:50102/oauth/callback").is_ok());
        assert!(loopback("http://[::1]:50102/oauth/callback").is_ok());
        for bad in [
            "https://example.com:50102/oauth/callback",
            "http://localhost:50102/oauth/callback",
            "http://127.0.0.1:50102/oauth/callback?next=1",
            "http://127.0.0.1:50102/other",
            "http://127.0.0.1/oauth/callback",
            "http://user@127.0.0.1:50102/oauth/callback",
        ] {
            assert!(loopback(bad).is_err(), "{bad}");
        }
    }
}
