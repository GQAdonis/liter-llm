---
type: SessionRecord
id: karpathy-session-c750ffc85db44116
title: Karpathy session c750ffc85db4
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-05T19:25:49.030987+00:00
created_at: 2026-12-05T19:25:49.030987+00:00
updated_at: 2026-12-05T19:25:49.030987+00:00
revision: 0
---

## Delta

Completed kbd-assess — issue-9-request-attempt-limits (step 0 of 0)

The assessment is written to `.kbd-orchestrator/phases/issue-9-request-attempt-limits/assessment.md`. Nothing is implemented yet and I ran no builds or tests; the build status is UNKNOWN until the end of the phase.

**What the code does today**
- **Retries:** the proxy gives every upstream client the global `max_retries` (default 3), so one request makes up to 4 calls. That matches the issue's observation.
- **Fallback multiplies it:** the `fallback` and `cost_based` routing strategies move on to the next deployment after any transient error, timeouts included. Each deployment then runs its own retries, so the worst case is deployments × 4. This also breaks the issue's rule against a hidden second attempt: the retry code refuses to resend a request that may have reached the server, but the router resends it anyway.
- **A per-call retry override already exists but isn't used:** `CallOptions.max_retries` overrides the client's retry count for one call. The proxy never sets it, and it only covers one deployment, not the whole request.
- **No way for a caller to send a policy:** the chat request body rejects unknown fields, so a new body field returns 400 unless the proxy strips it first.
- **No attempt count is recorded anywhere,** on success or failure.
- **Other entry points ignore any policy:** the MCP `chat` tool, `/v1/responses`, embeddings and the other routes would silently ignore it rather than refuse.
- **Not sources of extra calls:** the per-model `fallbacks` list and `auto_cycle` exist in config and code but aren't wired in.

**Decisions I need from you** (my recommendation in brackets)
1. **How callers send the policy:** request headers or a body field [headers].
2. **A caller asks for more than the operator allows:** reject or clamp [reject with 400].
3. **Where the operator's limit comes from:** existing config or a new setting [existing config for now].
4. **How the caller sees the result:** response headers, a log event, or both.
5. **MCP chat and `/v1/responses`:** enforce the policy or refuse it [refuse for now].
6. **Where to enforce the count:** a wrapper around each deployment in the proxy, a counting HTTP transport, or a shared budget in the core crate. Core changes conflict with every upstream merge, so I'd keep it in the proxy where possible.

**Gaps in the KBD process itself**
- **Adversarial review didn't run.** The installed skill pack doesn't define the function that identifies the reviewing model, so every run looks like the reviewer is the same model as the author. The review packet is saved for a rerun.
- **Method context reports "adopted contract unavailable".** That's expected until the plan stage records the adopted contract. The sycophancy score was 0.02, well clear of the 0.3 threshold.
- **The runtime projection still names `/kbd-assess` as next.** The audit log shows the assess stage completed, so that pointer is out of date.

I'd go with `/kbd-analyze issue-9-request-attempt-limits` next, since the enforcement point is a real design choice. If you want to settle the six decisions directly, go straight to `/kbd-plan`.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-05T19:25:47.480571Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- .kbd-orchestrator/
- .prometheus/project.json
