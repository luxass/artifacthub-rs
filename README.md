# artifacthub-rs

Rust crates for the [Artifact Hub](https://artifacthub.io) API and an MCP server that gives AI coding assistants current package and Helm chart data.

Use the client crate to access Artifact Hub from Rust. Use the MCP server to search packages, inspect metadata, check versions and changelogs, and read a chart's `values.yaml` from an AI coding assistant.

## Crates

| Crate | Description | Version |
|-------|-------------|---------|
| [`artifacthub-client`](crates/artifacthub-client) | Rust client library for the Artifact Hub API | [![crates.io](https://img.shields.io/crates/v/artifacthub-client.svg)](https://crates.io/crates/artifacthub-client) |
| [`artifacthub-mcp`](crates/artifacthub-mcp-server) | MCP server for Artifact Hub | [![crates.io](https://img.shields.io/crates/v/artifacthub-mcp.svg)](https://crates.io/crates/artifacthub-mcp) |

## Run the MCP server

By default, the client starts `artifacthub-mcp` without arguments and communicates through standard input and output (stdio). `artifacthub-mcp serve --transport stdio` selects the same mode explicitly.

To share one server across local clients, use Streamable HTTP. Make sure that `artifacthub-mcp --help` lists `serve`. Start the server manually and leave the terminal open:

```sh
artifacthub-mcp serve
```

The default MCP URL is `http://127.0.0.1:8787/mcp`. In another terminal, send `GET /health` to see if the server responds:

```sh
curl -fsS http://127.0.0.1:8787/health
```

Use `--host` to select a loopback IP address only (an address on this computer). Use `--port` to change the port. Both modes accept `--tools` or `--exclude-tools`, but not both.

Keep only one Artifact Hub entry per client. In Pi, reuse the name and scope of the stdio entry to replace it:

```sh
pi mcp add artifacthub --url http://127.0.0.1:8787/mcp
```

In Claude Code, remove any existing `artifacthub` stdio entry with `claude mcp remove artifacthub` before adding the URL:

```sh
claude mcp add --transport http artifacthub http://127.0.0.1:8787/mcp
```

These commands save the URL. They do not start the server. If you stop the server with Ctrl+C, run `artifacthub-mcp serve` again before you reconnect.

## Documentation

[artifacthub-mcp.luxass.dev](https://artifacthub-mcp.luxass.dev)

## Development

```sh
# Run tests
cargo test

# Format code
cargo fmt

# Lint
cargo clippy

# Run all CI checks
just ci
```

## Contributing

Contributions are welcome! Report bugs or request features via [GitHub Issues](https://github.com/luxass/artifacthub-rs/issues).

## License

Published under [MIT License](./LICENSE).
