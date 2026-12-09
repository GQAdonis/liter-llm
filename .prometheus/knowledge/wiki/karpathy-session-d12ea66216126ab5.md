---
type: SessionRecord
id: karpathy-session-d12ea66216126ab5
title: Karpathy session d12ea6621612
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-05T19:16:17.331542+00:00
created_at: 2026-12-05T19:16:17.331542+00:00
updated_at: 2026-12-05T19:16:17.331542+00:00
revision: 0
---

## Delta

Completed kbd-new-phase — issue-9-request-attempt-limits ready for /kbd-assess

I created the KBD phase `issue-9-request-attempt-limits` for [issue #9](https://github.com/GQAdonis/liter-llm/issues/9). I haven't investigated or changed any code yet.

**What the issue asks for:** a chat request through the proxy can make several upstream calls. With 3 retries configured, one request to an upstream returning HTTP 503 made 4 calls. The issue wants an opt-in, per-request limit with two settings:
- `max_attempts`, counting the first call.
- `allow_fallback: false`, so the proxy doesn't fall back to another route.

The limit must cover the proxy's routing, its fallbacks and the provider client's own retries together. Callers can only make the operator's limit stricter. Routes that can't enforce the limit must reject the request before calling upstream. Each request's record must show the limit applied and the number of calls made.

**The phase:**
- It's the first phase for this repo, so the script also created `.kbd-orchestrator/` with a minimal `project.json`.
- The goals in `.kbd-orchestrator/phases/issue-9-request-attempt-limits/goals.md` are the issue's acceptance criteria: one call for a strict request against the 503 test upstream, 4 calls when ordinary requests have 3 retries, no hidden second call after a timeout or a cut stream, and the limit and call count recorded.
- The phase is set to "ready for assessment".
- The OpenSpec refresh was skipped because this repo has no OpenSpec setup. It's a skip, not a failure, so nothing blocked the phase.

The issue links `crates/liter-llm-proxy/src/service_pool.rs`, lines 824–844, where the proxy passes its retry setting to the upstream client. That's where the assessment starts.

The new `.kbd-orchestrator/` files are untracked. Next step: `/kbd-assess issue-9-request-attempt-limits`.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-05T19:16:14.642299Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- .kbd-orchestrator/
