## 1. Policy input and validation

- [x] 1.1 Parse `x-liter-llm-max-attempts` / `x-liter-llm-allow-fallback` headers and `max_attempts` / `allow_fallback` body fields in the chat handler; remove the body fields before `ChatCompletionRequest` deserialization; reject malformed or conflicting values with 400 before any upstream call. Verify: scenarios ATT-007, ATT-008, ATT-013 at the phase boundary.
- [x] 1.2 Compute the per-group ceiling `(max_retries + 1) × reachable deployments` from the pool's `ProxyConfig` and reject `max_attempts` above it with 400 naming the ceiling. Verify: ATT-007.

## 2. Ledger

- [x] 2.1 Add the per-request ledger (token → applied policy, remaining, observed, last upstream failure, ambiguity flag) with a guard that removes the entry when the response or stream finishes. Verify: ATT-001, ATT-006 counts.

## 3. Counting transport

- [x] 3.1 Wrap the public default transport (from `core-public-default-transport`) for unary and stream calls in every client `build_client` builds: pass through untokened requests; for tokened ones strip the token header, refuse with no I/O when exhausted, count, and mark ambiguity on may-have-reached-server errors. Refuse policy requests on pools built by a custom `client_factory`. Verify: ATT-001, ATT-003, ATT-005, ATT-006, ATT-012.

## 4. Per-deployment gate

- [x] 4.1 Wrap each deployment service in `build_base_service`: stop fallback when disallowed, exhausted or ambiguous by returning the rebuilt recorded upstream failure without I/O; otherwise set per-call `max_retries = remaining - 1` and record the outcome. Verify: ATT-005, ATT-006, ATT-003.

## 5. Receipt

- [x] 5.1 Add `x-liter-llm-attempts` and `x-liter-llm-attempt-policy` to success, error and streaming responses of policy requests (none on requests without a policy), and emit one structured tracing event per policy request with model, policy, attempts, outcome and elapsed_ms, without payloads or credentials. Verify: ATT-001, ATT-002, ATT-009, ATT-010, ATT-011.

## 6. Wire-up

- [x] 6.1 Attach the ledger token and per-call options to the `LlmRequest` in `routes/chat.rs` for both stream and non-stream paths, leaving the path without a policy unchanged. Verify: ATT-002 (unchanged behaviour) and ATT-001.

Task model assignments: see `.kbd-orchestrator/phases/issue-9-request-attempt-limits/plan.md` → "TASK MODEL ASSIGNMENTS", rows keyed by change `proxy-chat-attempt-policy` and the task numbers above.
