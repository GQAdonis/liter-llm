---
type: SessionRecord
id: karpathy-session-3610c981a8a898bb
title: Karpathy session 3610c981a8a8
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-08T14:26:53.803934+00:00
created_at: 2026-12-08T14:26:53.803934+00:00
updated_at: 2026-12-08T14:26:53.803934+00:00
revision: 0
---

## Delta

Yes. We can fix everything in one batch and then do one run. The real problem is how I've been finding issues.

## Why the issues kept coming one at a time

Every round went the same way: review, fix what it found, run the tests, review again. That causes two problems:

1. **The reviewer only reports some of the issues each time.** A single review run lists a few issues, not all of them. Running it again on the same code would list different ones. I treated each report as if it were the full list.
2. **Each fix added new code to review.** The body check I added in repair 6 caused 3 of the 5 findings in this round. The reviewer was reacting to my previous fix as much as to the original feature.

So the review step kept turning up new findings, and each one cost a full repair round with its own budget amendment and test run.

## How to fix them all at once

**1. Collect every issue before fixing anything.** I'd run the reviewer several times on the current code without running any tests: 3 runs with the current reviewer model, plus 1–2 with a different model. Then I'd combine and de-duplicate the findings and add round 4's five. Reading and reviewing code without running it is allowed under the boundary rule. I'd keep going until a new review run finds nothing new, so we're working from the whole list.

**2. Sort the whole list once, and you decide once.** Each finding goes into one of three groups:
- **Fix now:** reachable by a real caller or a gap in a core test.
- **Fix anyway:** nearly free to fix.
- **Waive:** goes into a signed waiver.

You'd approve the whole list in one decision, not one finding at a time.

**3. Fix them all in one change, then run the tests once.** For the current five, that means:
- **#1:** drop the byte pre-scan and always check the parsed top-level JSON keys.
- **#2:** check for a policy in the body on the realtime route before accepting the WebSocket upgrade.
- **#3:** buffer only up to the size limit. A body over the limit gets forwarded unchanged instead of answered with 413.
- **#4:** cap retries at the smallest of the remaining budget, the operator's setting and the per-call setting.
- **#5:** rewrite the `allow_fallback` test so only that setting differs between the test and its control.

Each of these gets a test plus a control test. I'd then run the scenario tests, the control tests and the full proxy suite once, under a single signed amendment.

**4. Do one last review, limited to what the fixes changed.** It wouldn't review the whole feature again. Anything it finds that a real caller can't reach goes into the signed waiver under the stopping rule. Only a reachable bug in the new code would justify another repair.

**One change to how I write tests:** I'd run each new test once, right after writing it, before the batch run. Two of the past repair rounds were lost to mistakes in my own test setup. This changes the boundary method, so it needs your approval and would be recorded as a signed method decision.

## What I need from you

1. Approve the collect-everything step (step 1). It's review only; no tests run.
2. Approve the change to running each new test once when it's written, or tell me to keep strictly to running tests only at the boundary.

Once I have the combined list from step 1, I'll bring it back as one triage table for a single decision, and then do the repair in one pass.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-08T14:26:51.506883Z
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
