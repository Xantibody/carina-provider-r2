# 1. Cover only Cloudflare R2

Date: 2026-12-14

## Status

Accepted

## Context

The provider exists to manage the R2 bucket that one of the author's scheduled jobs writes to. Writing it with
Terraform turned out to be harder than the bucket deserved, so the author wants Carina to manage it instead. Carina
has no Cloudflare provider; anyone can publish one from a GitHub repository, but only `carina-rs` publishes to the
official registry today.

Cloudflare's API covers far more than R2 (Workers, DNS, D1, Queues, ...). A provider named after Cloudflare would read
as a promise to cover it, and would be confusing next to an official Cloudflare provider if `carina-rs` ever writes
one.

## Decision

Name the provider `r2` and manage only R2: buckets first, then their settings (CORS, lifecycle, ...) and the
credentials an application uses to reach one bucket. Resource types are written `r2.<Type>`, such as `r2.Bucket`.

## Alternatives considered

- Name it `cloudflare` and write resources as `cloudflare.r2.Bucket`: rejected because it claims a scope the author
  does not intend to maintain.

## Consequences

- The name says what the provider covers, and the repository stays small enough for one person to keep up with
  Carina's protocol upgrades.
- Managing another Cloudflare product with Carina needs another provider.

## Enforced by

Prose only.
