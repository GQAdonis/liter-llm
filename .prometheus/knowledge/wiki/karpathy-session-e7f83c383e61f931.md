---
type: SessionRecord
id: karpathy-session-e7f83c383e61f931
title: Karpathy session e7f83c383e61
tags:
- karpathy
- session-learning
sources:
- resource: session:842c33c7-3305-4f57-942e-8830be3c0fb5
generated:
  by: pk/1.11.0
  at: 2026-12-05T19:13:46.259421+00:00
created_at: 2026-12-05T19:13:46.259421+00:00
updated_at: 2026-12-05T19:13:46.259421+00:00
revision: 0
---

## Delta

I merged upstream v2.9.0 into local `main` as commit `7322c04fe`. It isn't pushed yet.

**Conflicts:** git found none in the files themselves. There was one it couldn't see: the fork hardcodes the core crate's version in `crates/liter-llm/Cargo.toml`, and upstream raised the workspace version to 2.9.0. I bumped it from 2.8.0 to 2.9.0, the fork's version check (`check_vendored_deps.py`) now passes, and `Cargo.lock` shows 2.9.0.

**What came in:** 19 upstream commits, covering 2.8.1 and 2.9.0:
- Intel macOS support is dropped (#635). No fork code depended on it.
- An Ollama fix (#633): tool results now take their names from the latest matching tool call.
- Vertex Gemini models are now priced using the Google catalog entries.
- Swift binding regenerations and two model catalog updates.

**Your fork's features:** none of the fork's own files were touched. The upstream changes to Ollama and cost don't overlap with fork code.

**Checks run:**
- The core crate, proxy and CLI build.
- 55 Ollama tests passed, along with 19 stream-termination tests (these cover the fork's streaming parser), 4 catalog tests and 95 cost tests.
- I didn't run the full test suite or build the language bindings.

`main` is now 93 commits ahead of upstream and 0 behind. Say "push" when you want it on `origin`.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 842c33c7-3305-4f57-942e-8830be3c0fb5
- Captured: 2026-12-05T19:13:43.701675Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- No changed paths detected.
