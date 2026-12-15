FROM rust:1.95.0-slim-bookworm@sha256:d7482085ff5b415f84dba5647ae71606650bdef00db7aeb69f4b3d170c3e4082 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo build --locked --release --package artifacthub-mcp

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
LABEL org.opencontainers.image.source="https://github.com/luxass/artifacthub-rs" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.title="artifacthub-mcp"
COPY LICENSE /usr/share/doc/artifacthub-mcp/LICENSE
COPY --from=build /src/target/release/artifacthub-mcp /usr/local/bin/artifacthub-mcp
EXPOSE 8787
ENTRYPOINT ["/usr/local/bin/artifacthub-mcp", "container"]
