---
type: SessionRecord
id: karpathy-session-add814e060de40f2
title: Karpathy session add814e060de
tags:
- karpathy
- session-learning
sources:
- resource: session:88d3007f-05d9-4de5-9817-490d066deded
generated:
  by: pk/1.11.0
  at: 2026-11-16T09:10:21.286776+00:00
created_at: 2026-11-16T09:10:21.286776+00:00
updated_at: 2026-11-16T09:10:21.286776+00:00
revision: 0
---

## Delta

Everything is done: the proxy runs 2.7.2, and T7 now has 382 GB free, up from 132 GB.

**Tests on the merge:** 2,242 passed. The only failures were 9 tests that call real provider APIs with your keys:
- **Google and Bedrock:** the same account problems as last time.
- **OpenAI:** new; the API says "You have no credits remaining", so the account needs topping up.

The ollama test that was failing before the last merge passes now.

**Binary and launch agent:** your launch agent had been reconfigured since last session (the plist dates from Nov 6). It no longer sets `LITER_LLM_BIN`, so my old setting was gone. It now runs your skill pack's `liter-llm-api-launch.sh`, which starts `~/.local/bin/liter-llm` on 127.0.0.1 only. So I replaced that file instead of editing the plist:
- `~/.local/bin/liter-llm` now reports 2.7.2. A copy is also at `~/.local/libexec/liter-llm/liter-llm-2.7.2-80e2f585c`.
- Your proxy config validates on 2.7.2.
- I restarted the agent. The old process shut down cleanly, all three health endpoints return 200, and it lists the same 18 models as before.
- To roll back, copy `~/.local/libexec/liter-llm/liter-llm-2.6.0-local-bin-backup` over `~/.local/bin/liter-llm` and restart the agent.

That same file is what every `liter-llm mcp` server on your PATH runs. The ones already running keep 2.6.0 until they restart; new ones start on 2.7.2.

**Disk cleanup:**
- **This repo:** `cargo clean` removed 9 GB.
- **Other projects:** I deleted 32 build folders from the shared cache under `/Volumes/T7/rust/cargo-build`. Each one either belonged to a project that no longer exists on disk or hadn't been used since before Nov 9. The largest were from a librefang worktree, the agent runtime, and `know-me-system/rust`; those projects will just do a full rebuild next time.

I kept 7 recent folders, 45 GB in total:

| Project | Size | Last used |
|---|---|---|
| `librefang-wt-upstream-sync` | 34 GB | Nov 13 |
| `librefang-wt-upstream-8707` | 6.1 GB | Nov 14 |
| `know-meet` (rust-analyzer is using it now) | 2.7 GB | Nov 13 |
| `know-meet/crates/gen-ui-ffi` | 1.3 GB | Nov 12 |
| `know-meet` tauri-shell spike | 871 MB | Nov 11 |
| `hybrid-mobile-architecture-src` knowme-builder | 114 MB | Nov 9 |
| liter-llm (now empty) | — | Nov 16 |

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 88d3007f-05d9-4de5-9817-490d066deded
- Captured: 2026-11-16T08:43:06.642173Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- No changed paths detected.
