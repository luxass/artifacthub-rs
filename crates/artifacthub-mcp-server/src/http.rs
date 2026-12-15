use std::{
    env, io,
    net::{Ipv4Addr, SocketAddr},
};

use axum::{Router, middleware, routing::get};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio::{net::TcpListener, signal};

use crate::{
    bearer::{self, BearerToken},
    jwt::JwtAuth,
    tools::ArtifactHubServer,
};

pub enum Listener {
    Local(SocketAddr),
    Container,
}

fn container_config() -> io::Result<(SocketAddr, StreamableHttpServerConfig)> {
    let port = match env::var("PORT") {
        Err(env::VarError::NotPresent) => 8787,
        value => value
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|p| *p != 0)
            .ok_or_else(|| io::Error::other("PORT must be between 1 and 65535"))?,
    };
    let config = StreamableHttpServerConfig::default();
    let config = match env::var("ARTIFACTHUB_MCP_HOST") {
        Err(env::VarError::NotPresent) => config.enforce_origin_validation(),
        Ok(host)
            if !host.is_empty()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') =>
        {
            config
                .with_allowed_origins([format!("https://{host}:443")])
                .with_allowed_hosts([host])
        }
        _ => {
            return Err(io::Error::other(
                "ARTIFACTHUB_MCP_HOST must be a hostname without a scheme, port or path",
            ));
        }
    };
    Ok(((Ipv4Addr::UNSPECIFIED, port).into(), config))
}

pub async fn serve(server: ArtifactHubServer, mode: Listener) -> io::Result<()> {
    let token = BearerToken::from_env()?;
    let mut jwt = None;
    let (listener, config) = match mode {
        Listener::Container => {
            match env::var("ARTIFACTHUB_MCP_AUTH_MODE").as_deref() {
                Ok("bearer") | Err(env::VarError::NotPresent) => {
                    if env::var_os("ARTIFACTHUB_MCP_REQUIRED_SCOPE").is_some() {
                        return Err(io::Error::other(
                            "ARTIFACTHUB_MCP_REQUIRED_SCOPE requires Keycloak JWT mode",
                        ));
                    }
                    if token.is_none() {
                        return Err(io::Error::other(
                            "container mode requires ARTIFACTHUB_MCP_TOKEN in bearer mode",
                        ));
                    }
                }
                Ok("jwt") => {
                    if token.is_some() {
                        return Err(io::Error::other("unset ARTIFACTHUB_MCP_TOKEN in JWT mode"));
                    }
                    jwt = Some(JwtAuth::from_env()?);
                }
                _ => {
                    return Err(io::Error::other(
                        "ARTIFACTHUB_MCP_AUTH_MODE must be bearer or jwt",
                    ));
                }
            }
            let (address, config) = container_config()?;
            (TcpListener::bind(address).await?, config)
        }
        Listener::Local(address) => {
            let listener = TcpListener::bind(address).await?;
            let address = listener.local_addr()?;
            let hosts = [address.to_string(), format!("localhost:{}", address.port())];
            let config = StreamableHttpServerConfig::default()
                .with_allowed_origins(hosts.iter().map(|host| format!("http://{host}")))
                .with_allowed_hosts(hosts);
            (listener, config)
        }
    };
    let address = listener.local_addr()?;
    let config = config
        .with_legacy_session_mode(false)
        .with_json_response(true);
    let shutdown = config.cancellation_token.clone();
    // Each request gets an independent handler sharing the upstream connection pool.
    let service: StreamableHttpService<_, LocalSessionManager> =
        StreamableHttpService::new(move || Ok(server.clone()), Default::default(), config);
    let mut app = Router::new().route_service("/mcp", service);
    if let Some(token) = token {
        app = app.route_layer(middleware::from_fn_with_state(token, bearer::authorize));
    } else if let Some(jwt) = jwt {
        app = jwt.protect(app);
    }
    let app = app.route("/health", get(|| async { "ok" }));

    #[cfg(unix)]
    let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())?;
    eprintln!("Listening on http://{address}/mcp");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            #[cfg(unix)]
            tokio::select! {
                _ = signal::ctrl_c() => {},
                _ = terminate.recv() => {},
            }
            #[cfg(not(unix))]
            let _ = signal::ctrl_c().await;
            shutdown.cancel();
        })
        .await
}
