# http-transport Specification

## Purpose

TBD - created by archiving change core-public-default-transport. Update Purpose after archive.

## Requirements

### Requirement: The default transport is publicly constructible
The library SHALL let a caller construct the default HTTP transport from a transport configuration, as a shareable transport value that can be wrapped and passed back through the client builder's unary and streaming transport options.

#### Scenario: A wrapped default transport behaves like the built-in one
- **GIVEN** a client built with a caller-supplied transport that delegates every request to the publicly constructed default transport
- **WHEN** the client sends a chat request to an HTTP upstream
- **THEN** the upstream receives the request and the client returns the upstream's response exactly as a client using its built-in transport would

#### Scenario: Supplying a transport keeps the blocked-networks guard
- **GIVEN** a client configuration that sets blocked networks and also supplies a transport
- **WHEN** the client is built
- **THEN** construction is refused as it is today, so wrapping the default transport cannot bypass the outbound-network policy
