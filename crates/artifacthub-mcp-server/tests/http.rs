use std::io::{self, BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode, header};
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(10);
const PROTOCOL_VERSION: &str = "2026-07-28";

struct TestServer(Child);

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_server() -> (TestServer, String) {
    spawn_with_args(&[])
}

fn spawn_with_args(args: &[&str]) -> (TestServer, String) {
    spawn_http(args, None)
}

fn spawn_http(args: &[&str], token: Option<&str>) -> (TestServer, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_artifacthub-mcp"));
    command.env_remove("ARTIFACTHUB_MCP_TOKEN");
    if let Some(token) = token {
        command.env("ARTIFACTHUB_MCP_TOKEN", token);
    }
    let mut server = TestServer(
        command
            .args(["serve", "--host", "127.0.0.1", "--port", "0"])
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("failed to spawn artifacthub-mcp serve"),
    );
    let mut stderr = BufReader::new(server.0.stderr.take().unwrap());
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        stderr.read_line(&mut line).unwrap();
        let _ = sender.send(line);
        let _ = io::copy(&mut stderr, &mut io::stderr());
    });

    let line = receiver
        .recv_timeout(TIMEOUT)
        .expect("missing HTTP listening address on stderr");
    let port = line
        .trim_end()
        .strip_prefix("Listening on http://127.0.0.1:")
        .and_then(|address| address.strip_suffix("/mcp"))
        .and_then(|port| port.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .unwrap_or_else(|| panic!("unexpected first stderr line: {line:?}"));
    (server, format!("http://127.0.0.1:{port}"))
}

fn http_client() -> Client {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(TIMEOUT)
        .build()
        .unwrap()
}

fn mcp_request(client: &Client, base_url: &str, id: u64, method: &str) -> RequestBuilder {
    client
        .post(format!("{base_url}/mcp"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .header("Mcp-Method", method)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": {"_meta": {
                "io.modelcontextprotocol/protocolVersion": PROTOCOL_VERSION,
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": {"name": "http-test", "version": "1"}
            }}
        }))
}

async fn mcp_result(client: &Client, base_url: &str, id: u64, method: &str) -> Value {
    let response = mcp_request(client, base_url, id, method)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{method}");
    assert!(!response.headers().contains_key("Mcp-Session-Id"));
    let content_type = response.headers()[header::CONTENT_TYPE].to_str().unwrap();
    assert_eq!(content_type.split(';').next(), Some("application/json"));

    let mut body: Value = response.json().await.unwrap();
    assert_eq!(body["jsonrpc"], "2.0");
    assert_eq!(body["id"], id);
    assert!(body["result"].is_object(), "{method}: {body}");
    body["result"].take()
}

