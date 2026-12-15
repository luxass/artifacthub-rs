#!/usr/bin/env bash
set +x
set -euo pipefail

fail() {
  printf 'Container test failed: %s\n' "$1" >&2
  exit 1
}

[[ $# == 1 && -n $1 ]] || fail 'usage: scripts/test-container.sh IMAGE'
image=$1
port=19087
host=mcp.example.test
workdir=$(mktemp -d)

cleanup() {
  local cidfile
  for cidfile in "$workdir"/*.cid; do
    if [[ -s $cidfile ]]; then
      docker rm -f "$(<"$cidfile")" >/dev/null || true
    fi
  done
  rm -rf "$workdir"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# Check the application's exit, not the exit status of docker run.
no_token=$(docker run --pull=never -d --cidfile "$workdir/no-token.cid" "$image")
exit_code=$(timeout 15s docker wait "$no_token") || fail 'expected startup to stop without a token'
[[ $exit_code != 0 ]] || fail 'startup succeeded without a token'
docker logs "$no_token" 2>&1 | grep -F 'ARTIFACTHUB_MCP_TOKEN' >/dev/null ||
  fail 'startup did not report the missing ARTIFACTHUB_MCP_TOKEN'

# Pass the token by environment to Docker and by stdin to curl, never in argv.
token=$(od -An -N32 -tx1 /dev/urandom | tr -d '[:space:]')
server=$(ARTIFACTHUB_MCP_TOKEN="$token" docker run --pull=never -d \
  --cidfile "$workdir/server.cid" \
  -e ARTIFACTHUB_MCP_TOKEN -e "ARTIFACTHUB_MCP_HOST=$host" -e "PORT=$port" \
  -p "127.0.0.1::$port" "$image")
address=$(docker port "$server" "$port/tcp")
[[ $address =~ ^127\.0\.0\.1:[0-9]+$ ]] || fail 'expected a loopback port mapping'
url="http://$address"

request() {
  curl -q --noproxy '*' --silent --show-error --max-time 5 \
    --dump-header "$workdir/headers" --output "$workdir/body" \
    --write-out '%{http_code}' "$@"
}

status=$(request --retry 15 --retry-delay 1 --retry-all-errors --retry-max-time 20 \
  -H "Host: $host" "$url/health") || fail 'health endpoint did not become ready'
[[ $status == 200 && $(<"$workdir/body") == ok ]] || fail "public health check returned HTTP $status or unexpected body"

discover() {
  local request_host=$1 bearer=${2:-}
  local headers=()
  if [[ -n $bearer ]]; then
    headers+=(--header @-)
  fi
  request -H "Host: $request_host" "${headers[@]}" \
    -H 'Accept: application/json, text/event-stream' \
    -H 'Content-Type: application/json' \
    -H 'MCP-Protocol-Version: 2026-07-28' \
    -H 'Mcp-Method: server/discover' \
    --data '{
      "jsonrpc": "2.0", "id": 1, "method": "server/discover",
      "params": {"_meta": {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "container-test", "version": "1"}
      }}
    }' "$url/mcp" <<<"Authorization: Bearer $bearer"
}

for credential in '' wrong; do
  status=$(discover "$host" "$credential")
  [[ $status == 401 ]] || fail "${credential:-missing} token: expected HTTP 401, got $status"
  grep -Eiq '^www-authenticate:[[:space:]]*Bearer([[:space:]]|$)' "$workdir/headers" ||
    fail "${credential:-missing} token: missing Bearer challenge"
done

status=$(discover "$host" "$token")
[[ $status == 200 ]] || fail "authenticated server/discover returned HTTP $status"
response=$(tr -d '[:space:]' < "$workdir/body")
[[ $response == *'"result":{'* && $response == *'"capabilities":{'* && $response == *'"tools":{'* ]] ||
  fail 'server/discover did not return tool capabilities'

status=$(discover untrusted.invalid "$token")
[[ $status == 403 ]] || fail "untrusted Host: expected HTTP 403, got $status"
printf 'Container smoke test passed: %s\n' "$image"
