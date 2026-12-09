---
type: SessionRecord
id: karpathy-session-0cad1f9ef96a1679
title: Karpathy session 0cad1f9ef96a
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-07T23:13:59.057738+00:00
created_at: 2026-12-07T23:13:59.057738+00:00
updated_at: 2026-12-07T23:13:59.057738+00:00
revision: 0
---

## Delta

Repair 5 fixed all three findings, and every check passed. But the third review round came back BLOCK again, with one new critical finding, and the repair budget is used up (5 of 5). I've stopped before close, verify, archive and reflect.

**Repair 5**

I signed and adopted the budget amendment (4→5). As before, the authorization tool refused to record the repair; that is noted in `boundary-results.json`.

- **MCP header policies:** an MCP tool call over HTTP is now refused when the policy is sent only in request headers, not just in the tool arguments.
- **Receipt on the server timeout:** when the server's overall request timeout cuts off a policy request, the 504 response now carries the receipt headers.
- **Finding-4 test:** two unit tests now check the order in which the timeout and the earlier 503 are reported. They fail if that order is reversed.

| Check | Result |
|---|---|
| Build | pass |
| Scenario tests | 24 of 24 pass |
| Control tests | 23 of 23 pass |
| Existing chat tests | 7 of 7 pass |
| Full proxy suite | pass: 362 library tests, attempt-policy file 47 of 47 |

The two new integration tests were not run against the code from before the fix, so I haven't shown that they would have caught the bugs.

**Review round 3**

No earlier finding came back, and the check that the reviewer wasn't just agreeing with me passed. I checked each new finding against the code:

1. **Critical, real but low impact:** routes that take no request body ignore a policy sent only in the body. Examples are the "cancel a response" route and the GET and DELETE routes. Headers are still refused there. The worst case is that a request asking for fewer attempts on a management call gets the normal retries. There is no data or security exposure.
2. **Warning, real, and the one that matters most:** under a policy, the first deployment tried can retry more times than the operator configured for it. For example, with `max_retries = 0`, fallback on and a two-attempt policy, a 503 is retried on the same deployment instead of falling back to the healthy one. That widens the operator's settings and changes routing, against the rule that callers can only tighten.
3. **Warning, minor:** when the server timeout fires, the log record says `cancelled` rather than `timeout`. The attempt count and policy in the record are correct.

**Decision needed:**
1. **Approve repair 6.** I'd recommend this. I'd sign one more budget amendment and fix findings 1 and 2, each with a test and a control, and record finding 3 as accepted, with the reason. Then I'd rerun the same five checks (build, scenario and control tests, existing chat tests, full proxy suite) and review once more. Each review round finds smaller problems, so I also suggest a stopping rule: if that review raises only cases no real caller would hit, I record them in a signed waiver and go on to close, rather than asking for a seventh repair.
2. **Close now** with these three findings recorded in a signed waiver. Finding 2 would ship as a known behaviour gap.

Nothing is committed, and `7322c04fe` is still unpushed. Details are in `execution.md` and `review/phase-diff-r3/` in the phase folder.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-07T23:13:52.208562Z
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