async fn discover_tools(client: &Client, base_url: &str, id: u64) {
    let server = mcp_result(client, base_url, id, "server/discover").await;
    assert!(server["capabilities"]["tools"].is_object(), "{server}");
    let result = mcp_result(client, base_url, id + 1, "tools/list").await;
    assert_eq!(result["resultType"], "complete");
    let tools = result["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool["name"] == "search_packages"));
    assert!(tools.iter().any(|tool| tool["name"] == "get_server_info"));
}

#[tokio::test]
async fn http_tool_filter_and_legacy_tool_call() {
    let (_server, base_url) = spawn_with_args(&["--tools", "get_server_info"]);
    let client = http_client();
    let result = mcp_result(&client, &base_url, 1, "tools/list").await;
    assert_eq!(result["tools"].as_array().unwrap().len(), 1);
    assert_eq!(result["tools"][0]["name"], "get_server_info");

    let response: Value = client
        .post(format!("{base_url}/mcp"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25")
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "get_server_info", "arguments": {}}
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        response["result"]["structuredContent"]["name"], "artifacthub-mcp",
        "{response}"
    );
}

#[test]
fn container_rejects_ambiguous_or_incomplete_authentication() {
    for (mode, token, expected) in [
        ("unknown", Some("secret"), "ARTIFACTHUB_MCP_AUTH_MODE"),
        ("jwt", Some("secret"), "ARTIFACTHUB_MCP_TOKEN"),
        ("jwt", None, "ARTIFACTHUB_MCP_JWT_PROVIDER"),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_artifacthub-mcp"));
        command
            .env_remove("ARTIFACTHUB_MCP_TOKEN")
            .env_remove("ARTIFACTHUB_MCP_JWT_PROVIDER")
            .env("ARTIFACTHUB_MCP_AUTH_MODE", mode)
            .env("PORT", "invalid");
        if let Some(value) = token {
            command.env("ARTIFACTHUB_MCP_TOKEN", value);
        }
        let output = command.arg("container").output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn container_rejects_invalid_or_unsupported_required_scopes() {
    for (mode, provider, scope) in [
        ("jwt", "keycloak", ""),
        ("jwt", "keycloak", "read write"),
        ("jwt", "keycloak", "read\""),
        ("jwt", "keycloak", "read\n"),
        ("jwt", "cloudflare-access", "read"),
        ("bearer", "keycloak", "read"),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_artifacthub-mcp"));
        command
            .env_remove("ARTIFACTHUB_MCP_TOKEN")
            .env("ARTIFACTHUB_MCP_AUTH_MODE", mode)
            .env("ARTIFACTHUB_MCP_JWT_PROVIDER", provider)
            .env("ARTIFACTHUB_MCP_JWT_ISSUER", "https://sso.example.org")
            .env(
                "ARTIFACTHUB_MCP_JWT_AUDIENCE",
                "https://mcp.example.org/mcp",
            )
            .env("ARTIFACTHUB_MCP_HOST", "mcp.example.org")
            .env("ARTIFACTHUB_MCP_REQUIRED_SCOPE", scope)
            .env("PORT", "invalid");
        if mode == "bearer" {
            command.env("ARTIFACTHUB_MCP_TOKEN", "example");
        }
        let output = command.arg("container").output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("ARTIFACTHUB_MCP_REQUIRED_SCOPE"));
    }
}

#[test]
fn container_requires_a_valid_secret_before_binding() {
    for token in [None, Some(""), Some("not a token"), Some("abc=def")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_artifacthub-mcp"));
        command
            .env_remove("ARTIFACTHUB_MCP_TOKEN")
            .env_remove("ARTIFACTHUB_MCP_REQUIRED_SCOPE")
            .env_remove("ARTIFACTHUB_MCP_AUTH_MODE")
            .env("PORT", "invalid");
        if let Some(value) = token {
            command.env("ARTIFACTHUB_MCP_TOKEN", value);
        }
        let output = command.arg("container").output().unwrap();
        assert!(!output.status.success());
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("ARTIFACTHUB_MCP_TOKEN"));
        if let Some(value) = token.filter(|s| !s.is_empty()) {
            assert!(!message.contains(value));
        }
    }
}

#[tokio::test]
async fn bearer_authentication_applies_to_every_mcp_request() {
    let (_server, base) = spawn_http(&[], Some("example-token.1+/=="));
    let client = http_client();
    let request = || mcp_request(&client, &base, 1, "server/discover");
    let valid = "bEaReR  example-token.1+/==";
    let response = request()
        .header(header::AUTHORIZATION, valid)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    for req in [
        request(),
        client.get(format!("{base}/mcp")),
        client.delete(format!("{base}/mcp")),
    ] {
        let response = req.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
    }
    let wrong = request().bearer_auth("wrong").send().await.unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        wrong.headers()[header::WWW_AUTHENTICATE],
        r#"Bearer error="invalid_token""#
    );
    for req in [
        request()
            .header(header::AUTHORIZATION, valid)
            .header(header::AUTHORIZATION, valid),
        request().query(&[("access_token", "example-token.1+/==")]),
    ] {
        let response = req.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response.headers()[header::WWW_AUTHENTICATE],
            r#"Bearer error="invalid_request""#
        );
    }
}

#[tokio::test]
async fn http_health() {
    let (_server, base_url) = spawn_server();
    let response = http_client()
        .get(format!("{base_url}/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn independent_http_clients_discover_tools_concurrently() {
    let (_server, base_url) = spawn_server();
    let first = http_client();
    let second = http_client();
    tokio::join!(
        discover_tools(&first, &base_url, 1),
        discover_tools(&second, &base_url, 3),
    );
}

#[tokio::test]
async fn http_client_can_reconnect_without_a_session() {
    let (_server, base_url) = spawn_server();
    let first = http_client();
    discover_tools(&first, &base_url, 1).await;
    drop(first);

    let reconnected = http_client();
    let result = mcp_result(&reconnected, &base_url, 1, "tools/list").await;
    assert_eq!(result["resultType"], "complete");
    assert!(!result["tools"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn http_rejects_untrusted_host_and_origin() {
    let (_server, base_url) = spawn_server();
    let client = http_client();
    for (header, value) in [
        (header::HOST, "untrusted.invalid"),
        (header::ORIGIN, "https://untrusted.invalid"),
    ] {
        let response = mcp_request(&client, &base_url, 1, "server/discover")
            .header(&header, value)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{header}: {value}"
        );
    }
    discover_tools(&client, &base_url, 1).await;
}
