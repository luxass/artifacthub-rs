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

The image runs `artifacthub-mcp container` as a non-root user. It listens on `0.0.0.0` inside the container. Unlike `serve`, it requires authentication. Choose a shared bearer token (the default) or [browser login](#browser-login) through Keycloak or Cloudflare Access.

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

For remote hosting, put the container behind an HTTPS proxy. Keep the container port private and preserve the original `Host` header. For shared bearer authentication, leave `ARTIFACTHUB_MCP_AUTH_MODE` unset or set it to `bearer`:

| Variable | Purpose |
| --- | --- |
| `ARTIFACTHUB_MCP_TOKEN` | A random secret dedicated to this server. Store it in the host's secret manager. |
| `ARTIFACTHUB_MCP_HOST` | Public hostname, such as `mcp.example.com`, without a scheme, port or path. If unset, only local hostnames are accepted. |
| `PORT` | Container port. Defaults to `8787`. |

Send `Authorization: Bearer <token>` on every `/mcp` request. Do not put credentials in the URL. `/health` is public. To rotate the token, restart the server with a new secret and update clients. Local `serve` also requires the token if you set it. Stdio ignores it.

This is a shared [RFC 6750 bearer token](https://www.rfc-editor.org/rfc/rfc6750), not an OAuth login or a per-user authorization service. Anyone with the token can call all enabled tools.

### Browser login

Use `container` with `ARTIFACTHUB_MCP_AUTH_MODE=jwt`. **Unset `ARTIFACTHUB_MCP_TOKEN`**. The server refuses to start with both modes configured. Local `serve` and stdio do not use JWT mode.

Each deployment trusts one provider. The server verifies RS256 signatures, issuer, audience, expiration, and the optional `nbf` (not before) time. It caches the provider's public keys for ten minutes and checks for new key IDs at most once every 30 seconds. Allow HTTPS access to the issuer. Anyone with a valid token for this audience can use every enabled tool, so restrict who can obtain one.

#### Keycloak without Cloudflare

Use your Keycloak realm as the issuer. Set a dedicated audience for this MCP resource, not the Pi client ID. Do not rely on the OAuth `resource` parameter alone. In Keycloak 26.8.2, a fixed audience mapper can issue the configured audience even when the client requests a different resource.

```dotenv
ARTIFACTHUB_MCP_HOST=mcp.example.com
ARTIFACTHUB_MCP_AUTH_MODE=jwt
ARTIFACTHUB_MCP_JWT_PROVIDER=keycloak
ARTIFACTHUB_MCP_JWT_ISSUER=https://sso.example.com/realms/work
ARTIFACTHUB_MCP_JWT_AUDIENCE=https://mcp.example.com/mcp
```

1. Register a public OpenID Connect client, `artifacthub-pi`. Enable the standard authorization code flow, require PKCE with `S256`, and allow the exact redirect URI `http://127.0.0.1:8765/callback`.
2. Restrict access to the intended users. Add an audience mapper to the client's dedicated scope. Include `https://mcp.example.com/mcp` in access tokens only. Use RS256 and the standard Keycloak `typ: Bearer` access token claim.
3. Route `/mcp` and `/.well-known/oauth-protected-resource/mcp` to the container. A `401` on `/mcp` tells Pi where to discover the realm. Pi sends the access token in `Authorization: Bearer …`.
4. Use this entry in `~/.pi/agent/mcp.json`:

```json
{
  "mcpServers": {
    "artifacthub": {
      "url": "https://mcp.example.com/mcp",
      "oauth": { "clientId": "artifacthub-pi", "callbackPort": 8765 }
    }
  }
}
```

**Optional Keycloak scope:** To require one permission for all enabled tools, set `ARTIFACTHUB_MCP_REQUIRED_SCOPE=artifacthub:read`. Configure Keycloak to include that exact value in the access token's space-separated `scope` claim for authorized users. Register it as a client scope and restrict who can obtain it. The server advertises the permission in the resource metadata and authentication challenge. A valid token without that scope gets `403 insufficient_scope`. Expired tokens and tokens for another resource get `401 invalid_token`. Leave this setting unset for bearer mode and Cloudflare Access.

The server checks signed tokens locally. Revoking a session or refresh token does not immediately invalidate an issued access token. Keep access token lifetimes short.

#### Cloudflare Access

Proxy the hostname through Cloudflare. Configure [Access Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/) for the hostname, restrict the Access policy to the intended users, and enable dynamic client registration for loopback IP callbacks. Use the Access application's **AUD tag**, not its application ID.

```dotenv
ARTIFACTHUB_MCP_HOST=mcp.example.com
ARTIFACTHUB_MCP_AUTH_MODE=jwt
ARTIFACTHUB_MCP_JWT_PROVIDER=cloudflare-access
ARTIFACTHUB_MCP_JWT_ISSUER=https://yourteam.cloudflareaccess.com
ARTIFACTHUB_MCP_JWT_AUDIENCE=your-application-aud-tag
```

Access handles discovery and login. The container accepts only a signed application assertion in `Cf-Access-Jwt-Assertion`, not the client's OAuth token. Access can also protect `/health` externally, so point internal health checks at the origin. In Pi, use the same entry as above with just `url`, without `oauth`.

#### Sign in with Pi

For either provider, remove any `Authorization` header and `auth` setting from the Pi entry. Run `pi mcp login artifacthub`, complete the browser prompt, then run `pi mcp list`. Pi stores and refreshes the credentials in `~/.pi/agent/mcp-auth.json`. Do not edit that file by hand.

### Container releases

To publish a Linux amd64 preview for Railway, run [Container](.github/workflows/container.yaml) manually from `main`. Review the source first. Enter one of the following:

- **PR number** (for example, `63`): For an open PR from this repository, publish `pr-63-<full-sha>` and move `pr-63` to the same digest if the commit is still the PR head.
- **Branch name or full commit SHA**: Publish `preview-<full-sha>` only.

The workflow smoke-tests the image before publishing. Reruns reuse existing commit tags. Pin the digest printed in the job summary for reproducible deployments. Manual runs do not deploy, update `latest` or publish releases.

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
