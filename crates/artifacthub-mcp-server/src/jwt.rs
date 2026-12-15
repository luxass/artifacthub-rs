use std::{
    env, io,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{JwkSet, KeyAlgorithm, PublicKeyUse},
};
use reqwest::{Client, Url};
use serde::Deserialize;
use tokio::sync::Mutex;

#[cfg(test)]
mod tests;

const ACCESS_ASSERTION: &str = "cf-access-jwt-assertion";
const METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";
const KEY_TTL: Duration = Duration::from_secs(600);
const REFRESH_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Keycloak,
    CloudflareAccess,
}

#[derive(Default)]
struct SigningKeys {
    keys: Option<(Instant, JwkSet)>,
    last_attempt: Option<Instant>,
}

pub struct JwtAuth {
    provider: Provider,
    issuer: String,
    origin: String,
    validation: Validation,
    jwks_url: String,
    client: Client,
    cache: Mutex<SigningKeys>,
}

#[derive(Deserialize)]
struct Claims {
    #[serde(rename = "typ")]
    token_type: Option<String>,
    #[serde(rename = "type")]
    assertion_type: Option<String>,
}

fn required(name: &str) -> io::Result<String> {
    env::var(name)
        .ok()
        .filter(|value| !value.is_empty() && value.trim() == value)
        .ok_or_else(|| io::Error::other(format!("JWT mode requires {name}")))
}

impl JwtAuth {
    pub fn from_env() -> io::Result<Self> {
        let provider = match required("ARTIFACTHUB_MCP_JWT_PROVIDER")?.as_str() {
            "keycloak" => Provider::Keycloak,
            "cloudflare-access" => Provider::CloudflareAccess,
            _ => {
                return Err(io::Error::other(
                    "ARTIFACTHUB_MCP_JWT_PROVIDER must be keycloak or cloudflare-access",
                ));
            }
        };
        Self::new(
            provider,
            required("ARTIFACTHUB_MCP_JWT_ISSUER")?,
            required("ARTIFACTHUB_MCP_JWT_AUDIENCE")?,
            required("ARTIFACTHUB_MCP_HOST")?,
        )
    }

    fn new(provider: Provider, issuer: String, audience: String, host: String) -> io::Result<Self> {
        let invalid = || {
            io::Error::other(
                "ARTIFACTHUB_MCP_JWT_ISSUER must be an HTTPS issuer URL without credentials, query, fragment or trailing slash",
            )
        };
        let url = Url::parse(&issuer).map_err(|_| invalid())?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || issuer.ends_with('/')
            || (provider == Provider::CloudflareAccess && url.path() != "/")
        {
            return Err(invalid());
        }
        // Never follow a key URL supplied by an incoming token.
        let jwks_url = match provider {
            Provider::Keycloak => format!("{issuer}/protocol/openid-connect/certs"),
            Provider::CloudflareAccess => format!("{issuer}/cdn-cgi/access/certs"),
        };
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_required_spec_claims(&["iss", "aud", "exp"]);
        validation.set_issuer(&[&issuer]);
        validation.set_audience(&[audience]);
        validation.validate_nbf = true;
        validation.leeway = 0;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(io::Error::other)?;
        Ok(Self {
            provider,
            issuer,
            origin: format!("https://{host}"),
            validation,
            jwks_url,
            client,
            cache: Mutex::default(),
        })
    }

    pub fn protect(self, app: Router) -> Router {
        let auth = Arc::new(self);
        let app = app.route_layer(middleware::from_fn_with_state(auth.clone(), authorize));
        if auth.provider == Provider::CloudflareAccess {
            // Access serves OAuth discovery itself. The origin only validates its assertion.
            return app;
        }
        let metadata = serde_json::json!({
            "resource": format!("{}/mcp", auth.origin),
            "authorization_servers": [&auth.issuer],
            "bearer_methods_supported": ["header"],
        })
        .to_string();
        app.route(
            METADATA_PATH,
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], metadata) }),
        )
    }

    fn credential<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        match self.provider {
            Provider::CloudflareAccess => headers.get(ACCESS_ASSERTION)?.to_str().ok(),
            Provider::Keycloak => {
                let (scheme, token) = headers
                    .get(header::AUTHORIZATION)?
                    .to_str()
                    .ok()?
                    .split_once(' ')?;
                scheme
                    .eq_ignore_ascii_case("Bearer")
                    .then(|| token.trim_start_matches(' '))
            }
        }
    }

    async fn signing_key(&self, kid: &str) -> Option<DecodingKey> {
        // Serialize refreshes and rate-limit misses, including failed fetches and unknown kids.
        let mut cache = self.cache.lock().await;
        let fresh = cache.keys.as_ref().filter(|(at, _)| at.elapsed() < KEY_TTL);
        if fresh.is_none_or(|(_, keys)| keys.find(kid).is_none()) {
            if cache
                .last_attempt
                .is_some_and(|at| at.elapsed() < REFRESH_INTERVAL)
            {
                return None;
            }
            cache.last_attempt = Some(Instant::now());
            let keys = self
                .client
                .get(&self.jwks_url)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .json::<JwkSet>()
                .await
                .ok()?;
            cache.keys = Some((Instant::now(), keys));
        }
        let key = cache.keys.as_ref()?.1.find(kid)?;
        if !matches!(
            key.common.public_key_use,
            None | Some(PublicKeyUse::Signature)
        ) || !matches!(key.common.key_algorithm, None | Some(KeyAlgorithm::RS256))
        {
            return None;
        }
        DecodingKey::from_jwk(key).ok()
    }

    async fn accepts(&self, token: &str) -> bool {
        let Ok(header) = decode_header(token) else {
            return false;
        };
        if header.alg != Algorithm::RS256 {
            return false;
        }
        let Some(kid) = header.kid.filter(|kid| !kid.is_empty()) else {
            return false;
        };
        let Some(key) = self.signing_key(&kid).await else {
            return false;
        };
        let Ok(data) = decode::<Claims>(token, &key, &self.validation) else {
            return false;
        };
        match self.provider {
            Provider::Keycloak => data.claims.token_type.as_deref() == Some("Bearer"),
            Provider::CloudflareAccess => data.claims.assertion_type.as_deref() == Some("app"),
        }
    }
}

async fn authorize(State(auth): State<Arc<JwtAuth>>, mut request: Request, next: Next) -> Response {
    let headers = request.headers();
    if request.uri().query().is_some()
        || headers.get_all(header::AUTHORIZATION).iter().count() > 1
        || headers.get_all(ACCESS_ASSERTION).iter().count() > 1
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let accepted = match auth.credential(headers) {
        Some(token) => auth.accepts(token).await,
        None => false,
    };
    if !accepted {
        if auth.provider == Provider::Keycloak {
            let challenge = format!(
                r#"Bearer resource_metadata="{}{METADATA_PATH}""#,
                auth.origin
            );
            return (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, challenge)],
            )
                .into_response();
        }
        return StatusCode::UNAUTHORIZED.into_response();
    }
    request.headers_mut().remove(header::AUTHORIZATION);
    request.headers_mut().remove(ACCESS_ASSERTION);
    next.run(request).await
}
