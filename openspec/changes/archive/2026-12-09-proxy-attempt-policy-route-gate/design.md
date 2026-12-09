## Context

See proposal.md. Entry points: `routes::dispatch` (`routes/mod.rs:83-99`), `first_client()` routes (`service_pool.rs:564-568`), realtime WebSocket, MCP tools (`mcp/tools.rs`). `ChatParams` has no `deny_unknown_fields` (`mcp/params.rs:5-6`).

## Decisions

- **One shared check.** A small helper decides whether a request carries a policy: either header present, or a JSON body / MCP arguments containing `max_attempts` or `allow_fallback`. HTTP routes call it first in each handler (or as a router-level middleware scoped to every non-chat route) and return 400 `attempt policies are not supported on this route`.
- **MCP:** add optional `max_attempts` / `allow_fallback` fields to `ChatParams` (and other model-calling tool params) solely to detect and refuse them, so they are never silently dropped.
- **Realtime:** check the upgrade request's headers before accepting the WebSocket.
- Alternative considered: enforce on MCP chat (it shares the chat stack). Deferred by operator decision.

## Risks / Trade-offs

- [A new route added later bypasses the check] → prefer one middleware over the non-chat routes over per-handler calls where the router layout allows it.
