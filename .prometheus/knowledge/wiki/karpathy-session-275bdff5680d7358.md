---
type: SessionRecord
id: karpathy-session-275bdff5680d7358
title: Karpathy session 275bdff5680d
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-07T22:55:56.098160+00:00
created_at: 2026-12-07T22:55:56.098160+00:00
updated_at: 2026-12-07T22:55:56.098160+00:00
revision: 0
---

## Delta

Repair 4 passed. Every contract scenario passes, and so does the finding-4 test. But the code review I re-ran afterwards came back BLOCK with two new critical findings. The repair budget is used up again (4 of 4), so I've stopped before close, verify, archive and reflect.

**Repair 4 results**

I signed and adopted the amendment (budget 3→4); the code change was the rewritten finding-4 test only.

| Check | Result |
|---|---|
| Build | pass |
| Scenario tests | 22 of 22 pass, including the finding-4 test (`rv_004`) |
| Control tests | 21 of 21 pass |
| Full proxy suite | every test file passes; the attempt-policy file is 43 of 43 |

As before, the authorization tool refused to record the repair. That is noted in `boundary-results.json`, which also has the recomputed file hashes.

**Re-review results**

Earlier findings 2–5 were not raised again. The check that the reviewer wasn't just agreeing with me passed. I checked each new finding against the code:

1. **Critical, real:** the MCP HTTP server ignores a policy sent only in request headers. The header check is not applied to the `/mcp` endpoint in `crates/liter-llm-cli/src/commands/mcp.rs`, and my earlier fix looks only at tool arguments. So a caller who asks for one attempt there silently gets the normal retries.
2. **Critical, real but narrow:** if the server's overall request timeout fires before the chat handler returns, the caller gets no receipt headers. The log record is still written. This only happens when that server timeout is set shorter than the model's own timeouts.
3. **Warning, file uploads:** not a real gap. The proxy has no file-upload (multipart) handling, and its other JSON routes already reject unknown fields. No test covers this.
4. **Warning, real:** the finding-4 test passes with or without the fix. The 503 is retried inside the provider client, and the timeout is recorded on its own, so the test never sets up the case the fix handles. A small unit test that fails if the fix is reverted would close this.

**Decision needed:**
1. **Approve repair 5.** I'd recommend this. I'd sign one more budget amendment and fix findings 1, 2 and 4, each with a test and a control. Then I'd rerun the build, scenario and control tests and the full proxy suite, re-review, and continue to close, verify, archive and reflect if it passes. Each fix is small and stays in files this phase already changes.
2. **Close the phase now** with findings 1 and 2 recorded as known gaps, through a signed waiver or as unmet.

Nothing is committed, and `7322c04fe` is still unpushed. Details are in `execution.md` and `review/phase-diff-r2/` in the phase folder.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-07T22:49:10.496550Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- crates/liter-llm-proxy/src/lib.rs
- crates/liter-llm-proxy/src/mcp/mod.rs
- crates/liter-llm-proxy/src/mcp/params.rs
- crates/liter-llm-proxy/src/routes/chat.rs
- crates/liter-llm-proxy/src/routes/mod.rs
- crates/liter-llm-proxy/src/service_pool.rs
- crates/liter-llm/src/client/mod.rs
- crates/liter-llm/src/client/transport_tests.rs
- crates/liter-llm/src/lib.rs
- .kbd-orchestrator/
- .prometheus/project.json
- crates/liter-llm-proxy/src/attempt_policy.rs
- crates/liter-llm-proxy/tests/attempt_policy_integration.rs
- openspec/changes/core-public-default-transport/
- openspec/changes/proxy-attempt-policy-route-gate/
- openspec/changes/proxy-chat-attempt-policy/
