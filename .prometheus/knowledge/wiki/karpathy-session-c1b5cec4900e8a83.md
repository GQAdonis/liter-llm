---
type: SessionRecord
id: karpathy-session-c1b5cec4900e8a83
title: Karpathy session c1b5cec4900e
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-08T13:22:23.573453+00:00
created_at: 2026-12-08T13:22:23.573453+00:00
updated_at: 2026-12-08T13:22:23.573453+00:00
revision: 0
---

## Delta

Repair 7 passed, but review round 4 still blocks, so I've stopped again. Under the stopping rule, four of its five findings can be waived. The fifth is a real gap in a core test, so it can't be waived and I need your decision.

**Repair 7:** I signed amendment 6→7 and reran only the two checks. The control tests passed 25 of 25. The full proxy suite passed, with 364 library tests and 51 of 51 attempt-policy tests; this time the output went straight to a file, so nothing was cut off. The finding-1 fix from repair 6 is now proven: the same cancel request reaches the upstream when it carries no policy.

**Review round 4:** no earlier finding came back, and the check that the reviewer wasn't just agreeing with me passed. It raised five new findings:

| # | Finding | Can a real caller hit it? | Under the rule |
|---|---|---|---|
| 1 | A policy field name written with JSON escape characters gets past the new body check. | No: only someone deliberately obfuscating it, and the worst case is default retries on a management call. | Waive |
| 2 | The realtime WebSocket route doesn't check the request body for a policy. | No: a WebSocket handshake has no JSON body, and header policies there are already refused. | Waive |
| 3 | A cancel, GET or DELETE request with a body over the size limit now gets 413 instead of running. | No: no client sends a body that large to those routes. | Waive |
| 4 | The retry cap could be loosened by a per-call retry setting. | Not today: nothing sets that per-call value. | Waive |
| 5 | The `allow_fallback: false` test can't tell whether that setting works, because its one-attempt budget already blocks the fallback. | Yes: this is a core feature, and no test checks it on its own. The code does enforce it; I checked by reading it, but no run proves it. | **Not waivable** |

**Decision needed:**
1. **Approve repair 8.** I'd recommend this. It would include:
   - one signed amendment;
   - a rewrite of the `allow_fallback` test so only that setting changes between the test and its control;
   - the two one-line fixes for findings 1 and 4, since they're nearly free;
   - a rerun of the scenario tests, the control tests and the full proxy suite;
   - a signed waiver for findings 2 and 3.

   Then I'd close, verify, archive and reflect with no fifth review round, because each round keeps finding narrower edge cases.
2. **Waive all five now and close.** `allow_fallback: false` would ship with no test that proves it on its own; that would be stated in the closure record.

Nothing is committed, and `7322c04fe` is still unpushed.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-08T13:22:22.016729Z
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
