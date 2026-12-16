FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS build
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
