FROM rust:1.100.1-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS build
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
