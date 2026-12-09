## 1. Public default-transport constructor

- [x] 1.1 Add a public constructor that returns the crate's default reqwest transport as `Arc<dyn HttpTransport>` from a `TransportConfig`, sharing the internal builder path; export it from the crate root. Verify: the proxy change (proxy-chat-attempt-policy 3.1) compiles against it at the phase boundary.
- [x] 1.2 Document the constructor (rustdoc) including the blocked-networks guard that still applies when a transport is supplied. Verify: rustdoc text present in the diff.

## Workflow follow-up

- Offer the constructor upstream as a separate PR branched from `upstream/main` (poly fmt / lint / commit; no AI attribution) after the phase closes.

Task model assignments: see `.kbd-orchestrator/phases/issue-9-request-attempt-limits/plan.md` → "TASK MODEL ASSIGNMENTS", rows keyed by change `core-public-default-transport` and the task numbers above.
