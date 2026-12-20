# carina-provider-r2

A [Carina](https://github.com/carina-rs/carina) provider that manages Cloudflare R2 buckets through the Cloudflare REST
API.

It manages one resource type, `r2.Bucket`. CORS, lifecycle rules, custom domains and the bucket-scoped S3 credentials
an application uses to read and write objects are not covered yet; create those in the Cloudflare dashboard
([ADR 0004](docs/adr/0004-manage-buckets-before-s3-credentials.md)).

Status: early; v0.1.0 is the first release. Every operation is tested against a fake Cloudflare API, and with Carina
v0.21.0 against a real account: creating a bucket, reading it back with no change planned, changing its storage class
in place, importing it, refusing to delete it while it holds an object, and deleting it once empty.

## Requirements

- Carina v0.21.0. Carina loads only providers built for its own protocol version, and this provider is built for
  protocol 30, the protocol of v0.21.0.
- A Cloudflare API token with the "Workers R2 Storage Write" permission on the account that holds the buckets. On the
  R2 dashboard's API tokens page this is "Admin Read & Write". "Object Read & Write" is not enough: it reaches the
  objects in a bucket, not the bucket itself.
- That account's ID: 32 hexadecimal characters, shown in the Cloudflare dashboard.

## Install

Name the provider in a `provider` block:

```crn
provider r2 {
  source     = 'github.com/Xantibody/carina-provider-r2'
  version    = '0.1.0'
  account_id = '<the 32 hex characters of the account ID>'
}
```

`version` installs the `.wasm` attached to the newest release that matches it. To try an unreleased commit, write
`revision = '<branch or commit>'` instead: it installs the component CI built when that commit was pushed to `main`,
which CI keeps for 90 days. To find that build, `carina init` needs `GITHUB_TOKEN` or a logged-in `gh`.

Then run `carina init`. It asks once, for this source, to let the provider reach `api.cloudflare.com` and to let Carina
read `CLOUDFLARE_API_TOKEN` for it. Where nothing can answer a prompt, such as CI, give that consent on the command
line:

```sh
carina init \
  --accept-egress github.com/Xantibody/carina-provider-r2 \
  --accept-credentials github.com/Xantibody/carina-provider-r2
```

## Provider block

| Attribute    | Required | Value                                                                              |
| ------------ | -------- | ---------------------------------------------------------------------------------- |
| `account_id` | yes      | The account ID. A public value: it shows in plans, so a reviewer sees the account. |
| `api_token`  | yes      | A secret: `env('NAME')`, or leave it out and Carina reads `CLOUDFLARE_API_TOKEN`.  |

Carina masks the token in its output, keeps it out of saved plans and `plan --json` (a saved plan records only the
variable's name), and stops before the provider starts when the variable is unset or empty. It refuses anything but
`env('NAME')` for the token, so the token cannot be written into a configuration file.

## `r2.Bucket`

```crn
let photos = r2.Bucket {
  name          = 'my-photos'
  storage_class = InfrequentAccess
}
```

| Attribute       | Kind                    | Values                                           | When it changes        |
| --------------- | ----------------------- | ------------------------------------------------ | ---------------------- |
| `name`          | required                | 3 to 63 lowercase letters, digits and hyphens    | the bucket is replaced |
| `jurisdiction`  | optional, `default`     | `default`, `eu`, `us`, `fedramp`, `fedramp_high` | the bucket is replaced |
| `location_hint` | optional, not read back | `apac`, `eeur`, `enam`, `weur`, `wnam`, `oc`     | the bucket is replaced |
| `storage_class` | optional, `Standard`    | `Standard`, `InfrequentAccess`                   | updated in place       |
| `location`      | set by Cloudflare       | the region Cloudflare placed the bucket in       |                        |
| `creation_date` | set by Cloudflare       | when the bucket was created                      |                        |

A name starts and ends with a letter or a digit, and is unique within its jurisdiction. Enum values are written as bare
identifiers, `storage_class = InfrequentAccess` or `jurisdiction = fedramp_high`; a quoted string is refused.
Cloudflare does not report `location_hint` back, so Carina compares it with the value it recorded when it created the
bucket; `location` reports where the bucket went.

A block without a `let` name also needs `jurisdiction` written out, even as `default`. Carina derives the address of an
unnamed resource from its identity, `jurisdiction` and `name`, and does not fill the identity in from a default.

Deleting a bucket succeeds only when it holds no objects. Empty it first, in the dashboard, with `wrangler` or with any
S3 client; `force_delete` does not empty it ([ADR 0006](docs/adr/0006-delete-only-empty-buckets.md)). A bucket already
deleted outside Carina counts as deleted.

## Import an existing bucket

Declare the bucket, then point an `import` block at it. The ID is `<jurisdiction>/<name>`:

```crn
let photos = r2.Bucket {
  name = 'my-photos'
}

import {
  to = r2.Bucket 'photos'
  id = 'default/my-photos'
}
```

`carina plan` shows the import, and `carina apply` records the bucket in state without changing it. Carina has no
`location_hint` on record for an imported bucket, so writing one after the import plans no change.

## Build from source

```sh
nix develop
just component
```

`just component` builds the component and prints its path. A configuration loads that build with
`source = 'file:///<absolute path to carina-provider-r2.wasm>'`; run `carina init` again after each rebuild.

## Development

`just check` runs what CI runs: formatting, lints, tests and the `wasm32-wasip2` build.
[docs/architecture.md](docs/architecture.md) maps the code, and [docs/adr/](docs/adr/) records why it has that shape.

## License

[MIT](LICENSE)
