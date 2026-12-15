FROM rust:1.95.0-slim-bookworm@sha256:d7482085ff5b415f84dba5647ae71606650bdef00db7aeb69f4b3d170c3e4082 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo build --locked --release --package artifacthub-mcp

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
LABEL org.opencontainers.image.source="https://github.com/luxass/artifacthub-rs" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.title="artifacthub-mcp"
COPY LICENSE /usr/share/doc/artifacthub-mcp/LICENSE
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /src/target/release/artifacthub-mcp /usr/local/bin/artifacthub-mcp
USER 65532:65532
EXPOSE 8787
ENTRYPOINT ["/usr/local/bin/artifacthub-mcp", "container"]
