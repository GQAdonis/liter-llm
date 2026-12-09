## 1. Route refusal

- [x] 1.1 Add the shared "carries a policy" check and refuse with 400 before any upstream call on every non-chat HTTP route (dispatch routes, `/v1/responses`, files, batches, realtime upgrade). Verify: RG-001, RG-002, RG-004.
- [x] 1.2 Detect and refuse `max_attempts` / `allow_fallback` arguments on MCP model-calling tools, including `chat`, before any upstream call. Verify: RG-003.

## 2. Phase boundary (B4): runs once, after all three changes' production code is complete

- [x] 2.1 Author `crates/liter-llm-proxy/tests/attempt_policy_integration.rs`: the real proxy (`ProxyServer::new(config).into_router()`) served on 127.0.0.1:0, a reqwest caller, and request-counting synthetic upstreams (wiremock, plus an axum SSE server for the cut stream) covering ATT-001 to ATT-013 and RG-001 to RG-004 with their paired `nc_` negative controls. Verify: the file exists and every scenario ID in the adopted contract has a test named for it.
- [ ] 2.2 Run the boundary packet commands exactly once, in order, and record receipts under `.kbd-orchestrator/phases/issue-9-request-attempt-limits/evidence/`. Verify: every scenario has a PASS/FAIL/BLOCKED/NOT_EXERCISED verdict with its receipt.

Task model assignments: see `.kbd-orchestrator/phases/issue-9-request-attempt-limits/plan.md` → "TASK MODEL ASSIGNMENTS", rows keyed by change `proxy-attempt-policy-route-gate` and the task numbers above.
