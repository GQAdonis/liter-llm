---
type: SessionRecord
id: karpathy-session-fa0df7558abd9dd7
title: Karpathy session fa0df7558abd
tags:
- karpathy
- session-learning
sources:
- resource: session:182f5625-3ad1-4293-a741-555e4bce6c56
generated:
  by: pk/1.11.0
  at: 2026-12-02T13:22:35.665595+00:00
created_at: 2026-12-02T13:22:35.665595+00:00
updated_at: 2026-12-02T13:22:35.665595+00:00
revision: 0
---

## Delta

I merged upstream v2.8.0 (146 commits) into local `main` as commit `9033bdf26`, and the fork's own features survived. I haven't pushed it to `origin` yet.

**Tests:**
- **Core crate** (`cargo test -p liter-llm --features full`): 2,630 passed, 9 failed. All 9 are live calls to real provider APIs that fail on your accounts, not on the code: Google returns 403, Bedrock says the security token is invalid, and OpenAI has no credits left. The same accounts failed this way after the last merge.
- **Proxy** (`cargo test -p liter-llm-proxy`): 432 passed, none failed.
- **Clippy** with `-D warnings` on both crates: clean.

**Conflicts (four files):**
- **`crates/liter-llm/Cargo.toml`:** I kept the fork's hardcoded versions and copied in upstream's dependency changes by hand, including the version bump to 2.8.0. `scripts/check_vendored_deps.py` confirms they're in sync with the workspace.
- **`lib.rs`:** kept the fork's SSE exports and added upstream's new transport exports.
- **`client/mod.rs`:** upstream now has its own way to plug in your own HTTP client.
  - `DefaultClient::with_http_client` still exists, but it's now a thin wrapper over upstream's version.
  - The fork's stricter chat-stream parser still handles SSE streams. It now runs through upstream's transport and uses upstream's stall timeout for streams.
  - One behaviour change: upstream refuses to build a client that combines `blocked_networks` with a host-supplied client, and the fork path now follows that rule.
- **Proxy `routes/chat.rs`:** kept both the fork's model-tagged failure logging and upstream's forced usage reporting on streams, which per-key token limits rely on.

**Fixes beyond the conflicts, all found by tests:**
- **Error fields:** three fork-only DashScope error constructors didn't set upstream's new `upstream` field, which stopped the build.
- **Vertex Claude streams:** upstream now sends Claude-on-Vertex through the Anthropic format, so the fork's parser has to look for Anthropic's end-of-stream event there, not Gemini's.
- **Base-URL wrapper:** the wrapper used when `base_url` overrides a provider wasn't passing the fork's end-of-stream setting through. That bug predated this merge.
- **Error wording:** a custom provider named `ollama` now gets the generic "stream ended" error rather than one naming the provider. Upstream's tests require this.
- **Gemini pricing test:** upstream's models.dev catalog sync dropped Vertex pricing for Gemini 2.5 Flash and Flash-Lite. I changed the fork's attribution test to compare the two price lookups instead of requiring a price; it still checks which model is reported.

Your uncommitted `.prometheus` wiki edits are left out of the commit. I updated the memory note on syncing with upstream to cover the new transport layer.

Should I push `main` to `origin`?

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 182f5625-3ad1-4293-a741-555e4bce6c56
- Captured: 2026-12-02T13:22:33.134076Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- No changed paths detected.
