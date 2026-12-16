use super::*;
use serde_json::Value;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

// Signed with a disposable RSA key. Only the public key and test JWTs are stored.
fn fixtures() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/jwt.json")).unwrap()
}

async fn setup(provider: Provider) -> (JwtAuth, MockServer) {
    let (issuer, suffix) = match provider {
        Provider::CloudflareAccess => {
            ("https://team.cloudflareaccess.com", "/cdn-cgi/access/certs")
        }
        Provider::Keycloak => (
            "https://sso.example.org/realms/work",
            "/protocol/openid-connect/certs",
        ),
    };
    let mut auth = JwtAuth::new(
        provider,
        issuer.into(),
        match provider {
            Provider::Keycloak => "https://mcp.example.org/mcp",
            Provider::CloudflareAccess => "mcp",
        }
        .into(),
        "mcp.example.org".into(),
    )
    .unwrap();
    let server = MockServer::start().await;
    assert_eq!(auth.jwks_url, format!("{issuer}{suffix}"));
    auth.jwks_url = format!("{}{suffix}", server.uri());
    Mock::given(path(suffix))
        .respond_with(ResponseTemplate::new(200).set_body_json(&fixtures()["jwks"]))
        .expect(1)
        .mount(&server)
        .await;
    (auth, server)
}

#[tokio::test]
async fn verifies_signature_lifetime_issuer_audience_and_token_kind() {
    let (mut auth, _server) = setup(Provider::Keycloak).await;
    let tokens = fixtures();
    let valid = tokens["access"].as_str().unwrap();
    assert!(auth.verified_claims(valid).await.is_some());
    for name in ["expired", "future", "id_token", "cloudflare"] {
        assert!(
            auth.verified_claims(tokens[name].as_str().unwrap())
                .await
                .is_none(),
            "{name}"
        );
    }
    let (payload, signature) = valid.rsplit_once('.').unwrap();
    let tampered = format!(
        "{payload}.{}{}",
        if signature.starts_with('A') { 'B' } else { 'A' },
        &signature[1..]
    );
    assert!(auth.verified_claims(&tampered).await.is_none());
    assert!(auth.signing_key("unknown").await.is_none());
    auth.validation.set_issuer(&["https://other.example.org"]);
    assert!(auth.verified_claims(valid).await.is_none());
}

#[tokio::test]
async fn refreshes_on_key_rotation_and_fails_closed_after_expiry() {
    let (auth, server) = setup(Provider::Keycloak).await;
    let mut keys = fixtures()["jwks"].clone();
    keys["keys"][0]["kid"] = "previous".into();
    auth.cache.lock().await.keys = Some((
        Instant::now() + KEY_TTL,
        serde_json::from_value(keys).unwrap(),
    ));
    assert!(auth.signing_key("previous").await.is_some());
    assert!(auth.signing_key("test").await.is_some());
    assert!(auth.signing_key("previous").await.is_none());

    server.verify().await;
    server.reset().await;
    Mock::given(path("/protocol/openid-connect/certs"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&server)
        .await;
    {
        let mut cache = auth.cache.lock().await;
        cache.keys.as_mut().unwrap().0 = Instant::now();
        cache.last_attempt = None;
    }
    assert!(auth.signing_key("test").await.is_none());
    assert!(auth.signing_key("test").await.is_none());
}

#[tokio::test]
async fn keycloak_challenges_distinguish_bad_tokens_and_insufficient_scope() {
    let (mut auth, _server) = setup(Provider::Keycloak).await;
    auth.required_scope = Some("artifacthub:read".into());
    let app = auth.protect(Router::new().route("/mcp", get(|| async { "ok" })));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = Client::builder().no_proxy().build().unwrap();
    let metadata = client
        .get(format!("{base}{METADATA_PATH}"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(
        metadata["scopes_supported"],
        serde_json::json!(["artifacthub:read"])
    );
    let challenge = r#"Bearer resource_metadata="https://mcp.example.org/.well-known/oauth-protected-resource/mcp", scope="artifacthub:read""#;
    let request = || client.get(format!("{base}/mcp"));
    let missing = request().send().await.unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(missing.headers()[header::WWW_AUTHENTICATE], challenge);
    let tokens = fixtures();
    for (name, status, error) in [
        ("expired", StatusCode::UNAUTHORIZED, "invalid_token"),
        ("other_resource", StatusCode::UNAUTHORIZED, "invalid_token"),
        ("no_scope", StatusCode::FORBIDDEN, "insufficient_scope"),
        ("other_scope", StatusCode::FORBIDDEN, "insufficient_scope"),
    ] {
        let response = request()
            .bearer_auth(tokens[name].as_str().unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status, "{name}");
        assert_eq!(
            response.headers()[header::WWW_AUTHENTICATE],
            format!(r#"{challenge}, error="{error}""#)
        );
    }
    let valid = tokens["access"].as_str().unwrap();
    let duplicate = request()
        .bearer_auth(valid)
        .bearer_auth(valid)
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        duplicate.headers()[header::WWW_AUTHENTICATE],
        format!(r#"{challenge}, error="invalid_request""#)
    );
    assert_eq!(
        request().bearer_auth(valid).send().await.unwrap().status(),
        StatusCode::OK
    );
    task.abort();
}

#[tokio::test]
async fn jwt_routes_use_only_the_configured_provider_and_strip_credentials() {
    let tokens = fixtures();
    for provider in [Provider::Keycloak, Provider::CloudflareAccess] {
        let (auth, _server) = setup(provider).await;
        let app = auth.protect(Router::new().route(
            "/mcp",
            get(|headers: HeaderMap| async move {
                assert!(!headers.contains_key(header::AUTHORIZATION));
                assert!(!headers.contains_key(ACCESS_ASSERTION));
                "ok"
            }),
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::builder().no_proxy().build().unwrap();
        let request = || client.get(format!("{base}/mcp"));
        let challenge = request().send().await.unwrap();
        assert_eq!(challenge.status(), StatusCode::UNAUTHORIZED);
        let metadata = client
            .get(format!("{base}{METADATA_PATH}"))
            .send()
            .await
            .unwrap();
        let token = if provider == Provider::Keycloak {
            assert_eq!(
                challenge.headers()[header::WWW_AUTHENTICATE],
                r#"Bearer resource_metadata="https://mcp.example.org/.well-known/oauth-protected-resource/mcp""#
            );
            let json = metadata.json::<Value>().await.unwrap();
            assert_eq!(
                json["authorization_servers"][0],
                "https://sso.example.org/realms/work"
            );
            assert_eq!(json["resource"], "https://mcp.example.org/mcp");
            tokens["access"].as_str().unwrap()
        } else {
            assert_eq!(metadata.status(), StatusCode::NOT_FOUND);
            tokens["cloudflare"].as_str().unwrap()
        };
        let bearer = request().bearer_auth(token).send().await.unwrap();
        let assertion = request()
            .header(ACCESS_ASSERTION, token)
            .send()
            .await
            .unwrap();
        let (valid, wrong) = if provider == Provider::Keycloak {
            (bearer, assertion)
        } else {
            (assertion, bearer)
        };
        assert_eq!(valid.status(), StatusCode::OK);
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
        task.abort();
    }
}
