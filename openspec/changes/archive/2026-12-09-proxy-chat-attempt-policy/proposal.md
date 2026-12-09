## Why

One chat request through the proxy can become several billed upstream calls without the caller knowing. With `max_retries = 3`, one request to an upstream returning HTTP 503 made 4 attempts (issue [#9](https://github.com/GQAdonis/liter-llm/issues/9)), and the `fallback` / `cost_based` routing strategies multiply that across deployments. Operators running deliberately limited reviews or jobs with tight quota or spend limits need to bound attempts per request and see how many happened.

## What Changes

- Callers can send an opt-in attempt policy on `POST /v1/chat/completions` (streaming and non-streaming): `max_attempts` (initial attempt included) and `allow_fallback`, as headers `x-liter-llm-max-attempts` / `x-liter-llm-allow-fallback` or as body fields `max_attempts` / `allow_fallback`.
- The policy is one shared budget across provider-client retries, routing and fallback. It may only tighten operator policy: a value above the model group's ceiling, a malformed value, or differing header and body values are rejected with 400 before any upstream call.
- Under a policy, a failure that may have reached the upstream (timeout after the connection opened, ambiguous network failure, a stream cut after it opened) ends the request; no further attempt is made.
- Responses to policy requests carry `x-liter-llm-attempts` and `x-liter-llm-attempt-policy`, on success and error, and the proxy emits one structured record per policy request without payloads or credentials.
- Requests without a policy behave exactly as today.

## Capabilities

### New Capabilities
- `chat-attempt-policy`: per-request attempt limits, no-fallback control, operator ceiling and attempt receipts for proxy chat completions.

### Modified Capabilities
- (none)

## Impact

- `crates/liter-llm-proxy/src/routes/chat.rs`, `service_pool.rs` (client construction and per-deployment wrapping), a new proxy module for the policy, ledger, gate and counting transport.
- Depends on `core-public-default-transport`.
- No config schema change: the ceiling is derived from existing `[general] max_retries` and `[routing] strategy`.
