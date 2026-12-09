## Context

See proposal.md (Why) and `.kbd-orchestrator/phases/issue-9-request-attempt-limits/{assessment,analysis}.md`. Facts the design relies on:
- The chat handler reads the body as raw JSON, then deserializes `ChatCompletionRequest` (`deny_unknown_fields`) (`routes/chat.rs:46-65`).
- `CallOptions` (per-call `max_retries` and headers) travels from `LlmRequest::with_options` to the HTTP layer on both unary and stream paths (`tower/service.rs:76-79`, `client/mod.rs:1480,2115,2523`).
- `Router` Fallback/CostBased walk deployments on `is_transient()`, including `Timeout`/`Network` (`router.rs:383-405,446-460`, `error.rs:465-473`).
- Streams retry only before the first byte (`streaming.rs:83-86`).
- `LiterLlmError` is not `Clone` (`error.rs:198`).

## Goals / Non-Goals

- Goals: exact shared budget, a no-fallback switch, a stop on ambiguous failure, a truthful receipt. All fork-local, plus the one core constructor from `core-public-default-transport`.
- Non-goals: per-key or per-model policy config, idempotency protection, changing core `Router`/retry code, bindings or wasm.

## Decisions

1. **Carrier: headers and body (operator decision 2026-12-05).** The handler reads both. Body fields are removed from the JSON `Value` before typed deserialization, so `deny_unknown_fields` keeps working for everything else. Differing values give 400.
2. **Ceiling: per-group worst case (operator decision).** `(max_retries + 1) × reachable deployments`, where reachable = group size for `fallback`/`cost_based`, else 1. Computed from the same `ProxyConfig` the pool is built from.
3. **Per-request ledger.** A shared, lock-light registry keyed by a random token holds the applied policy, the remaining attempts, the observed attempts, the last upstream failure (kind, status, message, upstream detail) and an ambiguity flag. The entry is removed when the response, or the end of the stream, is finished.
4. **Token travels in the request.** The handler attaches `CallOptions::new().with_header(<internal token header>, token)` to the `LlmRequest`. A task-local was rejected because it isn't inherited by spawned tasks.
5. **Counting transport (operator decision).** Each client built by `build_client` gets a wrapper around the public default transport (unary and stream). Per outbound request: no token → pass through unchanged (requests without a policy, health probes). Token present → strip the header, and if the ledger has no attempts left, refuse with a non-transient error and no I/O. Otherwise decrement, increment observed, send, and mark the ledger ambiguous when the error says it may have reached the server. A custom `client_factory` is left untouched; a policy request on a factory-built pool is refused before I/O, because enforcement cannot be guaranteed there.
6. **Per-deployment gate.** `build_base_service` wraps each deployment's service. Before delegating, it reads the token from `req.options().headers()`. If fallback is disallowed and a deployment was already tried, or the ledger is exhausted, or it is ambiguous, it returns a rebuilt copy of the recorded upstream failure **without I/O**. Router's walk then ends with the real failure as `last_err`. Otherwise it sets the per-call `max_retries` to `remaining - 1` and records the outcome. Single-deployment groups get the same gate (one wrapper) so the code path is uniform.
7. **Receipt.** `x-liter-llm-attempts` (observed count from the transport) and `x-liter-llm-attempt-policy` (e.g. `max_attempts=1; allow_fallback=false`) go on success and error responses. For streams the count is final before headers are sent, because retries finish before the first byte. One `tracing` event (target `liter_llm_proxy::attempt_policy`) carries model, policy, attempts, outcome and elapsed_ms, with no prompt, completion or key.

## Risks / Trade-offs

- [Error rebuild loses detail] → store the variant kind, status, message and upstream detail. A test compares the client-visible status and message with the fixture's.
- [Ledger leak on dropped requests] → the entry is held by a guard dropped with the response/stream. Entries are small, and no TTL is needed in this slice.
- [Header-count overhead for requests without a policy] → one header lookup per outbound request.
- [Factory-built pools] → refused with a clear error rather than silently unenforced.

## Migration Plan

Additive. No config change. Rollback = revert the change.
