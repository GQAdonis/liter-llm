---
type: SessionRecord
id: karpathy-session-623ccde9bf0acab6
title: Karpathy session 623ccde9bf0a
tags:
- karpathy
- session-learning
sources:
- resource: session:182f5625-3ad1-4293-a741-555e4bce6c56
generated:
  by: pk/1.11.0
  at: 2026-12-02T14:18:03.457149+00:00
created_at: 2026-12-02T14:18:03.457149+00:00
updated_at: 2026-12-02T14:18:03.457149+00:00
revision: 0
---

## Delta

The proxy is now running 2.8.0. It reports healthy and answers chat requests, except for the `gpt-5.4` and `gpt-5.5` models.

- **Build and install:** I built a release binary, checked it accepts your config with `config-check`, and swapped it into `~/.local/bin/liter-llm`. The old binary is saved as `~/.local/bin/liter-llm.2.6.0.bak`; it reported 2.6.0, not 2.7.2.
- **Restart:** I restarted the `ai.prometheus.liter-llm-api` service. It's now pid 86307, listening on `127.0.0.1:4000`.
- **Checks:** `/health` returns 200 and `/v1/models` lists 24 models. `k3` and `MiniMax-M3` answered real chat requests, both streamed and unstreamed.

**`gpt-5.4` and `gpt-5.5` return "Upstream rejected the request".** The fault is in the local service on `localhost:8181` that these models route to, not in 2.8.0. That service returns the same 400 when I call it directly with a minimal request and the gateway isn't involved. Its auth check says it's logged in, so the ChatGPT-plan backend behind it is refusing these models. Your config already notes `gpt-5.4` being rejected there, but `gpt-5.5` was recorded as working, so that part is new. It needs looking at in the `:8181` service, separately from this upgrade.

The MCP processes that were already running keep using the old 2.6.0 binary until their clients restart them. New ones will start on 2.8.0.

## Root Cause

No explicit root-cause section was captured; preserve this as a session record, not an inferred diagnosis.

## Corrective Actions

Review and promote only reusable findings.

## Session Metadata

- Harness: claude-code
- Session: 182f5625-3ad1-4293-a741-555e4bce6c56
- Captured: 2026-12-02T14:18:02.735295Z
- Project: /Volumes/T7/Projects/references/liter-llm

## Changed Paths

- No changed paths detected.
