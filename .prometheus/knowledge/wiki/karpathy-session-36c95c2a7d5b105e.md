---
type: SessionRecord
id: karpathy-session-36c95c2a7d5b105e
title: Karpathy session 36c95c2a7d5b
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-08T14:55:24.919141+00:00
created_at: 2026-12-08T14:55:24.919141+00:00
updated_at: 2026-12-08T14:55:24.919141+00:00
revision: 0
---

## Delta

The sweep is done, apart from one run that's still going. It found 8 more issues on top of round 4's five. I'd fix 6 of them and reject 2 after checking them against the code. That makes 11 fixes in one batch. Nothing was built or run; this was review only.

**How the sweep ran:** six review runs on the same unchanged code, each told to list every issue it could find:
- three with the usual reviewer model;
- one with DeepSeek;
- one with GPT-6.1-sol, standing in for GPT-5.5, which the gateway refused;
- one with Kimi k3.1-pro, which is still running after timing out once.

The runs stopped finding new issues quickly. Runs 2 and 3 of the usual model mostly repeated run 1, and GPT-6.1-sol found nothing. So I'm fairly confident this is close to the full list. I'll add Kimi's findings when it finishes.

**Fix (11 items: 8 change the proxy code, 3 change only tests):**

| # | Issue | Code or test |
|---|---|---|
| R4-1 | A policy field name written with JSON escape characters gets past the body check | Code |
| R4-2 | The realtime route doesn't check the request body for a policy | Code |
| R4-3 | A body over the size limit gets 413 on routes that ignore their body | Code |
| R4-4 | The retry cap doesn't take the smallest of all three limits | Code |
| R4-5 | The `allow_fallback` test doesn't isolate that setting | Test |
| S-1 | A request labelled `multipart/` skips the body check even on routes that never read uploads, like cancel. All three runs of the usual model found this one. | Code |
| S-2 | If the body can't be parsed (for example, nested too deeply), the check assumes there's no policy. I'd refuse instead when the body might contain a policy field. This shares a fix with R4-1. | Code |
| S-3 | The record test looks for the text `attempts=1`, which also matches `max_attempts=1`. It also doesn't check that exactly one record was written. | Test |
| S-4 | The Rust API accepts `max_attempts = 0` | Code |
| S-5 | No test covers an upstream stream that ends cleanly but early, without its final `[DONE]` marker. This could turn up a real gap in the code. | Test |
| S-6 | The two new public fields on `ChatParams` would break other people's Rust code that builds the struct by hand. The fields aren't needed, because the raw request is already refused. | Code |

**Reject (2 items; the code shows they don't hold):**
- **X-1: "A connection failure before sending should still allow fallback."** The HTTP client marks every non-timeout failure as "never reached the server". That includes a connection dropped after the request was sent (`crates/liter-llm/src/http/transport.rs:276`). So the code can't prove a failure happened before sending. Treating every failure as possibly delivered is what the contract requires.
- **X-2: "The new check applies a fixed 2 MiB limit."** The configured limit wraps all the routes (`routes/mod.rs:237`), so the check already uses it. The real limit issue is R4-3.

The full list with evidence is in `.kbd-orchestrator/phases/issue-9-request-attempt-limits/review/sweep-r5/triage.json`.

**Next step:** one signed amendment for repair 8 covering all 11 items. Each fix gets a test and a control test. Then one run of the scenario tests, the control tests and the full proxy suite. After that, one review limited to what these fixes changed, with the stopping rule applying to whatever it finds.

**Decisions I need:**
1. Approve this 11-fix, 2-reject list as the scope of repair 8.
2. The question from my last message is still open: may I run each new test once right after writing it, or should I keep strictly to running tests only at the boundary?

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-08T14:49:02.977733Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- No changed paths detected.
