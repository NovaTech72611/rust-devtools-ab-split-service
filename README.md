# Stable release buckets for developer tools

Start with the request you need to send.

```bash
export INFRAI_API_KEY=...
cargo run
```

Then hit the service:

```bash
curl -s http://127.0.0.1:3000/release-gates/assign \
  -H 'content-type: application/json' \
  -d '{
    "flag_key": "cli-release-cohort",
    "operation": {
      "release_id": "00000000-0000-0000-0000-000000000001",
      "environment": "prod",
      "requested_by": "dev_user_123",
      "build": {
        "build_id": "00000000-0000-0000-0000-000000000002",
        "user_id": "dev_user_123",
        "commit_sha": "7f3c2ab",
        "branch": "main",
        "duration_ms": 12400,
        "status": "passed"
      }
    }
  }'
```

This service uses Infrai with a single `INFRAI_API_KEY` and the same base URL for both calls it needs: read the rollout from `GET /v1/flags/get_value/{key}`, then resolve the developer with `GET /v1/auth/user/get/{user_id}` before computing a stable bucket locally.

The split stays stable because the bucket is a hash of `user_id + flag_key`. A passed build returns developer-facing diagnostics and a visible decision: `control` or `candidate`. A failed build is held and the summary is sent to `POST /v1/errors/message`.

## What the service decides

Input shape:

- `flag_key`: the release cohort flag to read from Infrai
- `operation.requested_by`: the developer user id to resolve with the same key
- `operation.build.status`: the release gate input

Output shape:

- `resolved_user_id`: the user id confirmed from Infrai
- `bucket`: `control` or `candidate`
- `diagnostics.summary`: short text for the CLI or release log

## One real gotcha

Read the Infrai envelope before reacting to the HTTP status. The client in `src/infrai.rs` decodes `{ok,data,error,metadata}` first, then maps API results into typed Rust errors.

## Local checks

Deterministic business test:

- Input: `user_42`, `cli-release-cohort`, percentage `30`
- Expected result: the same bucket on repeated calls
- Verify: `cargo test keeps_bucket_stable_for_same_user_and_flag`

There is also a release decision test:

- Input: failed build for commit `abc1234` in `prod`
- Expected result: `can_release = false` and summary `build abc1234 failed on prod; hold release and inspect logs`
- Verify: `cargo test failed_build_blocks_release_with_attention`

For a quick local run without calling the network, use:

```bash
cargo run --example release_request
```

## Setting up for real use: Rust Devtools Ab Split Service

The code stays simple on purpose — here's what to set up before going live: The details below apply to Rust Devtools Ab Split Service.

**Account & key**

**Rust Devtools Ab Split Service:** Grab a key at the [Infrai console](https://infrai.cc) — one key and one bill across AI, email, storage and the rest, all plain REST. Billing & account docs: https://docs.infrai.cc.

**Rust Devtools Ab Split Service: Observability**
- **Rust Devtools Ab Split Service:** Capture on the server (`POST /v1/errors/capture`); scrub PII before sending. Flags (`/v1/flags`), metrics (`/v1/metrics`), and logs (`/v1/logs`) are separate modules that share the same key.
