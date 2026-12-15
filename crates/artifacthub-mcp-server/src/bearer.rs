use std::{env, io, sync::Arc};

use axum::{
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use subtle::ConstantTimeEq;

#[derive(Clone)]
pub struct BearerToken(Arc<str>);

impl BearerToken {
    pub fn from_env() -> io::Result<Option<Self>> {
        match env::var("ARTIFACTHUB_MCP_TOKEN") {
            Err(env::VarError::NotPresent) => Ok(None),
            Ok(value) if valid_token(&value) => Ok(Some(Self(value.into()))),
            _ => Err(io::Error::other(
                "ARTIFACTHUB_MCP_TOKEN must be a nonempty RFC 6750 bearer token",
            )),
        }
    }
}

// RFC 6750 section 2.1: one or more b64token characters, then optional padding.
fn valid_token(value: &str) -> bool {
    let body = value.trim_end_matches('=');
    !body.is_empty()
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/".contains(&b))
}

fn challenge(status: StatusCode, value: &'static str) -> Response {
    (status, [(header::WWW_AUTHENTICATE, value)]).into_response()
}

pub async fn authorize(
    State(token): State<BearerToken>,
    mut request: Request,
    next: Next,
) -> Response {
    let headers = request.headers();
    // This endpoint has no query parameters. Never accept credentials in URLs.
    if request.uri().query().is_some() || headers.get_all(header::AUTHORIZATION).iter().count() > 1
    {
        return challenge(StatusCode::BAD_REQUEST, r#"Bearer error="invalid_request""#);
    }
    let Some((_, value)) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"))
    else {
        return challenge(StatusCode::UNAUTHORIZED, "Bearer");
    };
    let value = value.trim_start_matches(' ');
    if !valid_token(value) || !bool::from(token.0.as_bytes().ct_eq(value.as_bytes())) {
        return challenge(StatusCode::UNAUTHORIZED, r#"Bearer error="invalid_token""#);
    }
    request.headers_mut().remove(header::AUTHORIZATION);
    next.run(request).await
}
