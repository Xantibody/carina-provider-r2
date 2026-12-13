# Architecture

## Overview

carina-provider-r2 is a [Carina](https://github.com/carina-rs/carina) provider that manages Cloudflare R2 buckets.
It is a `wasm32-wasip2` component: the Carina CLI installs it from this repository's GitHub releases, loads it into a
sandbox, and calls `read`, `create`, `update` and `delete` for each `r2.*` resource in a plan. The component turns each
call into requests to the Cloudflare REST API at `api.cloudflare.com`, and nothing else.

## Codemap

An arrow means "calls". The host and Cloudflare are outside the repository.

```mermaid
flowchart LR
  host["Carina CLI (host)"]
  subgraph component [carina-provider-r2]
    main["src/main.rs"]
    provider["src/lib.rs (R2Provider)"]
    resource["src/resource/"]
    service["src/service/cloudflare.rs"]
  end
  cloudflare["api.cloudflare.com"]
  host --> main
  main --> provider
  provider --> resource
  resource --> service
  service --> cloudflare
```

- `src/main.rs`: the component entry. On `wasm32` it exports `R2Provider` with its egress host and the token's default
  variable; nothing else.
- `src/lib.rs`: `R2Provider`, the `CarinaProvider` the host calls. Reads the provider block, lists the schemas, hands
  each call to the resource type it names.
- `src/resource/`: one file per resource type (`bucket.rs` for `r2.Bucket`), holding its schema and which Cloudflare
  calls each operation makes, in what order.
- `src/service/cloudflare.rs`: the Cloudflare REST API. Builds and authorizes requests, sends them through a
  `Transport`, and turns the `{success, errors, result}` envelope into values or provider errors.

## Rules

| Rule                                                                                            | Enforced by                                                                                         | Instead, do                                                                                          | Decided in                                                     |
| ----------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `src/service/` never imports `crate::resource` or `R2Provider`                                  | `just check`: `lint-layout`                                                                         | Take the value as an argument                                                                        | [0005](adr/0005-split-resources-and-the-cloudflare-service.md) |
| The component reaches only `api.cloudflare.com`                                                 | `export_provider!` egress in `src/main.rs`; the Carina host refuses other hosts                     | Add an R2 endpoint under the same host                                                               | [0002](adr/0002-manage-r2-through-the-cloudflare-rest-api.md)  |
| No `print!`/`eprint!`, `std::env::var*` or `std::thread::sleep`: the sandbox makes them useless | `just check`: clippy `disallowed_macros` / `disallowed_methods` (`clippy.toml`)                     | Report through `ProviderDiagnostics`; take settings from the provider block; return a pending result | —                                                              |
| Lint suppressions carry a reason                                                                | `just check`: clippy `allow_attributes`, `allow_attributes_without_reason`, `lint-rust-inner-allow` | `#[expect(<lint>, reason = "HACK(<issue URL>): <why>")]`                                             | —                                                              |
| A test is never ignored for flakiness                                                           | `just check`: `lint-rust-ignore`                                                                    | Fix or delete it; an environment it cannot run in: `#[ignore = "HACK(<issue URL>): <environment>"]`  | —                                                              |
| Workflows pin actions by SHA and never splice `${{ }}` into scripts                             | `just check`: zizmor (`lint-actions`)                                                               | Pin `uses:` to a commit SHA with the version beside it; pass values through `env:`                   | —                                                              |
| ADR files are `NNNN-kebab-title.md`, numbers unique                                             | `just check`: `lint-adr`                                                                            | Take the next free number                                                                            | —                                                              |

## Cross-cutting concerns

- Settings: the provider block's `account_id` and `api_token`. `api_token` is a secret attribute that Carina reads from
  `CLOUDFLARE_API_TOKEN` when the block leaves it out. The component reads no environment variables and no files; the
  Carina host gives it neither ([0003](adr/0003-take-the-api-token-from-the-provider-block.md)).
- Endpoints: there is no base-URL setting. The egress host is fixed when the component is built and the host refuses
  loopback addresses, so a local stand-in cannot be reached from the CLI; tests swap the `Transport` instead.
- Tests: next to the code they test, as `#[cfg(test)] mod tests`. Resource tests pass a fake `Transport` and assert on
  the requests it receives. Checking convergence against real Cloudflare (apply, then an empty plan) is a manual run.
- Errors: a definite 4xx means nothing was created; a transport failure after sending, or a 5xx, means the outcome is
  unknown, and the create verdict says so.

## Decisions

Why the provider has this shape is recorded in [`adr/`](adr/), one decision per file, numbered in the order they were
made. This page states the current shape; when an ADR changes a rule above, update the row in the same commit.

## Glossary

- **host**: the Carina CLI process that loads the component and calls it.
- **egress**: the hosts a component declares at build time; the host refuses any other destination.
