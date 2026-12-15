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
    required_scope: Option<String>,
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
    scope: Option<String>,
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
        let mut auth = Self::new(
            provider,
            required("ARTIFACTHUB_MCP_JWT_ISSUER")?,
            required("ARTIFACTHUB_MCP_JWT_AUDIENCE")?,
            required("ARTIFACTHUB_MCP_HOST")?,
        )?;
        if env::var_os("ARTIFACTHUB_MCP_REQUIRED_SCOPE").is_some() {
            let scope = required("ARTIFACTHUB_MCP_REQUIRED_SCOPE")?;
            // RFC 6749 scope-token: visible ASCII except double quote and backslash.
            if provider != Provider::Keycloak
                || !scope
                    .bytes()
                    .all(|b| matches!(b, 0x21 | 0x23..=0x5b | 0x5d..=0x7e))
            {
                return Err(io::Error::other(
                    "ARTIFACTHUB_MCP_REQUIRED_SCOPE requires a single OAuth scope and the keycloak provider",
                ));
            }
            auth.required_scope = Some(scope);
        }
        Ok(auth)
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
            required_scope: None,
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
        let mut metadata = serde_json::json!({
            "resource": format!("{}/mcp", auth.origin),
            "authorization_servers": [&auth.issuer],
            "bearer_methods_supported": ["header"],
        });
        if let Some(scope) = &auth.required_scope {
            metadata["scopes_supported"] = serde_json::json!([scope]);
        }
        let metadata = metadata.to_string();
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
        let fresh = cache
            .keys
            .as_ref()
            .filter(|(expires, _)| Instant::now() < *expires);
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
            cache.keys = Some((Instant::now() + KEY_TTL, keys));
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

    async fn verified_claims(&self, token: &str) -> Option<Claims> {
        let header = decode_header(token).ok()?;
        if header.alg != Algorithm::RS256 {
            return None;
        }
        let kid = header.kid.filter(|kid| !kid.is_empty())?;
        let key = self.signing_key(&kid).await?;
        let claims = decode::<Claims>(token, &key, &self.validation).ok()?.claims;
        let valid_type = match self.provider {
            Provider::Keycloak => claims.token_type.as_deref() == Some("Bearer"),
            Provider::CloudflareAccess => claims.assertion_type.as_deref() == Some("app"),
        };
        valid_type.then_some(claims)
    }

    fn challenge(&self, status: StatusCode, error: Option<&str>) -> Response {
        if self.provider == Provider::CloudflareAccess {
            // Access owns the client-facing challenge, not the origin.
            return status.into_response();
        }
        let mut value = format!(
            r#"Bearer resource_metadata="{}{METADATA_PATH}""#,
            self.origin
        );
        if let Some(scope) = &self.required_scope {
            value.push_str(&format!(r#", scope="{scope}""#));
        }
        if let Some(error) = error {
            value.push_str(&format!(r#", error="{error}""#));
        }
        (status, [(header::WWW_AUTHENTICATE, value)]).into_response()
    }
}

async fn authorize(State(auth): State<Arc<JwtAuth>>, mut request: Request, next: Next) -> Response {
    let headers = request.headers();
    if request.uri().query().is_some()
        || headers.get_all(header::AUTHORIZATION).iter().count() > 1
        || headers.get_all(ACCESS_ASSERTION).iter().count() > 1
    {
        return auth.challenge(StatusCode::BAD_REQUEST, Some("invalid_request"));
    }
    let Some(token) = auth.credential(headers) else {
        return auth.challenge(StatusCode::UNAUTHORIZED, None);
    };
    let Some(claims) = auth.verified_claims(token).await else {
        return auth.challenge(StatusCode::UNAUTHORIZED, Some("invalid_token"));
    };
    if let Some(required) = &auth.required_scope
        && !claims
            .scope
            .as_deref()
            .is_some_and(|scope| scope.split(' ').any(|s| s == required))
    {
        return auth.challenge(StatusCode::FORBIDDEN, Some("insufficient_scope"));
    }
    request.headers_mut().remove(header::AUTHORIZATION);
    request.headers_mut().remove(ACCESS_ASSERTION);
    next.run(request).await
}
