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

## Run the container

The image runs `artifacthub-mcp container` as a non-root user. It listens on `0.0.0.0` inside the container. Unlike `serve`, it refuses to start without `ARTIFACTHUB_MCP_TOKEN`.

To try a local build, generate a random token and publish the port only on your computer. In fish:

```fish
docker build -t artifacthub-mcp:local .
set -gx ARTIFACTHUB_MCP_TOKEN (openssl rand -hex 32)
docker run --rm -d --name artifacthub-local -e ARTIFACTHUB_MCP_TOKEN -p 127.0.0.1:8787:8787 artifacthub-mcp:local
curl -fsS http://127.0.0.1:8787/health
pi mcp add artifacthub --url http://127.0.0.1:8787/mcp --bearer-token-env-var ARTIFACTHUB_MCP_TOKEN
pi mcp list
```

Start Pi from a shell that has the same token. Stop the example with `docker stop artifacthub-local`.

For remote hosting, put the container behind an HTTPS proxy. Keep the container port private and preserve the original `Host` header. Set these runtime variables:

| Variable | Purpose |
| --- | --- |
| `ARTIFACTHUB_MCP_TOKEN` | A random secret dedicated to this server. Store it in the host's secret manager. |
| `ARTIFACTHUB_MCP_HOST` | Public hostname, such as `mcp.example.com`, without a scheme, port or path. If unset, only local hostnames are accepted. |
| `PORT` | Container port. Defaults to `8787`. |

Send `Authorization: Bearer <token>` on every `/mcp` request. Do not put credentials in the URL. `/health` is public. To rotate the token, restart the server with a new secret and update clients. Local `serve` also requires the token if you set it. Stdio ignores it.

This is a shared [RFC 6750 bearer token](https://www.rfc-editor.org/rfc/rfc6750), not an OAuth login or a per-user authorization service. Anyone with the token can call all enabled tools.

The [container workflow](.github/workflows/container.yaml) builds and tests Linux amd64 and arm64 images on pull requests. Published `artifacthub-mcp@<version>` releases push `ghcr.io/luxass/artifacthub-mcp:<version>` to GHCR. Stable releases also update `latest`. For deployments, pin `ghcr.io/luxass/artifacthub-mcp@sha256:…` using the published image index digest. The image includes the MIT license at `/usr/share/doc/artifacthub-mcp/LICENSE`.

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
