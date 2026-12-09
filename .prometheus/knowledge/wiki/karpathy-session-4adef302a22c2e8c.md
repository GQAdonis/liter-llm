---
type: SessionRecord
id: karpathy-session-4adef302a22c2e8c
title: Karpathy session 4adef302a22c
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-05T19:50:01.381566+00:00
created_at: 2026-12-05T19:50:01.381566+00:00
updated_at: 2026-12-05T19:50:01.381566+00:00
revision: 0
---

## Delta

Completed kbd-spec — issue-9-request-attempt-limits

The fix for issue #9 is now specified as three OpenSpec changes, and the acceptance contract is written. No code is written yet. The contract still needs your adoption before execution can start.

**The three changes** (all pass `openspec validate --strict`)
1. **`core-public-default-transport`:** one public constructor for the core crate's default HTTP transport, so the proxy can wrap it. This is the only core edit, and it's small enough to offer upstream.
2. **`proxy-chat-attempt-policy`:** the feature itself.
   - Callers send `max_attempts` and `allow_fallback` as `x-liter-llm-*` headers or as body fields; the body fields are stripped before parsing.
   - A value above the limit you chose, (`max_retries` + 1) × the deployments the routing strategy can try, gets a 400 before any upstream call. So do malformed values and header/body values that differ.
   - Retries and fallback share one budget, counted by the transport wrapper.
   - After a timeout or a stream that breaks mid-way, the proxy makes no further attempt.
   - Responses to policy requests carry `x-liter-llm-attempts` and `x-liter-llm-attempt-policy`, plus one log record with no prompts, completions or keys. Requests without a policy are unchanged.
3. **`proxy-attempt-policy-route-gate`:**
   - Every other route refuses a policy before calling upstream: embeddings, `/v1/responses`, files, batches, realtime and MCP. MCP chat currently drops unknown arguments silently, so a policy sent there would quietly vanish today.
   - This change also holds the end-of-phase task: write the integration tests and run them once.

**The acceptance contract** (`adopted-contract.json`)
- **Scenarios:** 20, including the issue's three cases:
  - a strict request against a 503 makes exactly 1 attempt;
  - an ordinary request with 3 retries still makes 4;
  - a timeout or a broken stream doesn't trigger a second attempt.
- **Cheat-proof oracles:** each count is read from the fake upstream's own request log, not the proxy's headers. Each scenario has a paired control that flips the expected result, so a proxy that ignores the policy, or a fixture that can't count, fails.
- **Checks:** the contract-lint script passes all 20 scenarios, and all 13 tasks are registered with the runtime.

**Not done**
- **Adversarial review is still pending.** The judge can't identify its own model (same skill-pack gap as before), and the spec packet builder didn't find the change files.
- **The contract isn't adopted.** Adopting it is your decision as owner; I haven't recorded it for you.

**Decision needed:** should I adopt the contract as written? That runs `kbd-contract-adopt.sh` against `.kbd-orchestrator/phases/issue-9-request-attempt-limits/adopted-contract.json` and binds it to the phase. Either way, the next step is `/kbd-plan issue-9-request-attempt-limits`.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-05T19:49:59.023362Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- .kbd-orchestrator/
- .prometheus/project.json
- openspec/changes/core-public-default-transport/
- openspec/changes/proxy-attempt-policy-route-gate/
- openspec/changes/proxy-chat-attempt-policy/
