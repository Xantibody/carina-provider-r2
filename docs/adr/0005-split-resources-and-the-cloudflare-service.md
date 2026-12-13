# 5. Split resources and the Cloudflare service

Date: 2026-12-14

## Status

Accepted

## Context

The provider will grow by resource type (`r2.Bucket`, then CORS, lifecycle, ...), each a set of calls to the same
Cloudflare API. Adding one should be a new file, not an edit across the old ones, and each resource's logic should be
testable without the network. Native tests cannot reach the real host transport (`wasi:http` exists only in the
component), and the Carina CLI refuses loopback destinations, so a fake has to be swapped in at the transport.

## Decision

Split the crate into three places, imported in one direction:

- `src/lib.rs`: `R2Provider`, the `CarinaProvider` the host calls. It reads the provider block, lists the schemas and
  hands each call to the resource it names.
- `src/resource/<type>.rs`: one file per resource type, holding its schema and the order of Cloudflare calls for each
  operation.
- `src/service/cloudflare.rs`: the Cloudflare REST API. It builds requests, authorizes them with the token, sends them
  through a `Transport` (the SDK's `wasi:http` in the component, a fake in tests), and turns the response envelope
  into values or provider errors.

`service/` never imports `resource/` or `R2Provider`. Code that knows neither Cloudflare nor Carina gets its own
module beside them when the first piece appears.

## Alternatives considered

- One module per operation (`create.rs`, `read.rs`, ...): rejected because a new resource would touch every file.
- A separate crate for the Cloudflare client, so the compiler enforces the direction: rejected for now; one consumer
  does not pay for a workspace, and a lint holds the rule.

## Consequences

- A resource's tests pass a fake transport and assert on the requests it receives.
- `src/service/cloudflare.rs` grows with every endpoint; split it by R2 noun (`cloudflare/bucket.rs`) when it does.

## Enforced by

`just check` -> `lint-layout`: "src/service must not import crate::resource or crate::R2Provider; take values as
arguments".
