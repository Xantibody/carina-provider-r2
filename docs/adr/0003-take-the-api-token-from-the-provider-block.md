# 3. Take the API token from the provider block

Date: 2026-12-14

## Status

Accepted

## Context

The Carina host gives a third-party provider no environment variables except `HOME` and `RUST_LOG`, and no files, so
the component cannot read `CLOUDFLARE_API_TOKEN` itself. Carina's author has said a third-party provider can take a
token as a provider block attribute today, as `api_token = env('CLOUDFLARE_API_TOKEN')`; `env()` is evaluated by the
CLI, which sees the user's environment. carina-provider-sakura takes its token the same way.

The cost: a provider block value is public data to Carina. It is written in plain text into saved plans
(`carina plan --out`) and `carina plan --json`, and `secret()` is rejected in provider blocks. carina-rs/carina#4737
(design decided 2026-12-13, not implemented) adds secret provider attributes with consented default variable names.

## Decision

Take `account_id` and `api_token` as required provider block attributes. Register the token with the host as bearer
material right after `initialize` receives it, so the host masks it in diagnostics, and authorize every request with
it.

## Alternatives considered

- Wait for carina-rs/carina#4737: rejected because nothing else blocks the provider, and adopting it later is a
  provider change, not a user-visible one beyond dropping the `env()` line.
- A wrapper command that runs `carina` with the token (carina-provider-sakura's `carina-sakura`): rejected because a
  Cloudflare API token needs no exchange; the wrapper would only move the same value.

## Consequences

- The README warns that saved plans and `plan --json` contain the token, and that the token should be limited to
  "Workers R2 Storage Write" on one account.
- When #4737 lands, `api_token` becomes a secret attribute defaulting to `CLOUDFLARE_API_TOKEN`; that needs a new
  release built against the new protocol.

## Enforced by

`just check` -> test `tests::refuses_to_initialize_without_an_attribute_naming_it`: `initialize` refuses a block
without either attribute and names it. `carina validate` cannot catch a missing one, because Carina drops a value
that comes from `env()` until it evaluates it (test
`tests::accepts_a_provider_block_whose_values_carina_has_not_evaluated_yet`).
