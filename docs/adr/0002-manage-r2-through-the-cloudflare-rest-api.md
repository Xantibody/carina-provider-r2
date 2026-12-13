# 2. Manage R2 through the Cloudflare REST API

Date: 2026-12-14

## Status

Accepted

## Context

R2 has two APIs. The S3-compatible API (`<account>.r2.cloudflarestorage.com`) is signed with AWS SigV4 from an access
key pair. The Cloudflare REST API (`api.cloudflare.com/client/v4/accounts/{account_id}/r2/...`) takes a bearer API
token and covers bucket creation and deletion, the storage class, CORS, lifecycle, locks, event notifications and
custom domains.

Carina runs a provider as a sandboxed WebAssembly component that declares, at build time, the hosts it may reach.
Since Carina v0.21.0 the host holds no service-specific credentials: a provider registers a secret with the host, which
masks it in diagnostics, and the SDK sends it as a bearer token or a named header. A request signed some other way,
such as SigV4, is signed by the provider itself.

## Decision

Call only the Cloudflare REST API, and declare `api.cloudflare.com` as the provider's single egress host.

## Alternatives considered

- The S3-compatible API: rejected because it does not cover the R2-specific settings (location hints, jurisdictions,
  custom domains), and it would add SigV4 signing and an S3 key pair on top of the API token those settings need.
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
