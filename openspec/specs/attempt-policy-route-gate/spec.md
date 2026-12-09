# attempt-policy-route-gate Specification

## Purpose

TBD - created by archiving change proxy-attempt-policy-route-gate. Update Purpose after archive.

## Requirements

### Requirement: Entry points that cannot enforce a policy refuse it
The proxy SHALL refuse, before any upstream request, a request to any entry point other than chat completions that carries an attempt policy, and SHALL handle requests without a policy on those entry points unchanged.

#### Scenario: Embeddings request with a policy is refused
- **GIVEN** an embeddings model backed by an upstream
- **WHEN** a caller sends an embeddings request with `x-liter-llm-max-attempts: 1`
- **THEN** the caller receives HTTP 400 stating that the route does not support attempt policies, and the upstream receives no request

#### Scenario: Responses API request with a policy is refused
- **WHEN** a caller with the master key sends a `/v1/responses` request with `x-liter-llm-max-attempts: 1`
- **THEN** the caller receives HTTP 400 and the upstream receives no request

#### Scenario: MCP chat call with a policy argument is refused
- **WHEN** an MCP client calls the `chat` tool with arguments including `"max_attempts": 1`
- **THEN** the tool call returns an error stating that attempt policies are not supported on this entry point, and the upstream receives no request

#### Scenario: Requests without a policy are unaffected
- **WHEN** a caller sends an embeddings request without any attempt-policy header or field
- **THEN** the request reaches the upstream and succeeds as before
