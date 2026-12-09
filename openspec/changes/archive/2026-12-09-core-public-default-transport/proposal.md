## Why

Issue [GQAdonis/liter-llm#9](https://github.com/GQAdonis/liter-llm/issues/9) needs the proxy to count every real outbound request and to refuse one once a request's attempt budget is spent. The core crate already accepts a custom `HttpTransport` (`ClientConfigBuilder::http_transport` / `http_stream_transport`), but the default reqwest-backed transport is crate-private (`ReqwestTransport`, `crates/liter-llm/src/http/transport.rs:254`). A wrapper therefore has to rebuild networking from scratch and loses the crate's outbound-policy, redirect and timeout handling.

## What Changes

- Add one public way to construct the crate's default transport from a `TransportConfig`, returned as `Arc<dyn HttpTransport>`, behaving exactly like the transport a client builds for itself.
- No behaviour change for any existing caller. The addition is small enough to offer upstream (xberg-io/liter-llm).

## Capabilities

### New Capabilities
- `http-transport`: how library users obtain and wrap the default HTTP transport.

### Modified Capabilities
- (none)

## Impact

- `crates/liter-llm/src/http/transport.rs` and the crate's public exports (`crates/liter-llm/src/lib.rs:87`).
- Upstream-merge surface: one function. Keep `crates/liter-llm/Cargo.toml` unchanged (fork rule: hardcoded versions).
