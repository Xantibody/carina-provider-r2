# 4. Manage buckets before S3 credentials

Date: 2026-12-14

## Status

Accepted

## Context

An application reaches one R2 bucket with an S3 access key pair: the ID of an API token restricted to that bucket,
and the SHA-256 of the token's value. Cloudflare returns the value once, when the token is created. Terraform has no
resource for this pair, and Cloudflare closed the request for one as not planned
(cloudflare/terraform-provider-cloudflare#6626); this is where the author's Terraform attempt stalled.

Carina would hit the same wall: an attribute the provider populates cannot be write-only, so the secret would be
stored in plain text in state.

## Decision

The first release manages `r2.Bucket` only. Bucket-scoped S3 credentials are created in the Cloudflare dashboard and
kept in a password manager until Carina can keep a provider-populated secret out of state.

## Alternatives considered

- Manage the credentials in the first release: rejected because the secret access key would sit in plain text in
  state, which then could not leave the author's machine.

## Consequences

- The first release solves less than the original problem; the credentials are a manual step, done once per bucket.
- The resource can be added without changing `r2.Bucket` once Carina supports it.

## Enforced by

Prose only.
