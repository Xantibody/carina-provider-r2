# 2. Manage R2 through the Cloudflare REST API

Date: 2026-12-14

## Status

Accepted

## Context

R2 has two APIs. The S3-compatible API (`<account>.r2.cloudflarestorage.com`) is signed with AWS SigV4 from an access
key pair. The Cloudflare REST API (`api.cloudflare.com/client/v4/accounts/{account_id}/r2/...`) takes a bearer API
token and covers bucket creation and deletion, the storage class, CORS, lifecycle, locks, event notifications and
custom domains.

Carina runs a provider as a sandboxed WebAssembly component. A third-party provider can send a request only after
authorizing it with material registered with the host, and the only such material outside the AWS world is a bearer
token (`GithubTokenMaterial`, named for GitHub but generic). The AWS world, which would bring SigV4, is reserved for
`carina-rs` providers. Each provider also declares the hosts it may reach, at build time.

## Decision

Call only the Cloudflare REST API, and declare `api.cloudflare.com` as the provider's single egress host.

## Alternatives considered

- The S3-compatible API: rejected because a third-party component cannot sign SigV4 requests, and it does not cover
  the R2-specific settings (location hints, jurisdictions, custom domains) anyway.
- Point `carina-rs/aws`'s `aws.s3.Bucket` at R2's S3 endpoint: rejected because that provider's egress is limited to
  `**.amazonaws.com`.

## Consequences

- One host, one credential type, one error envelope (`{success, errors, messages, result}`).
- The REST API sometimes reports a failure as HTTP 200 with `success: false`, so a response is judged by its body, not
  its status alone.
- The provider cannot read or write objects; Cloudflare's own bucket-scoped tokens work only with the S3 API.

## Enforced by

`export_provider!` in `src/main.rs` declares the egress host; the Carina host refuses any other destination at run
time.
