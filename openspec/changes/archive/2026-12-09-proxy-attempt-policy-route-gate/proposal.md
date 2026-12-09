## Why

Issue [#9](https://github.com/GQAdonis/liter-llm/issues/9) requires that a route which cannot enforce an attempt policy rejects it before any upstream I/O. Today a policy sent to any other entry point is silently ignored: embeddings, images, audio, moderations, rerank, search and OCR (shared per-model stack via `routes::dispatch`), `/v1/responses`, files and batches (raw first client), realtime, and the MCP `chat` tool, whose parameters drop unknown fields. The operator decided (2026-12-05) to refuse, not enforce, on these entry points in this slice.

## What Changes

- Every proxy entry point other than `POST /v1/chat/completions` refuses a request that carries an attempt policy, as headers `x-liter-llm-max-attempts` / `x-liter-llm-allow-fallback`, or as body/argument fields `max_attempts` / `allow_fallback` where the route takes JSON or MCP arguments, before any upstream call.
- Requests without a policy on these routes are unchanged.
- This change also carries the phase-boundary task: author the integration scenarios for all three changes and run the final local gate once.

## Capabilities

### New Capabilities
- `attempt-policy-route-gate`: refusal of attempt policies on proxy entry points that cannot enforce them.

### Modified Capabilities
- (none)

## Impact

- `crates/liter-llm-proxy/src/routes/{mod,responses,files,batches,realtime}.rs`, `mcp/tools.rs`, `mcp/params.rs`.
- New test file `crates/liter-llm-proxy/tests/attempt_policy_integration.rs` (authored at the phase boundary only).
