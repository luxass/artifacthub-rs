mod bearer;
mod http;
mod jwt;
mod tools;

use std::collections::HashSet;
use std::time::Duration;

use artifacthub_client::client::ArtifactHubClient;
use clap::{Parser, Subcommand, ValueEnum};
use rmcp::ServiceExt;
use rmcp::transport::stdio;
use std::net::{IpAddr, SocketAddr};
use tools::{ALL_TOOL_NAMES, ArtifactHubServer};

const USER_AGENT: &str = concat!(
    "artifacthub-mcp/v",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/luxass/artifacthub-rs)"
);

#[derive(Parser, Debug)]
#[command(
    name = "artifacthub-mcp",
    version,
    about = "MCP server for Artifact Hub"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    tools: Args,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Listen on all IPv4 interfaces using PORT. Requires bearer or JWT authentication.
    Container,
    /// Share a local Streamable HTTP server, or explicitly select stdio.
    Serve {
        #[arg(long, value_enum, default_value_t = Transport::Http)]
        transport: Transport,
        /// Loopback IP address for HTTP.
        #[arg(long, default_value = "127.0.0.1", value_parser = loopback_ip)]
        host: IpAddr,
        /// HTTP port. Use 0 to let the OS choose a free port.
        #[arg(long, default_value_t = 8787)]
        port: u16,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Transport {
    Http,
    Stdio,
}

fn loopback_ip(value: &str) -> Result<IpAddr, String> {
    value
        .parse::<IpAddr>()
        .ok()
        .filter(IpAddr::is_loopback)
        .ok_or_else(|| "use a loopback IP address such as 127.0.0.1 or ::1".into())
}

#[derive(clap::Args, Debug)]
struct Args {
    /// Comma-separated list of tools to enable. If set, only these tools are available.
    /// Cannot be used together with --exclude-tools.
    #[arg(long, global = true, value_delimiter = ',')]
    tools: Option<Vec<String>>,

    /// Comma-separated list of tools to exclude from the default set.
    /// Cannot be used together with --tools.
    #[arg(long, global = true, value_delimiter = ',')]
    exclude_tools: Option<Vec<String>>,
}

fn resolve_enabled_tools(args: &Args) -> Result<HashSet<String>, String> {
    if args.tools.is_some() && args.exclude_tools.is_some() {
        return Err("--tools and --exclude-tools cannot be used together".to_string());
    }

    if let Some(ref tool_list) = args.tools {
        let set: HashSet<String> = tool_list.iter().map(|s| s.trim().to_string()).collect();
        let all: HashSet<&str> = ALL_TOOL_NAMES.iter().copied().collect();
        for t in &set {
            if !all.contains(t.as_str()) {
                return Err(format!(
                    "Unknown tool '{}'. Available tools: {}",
                    t,
                    ALL_TOOL_NAMES.join(", ")
                ));
            }
        }
        return Ok(set);
    }

    if let Some(ref exclude_list) = args.exclude_tools {
        let exclude: HashSet<String> = exclude_list.iter().map(|s| s.trim().to_string()).collect();
        let all: HashSet<&str> = ALL_TOOL_NAMES.iter().copied().collect();
        for t in &exclude {
            if !all.contains(t.as_str()) {
                return Err(format!(
                    "Unknown tool '{}'. Available tools: {}",
                    t,
                    ALL_TOOL_NAMES.join(", ")
                ));
            }
        }
        return Ok(all
            .into_iter()
            .filter(|t| !exclude.contains(*t))
            .map(String::from)
            .collect());
    }

    Ok(ALL_TOOL_NAMES.iter().map(|s| s.to_string()).collect())
}

fn build_server(options: &Args) -> Result<ArtifactHubServer, String> {
    let enabled_tools = resolve_enabled_tools(options)?;

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    Ok(ArtifactHubServer {
        client: ArtifactHubClient::builder().reqwest_client(client).build(),
        enabled_tools,
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let server = build_server(&cli.tools)?;
    match cli.command {
        Some(Command::Container) => http::serve(server, http::Listener::Container).await?,
        Some(Command::Serve {
            transport: Transport::Http,
            host,
            port,
        }) => {
            http::serve(server, http::Listener::Local(SocketAddr::new(host, port))).await?;
        }
        None
        | Some(Command::Serve {
            transport: Transport::Stdio,
            ..
        }) => {
            server.serve(stdio()).await?.waiting().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_defaults_to_local_http() {
        let cli = Cli::try_parse_from(["artifacthub-mcp", "serve"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Serve {
            transport: Transport::Http, host, port: 8787
        }) if host == std::net::Ipv4Addr::LOCALHOST));
        for host in ["0.0.0.0", "::", "192.168.1.1"] {
            assert!(Cli::try_parse_from(["artifacthub-mcp", "serve", "--host", host]).is_err());
        }
    }

    #[test]
    fn test_default_all_tools_enabled() {
        let args = Args {
            tools: None,
            exclude_tools: None,
        };
        let result = resolve_enabled_tools(&args).unwrap();
        assert_eq!(result.len(), ALL_TOOL_NAMES.len());
        for name in ALL_TOOL_NAMES {
            assert!(result.contains(*name));
        }
    }

    #[test]
    fn test_tools_whitelist() {
        let args = Args {
            tools: Some(vec![
                "search_packages".to_string(),
                "get_package".to_string(),
            ]),
            exclude_tools: None,
        };
        let result = resolve_enabled_tools(&args).unwrap();
        assert_eq!(result.len(), 2);
        assert!(result.contains("search_packages"));
        assert!(result.contains("get_package"));
    }

    #[test]
    fn test_exclude_tools() {
        let args = Args {
            tools: None,
            exclude_tools: Some(vec!["get_server_info".to_string()]),
        };
        let result = resolve_enabled_tools(&args).unwrap();
        assert_eq!(result.len(), ALL_TOOL_NAMES.len() - 1);
        assert!(!result.contains("get_server_info"));
        assert!(result.contains("search_packages"));
    }

    #[test]
    fn test_tools_and_exclude_tools_mutually_exclusive() {
        let args = Args {
            tools: Some(vec!["search_packages".to_string()]),
            exclude_tools: Some(vec!["get_package".to_string()]),
        };
        let result = resolve_enabled_tools(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("cannot be used together"));
    }

    #[test]
    fn test_unknown_tool_in_tools_list() {
        let args = Args {
            tools: Some(vec!["nonexistent_tool".to_string()]),
            exclude_tools: None,
        };
        let result = resolve_enabled_tools(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Unknown tool"));
    }

    #[test]
    fn test_unknown_tool_in_exclude_list() {
        let args = Args {
            tools: None,
            exclude_tools: Some(vec!["nonexistent_tool".to_string()]),
        };
        let result = resolve_enabled_tools(&args);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Unknown tool"));
    }
}
