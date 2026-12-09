---
type: SessionRecord
id: karpathy-session-3535bd8dabc4f0fb
title: Karpathy session 3535bd8dabc4
tags:
- karpathy
- session-learning
sources:
- resource: session:88d3007f-05d9-4de5-9817-490d066deded
generated:
  by: pk/1.11.0
  at: 2026-11-16T11:19:15.520868+00:00
created_at: 2026-11-16T11:19:15.520868+00:00
updated_at: 2026-11-16T11:19:15.520868+00:00
revision: 0
---

## Delta

Those 3 failures also happen with the original script, so they predate my change. They're likely caused by the `python3` shim in this session. The groups B, C and D results are identical before and after.

Now I'm waiting for Kimi's streamed run before restarting the proxy.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 88d3007f-05d9-4de5-9817-490d066deded
- Captured: 2026-11-16T11:13:56.047037Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- crates/liter-llm-proxy/src/routes/chat.rs
- crates/liter-llm-proxy/src/routes/mod.rs
