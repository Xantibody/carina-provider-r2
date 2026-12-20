# 6. Delete only empty buckets

Date: 2026-12-14

## Status

Accepted

## Context

R2 deletes a bucket only when it holds no objects; otherwise `DELETE /r2/buckets/<name>` answers 409 with error code 10008. Emptying a bucket means listing and deleting its objects, either through the S3 API, which is another host and
needs the bucket's S3 credentials ([ADR 0004](0004-manage-buckets-before-s3-credentials.md) leaves those out), or
object by object through the REST API, while a provider call has to return quickly.

`aws.s3.Bucket` empties the bucket first when the resource sets `force_delete`. Carina also offers
`default_prevent_destroy`, which makes a user opt out before a resource can be destroyed.

## Decision

`r2.Bucket`'s delete sends one `DELETE` and never deletes objects. A bucket that still holds objects fails the apply
with a message that names the bucket and says to empty it first; `force_delete` changes nothing. A bucket already gone
(404) counts as deleted. The schema does not set `default_prevent_destroy`.

## Alternatives considered

- Empty the bucket when `force_delete` is set, as `aws.s3.Bucket` does: rejected for now, because it needs either the
  S3 credentials this provider does not manage or one request per object inside a call that must return quickly.
- Set `default_prevent_destroy`: rejected because R2 already refuses to delete a bucket that holds data, so the guard
  would only stand in the way of deleting an empty one.

## Consequences

- Destroying a bucket with data is two steps: empty it (dashboard, `wrangler`, an S3 client), then apply.
- A user who sets `force_delete` expecting the AWS behaviour gets the same refusal, with the message saying so.
- Emptying on `force_delete` can be added later without changing the schema.

## Enforced by

`just check` -> test `resource::bucket::tests::tells_to_empty_a_bucket_cloudflare_will_not_delete`.
