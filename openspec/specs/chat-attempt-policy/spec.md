# chat-attempt-policy Specification

## Purpose

TBD - created by archiving change proxy-chat-attempt-policy. Update Purpose after archive.

## Requirements

### Requirement: Requests without a policy are unchanged
The proxy SHALL handle a chat completion request that carries no attempt policy exactly as before this change: each deployment call may make up to the configured retries plus one attempt, routing advances as configured, and no attempt receipt headers are added.

#### Scenario: Ordinary request still uses configured retries
- **GIVEN** a model with one deployment, `max_retries = 3`, and an upstream that always answers HTTP 503
- **WHEN** a caller sends a chat completion request without an attempt policy
- **THEN** the upstream receives exactly 4 requests, the caller receives an error, and the response carries no `x-liter-llm-attempts` header

### Requirement: A caller can bound attempts for one request
The proxy SHALL accept an attempt policy on a chat completion request, given as headers `x-liter-llm-max-attempts` and `x-liter-llm-allow-fallback` or as body fields `max_attempts` and `allow_fallback`, and SHALL make at most `max_attempts` outbound requests to any upstream for that request, counting the initial attempt and every retry and fallback attempt together.

#### Scenario: Strict request against a failing upstream makes one attempt
- **GIVEN** a model with `max_retries = 3` and an upstream that always answers HTTP 503
- **WHEN** a caller sends a chat completion request with `x-liter-llm-max-attempts: 1` and `x-liter-llm-allow-fallback: false`
- **THEN** the upstream receives exactly 1 request, the caller receives the upstream's error status, and the response carries `x-liter-llm-attempts: 1`

#### Scenario: Body fields carry the same policy and are not forwarded
- **GIVEN** the same failing upstream
- **WHEN** a caller sends `"max_attempts": 1, "allow_fallback": false` in the JSON body instead of headers
- **THEN** the upstream receives exactly 1 request whose body contains neither `max_attempts` nor `allow_fallback`, and the response carries `x-liter-llm-attempts: 1`

#### Scenario: A budget larger than one is shared across deployments
- **GIVEN** a model group of two deployments under the `fallback` routing strategy, `max_retries = 3`, both answering HTTP 503
- **WHEN** a caller sends a chat completion request with `x-liter-llm-max-attempts: 2`
- **THEN** the two upstreams together receive exactly 2 requests and the response carries `x-liter-llm-attempts: 2`

### Requirement: Fallback can be disabled per request
The proxy SHALL call only the first selected deployment when a request's policy sets `allow_fallback` to false, and SHALL return that deployment's error to the caller.

#### Scenario: No fallback to a second deployment
- **GIVEN** a model group of two deployments under the `fallback` routing strategy, both answering HTTP 503
- **WHEN** a caller sends a chat completion request with `x-liter-llm-max-attempts: 1` and `x-liter-llm-allow-fallback: false`
- **THEN** the first deployment receives exactly 1 request, the second receives none, and the caller receives the first deployment's error status

### Requirement: Ambiguous failures end a policy request
Under an attempt policy, the proxy SHALL make no further upstream attempt after an attempt fails in a way that may have reached the upstream: a timeout after the connection opened, a network failure after the request may have been sent, or a stream that ends after it opened.

#### Scenario: Timeout after connect is not retried or failed over
- **GIVEN** an upstream that accepts the connection and answers later than the model's timeout
- **WHEN** a caller sends a chat completion request with `x-liter-llm-max-attempts: 3`
- **THEN** the upstream receives exactly 1 request, the caller receives a timeout error, and the response carries `x-liter-llm-attempts: 1`

#### Scenario: A stream cut after opening is not reconnected
- **GIVEN** an upstream that opens a chat stream, sends one chunk, then closes the connection without a final event
- **WHEN** a caller sends a streaming chat completion request with `x-liter-llm-max-attempts: 3`
- **THEN** the upstream receives exactly 1 request, the caller's stream ends with an error event, and the response carries `x-liter-llm-attempts: 1`

### Requirement: Policies above the operator ceiling are refused
The proxy SHALL reject with HTTP 400, before any upstream request, a chat completion request whose `max_attempts` exceeds the model group's ceiling: the configured retries plus one, times the number of deployments the routing strategy can try (all for `fallback` and `cost_based`, otherwise one).

#### Scenario: A value above the ceiling is refused
- **GIVEN** a model with one deployment and `max_retries = 3` (ceiling 4)
- **WHEN** a caller sends `x-liter-llm-max-attempts: 9`
- **THEN** the caller receives HTTP 400 naming the ceiling and the upstream receives no request

#### Scenario: Allowing fallback on a group that cannot fall back is accepted
- **GIVEN** a model with one deployment under the default routing strategy and an upstream that answers successfully
- **WHEN** a caller sends `x-liter-llm-max-attempts: 1` and `x-liter-llm-allow-fallback: true`
- **THEN** the request succeeds with `x-liter-llm-attempts: 1`

### Requirement: Malformed or conflicting policies are refused
The proxy SHALL reject with HTTP 400, before any upstream request, a chat completion request whose `max_attempts` is not a positive integer, whose `allow_fallback` is not a boolean, or whose header and body values differ.

#### Scenario: Malformed and conflicting values are refused
- **WHEN** a caller sends `x-liter-llm-max-attempts: 0`, or `x-liter-llm-max-attempts: abc`, or header `x-liter-llm-max-attempts: 1` with body `"max_attempts": 2`
- **THEN** each request receives HTTP 400 and the upstream receives no request

### Requirement: Policy requests carry a truthful receipt
For every chat completion request that carries an attempt policy, success or failure, streaming or not, the proxy SHALL report the applied policy in `x-liter-llm-attempt-policy` and the observed number of outbound upstream requests in `x-liter-llm-attempts`, and SHALL emit one structured record with the model, applied policy, observed attempts and outcome. Neither may contain request or response content or credentials.

#### Scenario: Strict success reports one attempt
- **GIVEN** an upstream that answers successfully
- **WHEN** a caller sends a chat completion request with `x-liter-llm-max-attempts: 1`
- **THEN** the caller receives the completion with `x-liter-llm-attempts: 1` and `x-liter-llm-attempt-policy` stating max_attempts=1, and the structured record contains the attempt count but not the prompt text or the upstream API key

#### Scenario: Strict streaming success reports one attempt
- **GIVEN** an upstream that streams a successful completion
- **WHEN** a caller sends a streaming chat completion request with `x-liter-llm-max-attempts: 1`
- **THEN** the stream response headers carry `x-liter-llm-attempts: 1` and the stream completes normally

### Requirement: Internal attempt tracking never reaches the upstream
The proxy SHALL NOT forward the caller's policy headers, the policy body fields, or any internal attempt-tracking header to an upstream provider.

#### Scenario: No proxy attempt headers upstream
- **WHEN** a caller sends a chat completion request with an attempt policy
- **THEN** the request the upstream receives carries no header whose name starts with `x-liter-llm-`
