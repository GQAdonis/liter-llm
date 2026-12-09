---
type: SessionRecord
id: karpathy-session-51fde58dc92289e3
title: Karpathy session 51fde58dc922
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-05T20:25:09.744072+00:00
created_at: 2026-12-05T20:25:09.744072+00:00
updated_at: 2026-12-05T20:25:09.744072+00:00
revision: 0
---

## Delta

I've written the code for issue #9 and run the boundary checks once. The result is a FAIL: 1 of the 20 scenarios passed and 19 failed. The failures come from a mistake in my test setup, not in the attempt-limit code. Fixing them needs your go-ahead for a repair run.

**What's built:**
- **Per-request limits on chat:** callers can send `max_attempts` and `allow_fallback` as headers or body fields. The limit is one budget shared across routing, fallback and retries, and it can only tighten what you configure.
- **Uncertain failures stop:** after a timeout, a failure that may have reached the provider, or a broken stream, the proxy makes no further attempts.
- **Receipts:** policy requests get `x-liter-llm-attempts` and `x-liter-llm-attempt-policy` response headers, plus one log record with no prompts or keys.
- **Refusals before any upstream call:** a policy sent to any route other than chat completions, to the MCP `chat` tool, or to a pool built by a custom client factory gets a 400.
- **Tests:** `crates/liter-llm-proxy/tests/attempt_policy_integration.rs` has one test per scenario, each paired with an `nc_` control.

**What the run showed:**
- **Passing commands:**
  - The build and the core streaming tests.
  - The existing chat suite, with every client now going through the new attempt-counting wrapper.
  - Both blocked-networks tests (TRN-002 is the scenario that passed).
- **Failing commands:** the new test file and the full proxy test suite. The failing commands printed more than the session keeps, so the middle of their logs was lost. The full suite's tail is missing, so I can't list every test that failed there. The part that survived shows no failure outside the new test file.
- **Cause:** the proxy server blocks private and loopback addresses by default, as a guard against requests to internal networks. My test servers listen on 127.0.0.1, so the proxy refused all of them. Every call returned 502 and the test servers logged zero requests, including the control tests that send no policy at all. Blocking those addresses is the intended production behaviour. My test setup should have turned the guard off, as the existing test at `crates/liter-llm-proxy/src/lib.rs:853` does.
- **Why the 6 refusal tests don't count:** those tests passed (the 400 refusals), but their controls failed. The upstream was unreachable either way, so the run can't show that the refusal is what stopped the call. I recorded them as FAIL.

Per the method, the code review and the close, verify and archive steps don't run after a FAIL. The execute stage stays open.

**The repair I'd make (test files only):**
- Add `[security] outbound_policy = "off"` to the test config.
- In the MCP test helper, turn the guard off directly, since that path doesn't go through the proxy server.
- Rerun only the new test file and its controls, the chat suite (for TRN-001) and the full proxy suite.

This uses 1 of the contract's 2 repair attempts.

**Two things need you:**
1. **Repair:** should I go ahead with that repair, or close the phase as unmet?
2. **Contract flag:** the step that marks the contract "implementation complete" needs a manifest signed with your SSH key. I put the original contract back rather than sign it for you; it didn't block the run.

I recorded the B4 authorization under the name "operator", taking your `/kbd-execute` command as approval.

Nothing is committed. The results, logs and execution notes are in `.kbd-orchestrator/phases/issue-9-request-attempt-limits/`, in `boundary-results.json`, `evidence/` and `execution.md`.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-05T20:25:08.706095Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- crates/liter-llm-proxy/src/lib.rs
- crates/liter-llm-proxy/src/mcp/params.rs
- crates/liter-llm-proxy/src/mcp/tools.rs
- crates/liter-llm-proxy/src/routes/chat.rs
- crates/liter-llm-proxy/src/routes/mod.rs
- crates/liter-llm-proxy/src/service_pool.rs
- crates/liter-llm/src/client/mod.rs
- crates/liter-llm/src/lib.rs
- .kbd-orchestrator/
- .prometheus/project.json
- crates/liter-llm-proxy/src/attempt_policy.rs
- crates/liter-llm-proxy/tests/attempt_policy_integration.rs
- openspec/changes/core-public-default-transport/
- openspec/changes/proxy-attempt-policy-route-gate/
- openspec/changes/proxy-chat-attempt-policy/
