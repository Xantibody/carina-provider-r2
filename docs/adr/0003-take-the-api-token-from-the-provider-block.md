# 3. Take the API token from the provider block

Date: 2026-12-20

## Status

Accepted

## Context

The Carina host gives a third-party provider no environment variables except `HOME` and `RUST_LOG`, and no files, so
the component cannot read `CLOUDFLARE_API_TOKEN` itself. The CLI, which sees the user's environment, evaluates the
provider block and passes its values to `initialize`.

A plain provider block attribute is public data to Carina: written as `api_token = env('CLOUDFLARE_API_TOKEN')`, the
token lands in plain text in saved plans (`carina plan --out`) and in `carina plan --json`. Since Carina v0.20.0
(carina-rs/carina#4737) a provider can declare a configuration attribute secret instead. The user supplies it only as
`env('NAME')`; Carina masks it in its output, keeps only the variable name and a hash in saved plans, and stops before
the provider starts when the variable is unset or empty. The provider can also declare default variable names, which
Carina reads when the attribute is left out, once the user consents at `carina init`.

## Decision

Take `account_id` as a public provider block attribute and `api_token` as a required secret attribute whose default
variable is `CLOUDFLARE_API_TOKEN`. Register the token with the host right after `initialize` receives it, so the
host masks it in diagnostics, and send it as a bearer token on every request.

## Alternatives considered

- A plain `api_token` attribute set with `env('CLOUDFLARE_API_TOKEN')`, the only way before Carina v0.20.0: rejected
  because saved plans and `plan --json` would carry the token in plain text.
- A secret `account_id` with a default variable too: rejected because an account ID is not a credential, and as a
  public value it shows in the plan, where a reviewer can see which account a change goes to.
- A wrapper command that runs `carina` with the token (carina-provider-sakura's `carina-sakura`): rejected because a
  Cloudflare API token needs no exchange; the wrapper would only move the same value.

## Consequences

- `carina init` asks once to let Carina read `CLOUDFLARE_API_TOKEN`; a run without a terminal passes
  `--accept-credentials <source>`.
- The provider loads only in a Carina that speaks protocol 30 (v0.21.0); each protocol bump needs a rebuild and a
  release.
- The README says the token should be limited to "Workers R2 Storage Write" on one account.

## Enforced by

`just check` -> test `tests::declares_the_api_token_secret_and_the_account_id_public`: the token is a required secret,
so Carina refuses to start the provider without it. Test `tests::refuses_to_initialize_without_an_attribute_naming_it`:
`initialize` refuses a block without either attribute and names it. `carina validate` cannot catch a missing
`account_id`, because Carina drops a value that comes from `env()` until it evaluates it (test
`tests::accepts_a_provider_block_whose_values_carina_has_not_evaluated_yet`).
