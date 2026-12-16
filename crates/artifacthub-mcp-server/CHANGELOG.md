# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.15](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.14...artifacthub-mcp@0.2.15) - 2026-12-16

### 🚀 Features

- *(mcp)* support Keycloak and Cloudflare Access authentication ([#63](https://github.com/luxass/artifacthub-rs/pull/63)) (by @luxass)

### Contributors

* @luxass

## [0.2.14](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.13...artifacthub-mcp@0.2.14) - 2026-12-15

### 📚 Documentation

- *(mcp)* document shared HTTP setup in the published crate ([#61](https://github.com/luxass/artifacthub-rs/pull/61)) (by @luxass)

### Contributors

* @luxass

## [0.2.13](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.12...artifacthub-mcp@0.2.13) - 2026-12-15

### 🐛 Bug Fixes

- preserve Artifact Hub category display names ([#53](https://github.com/luxass/artifacthub-rs/pull/53)) (by @luxass)

### 💼 Other

- *(deps)* apply security updates and migrate rmcp ([#54](https://github.com/luxass/artifacthub-rs/pull/54)) (by @luxass)

### 🚀 Features

- *(mcp)* publish authenticated multi-platform container images ([#58](https://github.com/luxass/artifacthub-rs/pull/58)) (by @luxass)
- *(mcp)* share a local Streamable HTTP server across clients ([#57](https://github.com/luxass/artifacthub-rs/pull/57)) (by @luxass)

### Contributors

* @luxass

## [0.2.12](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.11...artifacthub-mcp@0.2.12) - 2026-10-06

### 🐛 Bug Fixes

- *(mcp)* restore tool discovery for capability-aware clients ([#46](https://github.com/luxass/artifacthub-rs/pull/46)) (by @luxass)

### 📚 Documentation

- update installation instructions and client configuration details ([#42](https://github.com/luxass/artifacthub-rs/pull/42)) (by @luxass)

### Contributors

* @luxass

## [0.2.11](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.10...artifacthub-mcp@0.2.11) - 2026-09-19

### 🐛 Bug Fixes

- optimize release binary and advertise server identity ([#36](https://github.com/luxass/artifacthub-rs/pull/36)) (by @luxass)

### Contributors

* @luxass

## [0.2.10](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.9...artifacthub-mcp@0.2.10) - 2026-09-15

### 🐛 Bug Fixes

- align MCP metadata and user-agent version ([#33](https://github.com/luxass/artifacthub-rs/pull/33)) (by @luxass)

### Contributors

* @luxass

## [0.2.9](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.8...artifacthub-mcp@0.2.9) - 2026-09-12

### 🐛 Bug Fixes

- preserve Helm read data and repair conformance checks ([#30](https://github.com/luxass/artifacthub-rs/pull/30)) (by @luxass)
- align mcp server tools with hub behavior ([#25](https://github.com/luxass/artifacthub-rs/pull/25)) (by @luxass)
- align artifacthub-client with hub server behavior ([#27](https://github.com/luxass/artifacthub-rs/pull/27)) (by @luxass)

### 🧪 Testing

- prove mock catches client drift (expected red) ([#24](https://github.com/luxass/artifacthub-rs/pull/24)) (by @luxass)

### Contributors

* @luxass

## [0.2.8](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.7...artifacthub-mcp@0.2.8) - 2026-09-06

### 🐛 Bug Fixes

- tolerate missing fields in Artifact Hub API responses ([#17](https://github.com/luxass/artifacthub-rs/pull/17)) (by @luxass)

### 🚀 Features

- mark MCP tools as read-only with open-world hint ([#18](https://github.com/luxass/artifacthub-rs/pull/18)) (by @luxass)

### Contributors

* @luxass

## [0.2.7](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.6...artifacthub-mcp@0.2.7) - 2026-05-30

### 🐛 Bug Fixes

- *(mcp)* remove Rust uint schema formats ([#14](https://github.com/luxass/artifacthub-rs/pull/14)) (by @luxass)

### Contributors

* @luxass

## [0.2.6](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.5...artifacthub-mcp@0.2.6) - 2026-05-30

### 🚜 Refactor

- route MCP tools through typed client ([#12](https://github.com/luxass/artifacthub-rs/pull/12)) (by @luxass)

### Contributors

* @luxass

## [0.2.5](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.4...artifacthub-mcp@0.2.5) - 2026-05-28

### 🐛 Bug Fixes

- require versions for package id endpoints (by @luxass)
- align Artifact Hub search and metadata parsing (by @luxass)

### 🚀 Features

- add focused Helm template tools (by @luxass)

### Contributors

* @luxass

## [0.2.4](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.3...artifacthub-mcp@0.2.4) - 2026-05-25

### 🚀 Features

- *(artifacthub-client)* restructure client resources ([#9](https://github.com/luxass/artifacthub-rs/pull/9)) (by @luxass)

### Contributors

* @luxass

## [0.2.2](https://github.com/luxass/artifacthub-rs/compare/artifacthub-mcp@0.2.1...artifacthub-mcp@0.2.2) - 2026-05-25

### 🐛 Bug Fixes

- add artifacthub-client to workspace dependencies with version constraint (by @luxass)

### 🚜 Refactor

- move response models to artifacthub-client crate ([#4](https://github.com/luxass/artifacthub-rs/pull/4)) (by @luxass)
- use workspace dependency inheritance (by @luxass)
- convert to workspace with separate client and server crates (by @luxass)

### Contributors

* @luxass
