## Context

See proposal.md (Why). `DefaultClient` builds a `ReqwestTransport` internally when no transport is supplied. The type and its constructor are `pub(crate)`.

## Goals / Non-Goals

- Goal: one public constructor with the same reqwest client construction the crate uses internally.
- Non-goal: changing the transport trait, retry logic, or any default.

## Decisions

- **Expose a function, not the struct.** A free function (for example `liter_llm::http::default_transport(&TransportConfig) -> Result<Arc<dyn HttpTransport>>`) keeps `ReqwestTransport` private, so upstream keeps freedom to change it. Alternative: make `ReqwestTransport` and `new` public; rejected because it widens the API more.
- **Reuse the existing reqwest builder path** the client uses for its own transport, so timeouts, redirects and TLS match.

## Risks / Trade-offs

- [Upstream divergence] → Keep the change to one function plus an export, and offer it upstream after this phase.
- [Feature gating] → The constructor exists only under the features that build `ReqwestTransport` (`native-http` / `wasm-http`).
