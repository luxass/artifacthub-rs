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
    let mut server = TestServer(
        Command::new(env!("CARGO_BIN_EXE_artifacthub-mcp"))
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
