# Laravel Rust vs plain Axum + SQLx

Laravel's [framework benchmark](https://laravel.com/blog/laravel-rust-benchmark) compares
Laravel Rust with Laravel PHP, Rails, Django, Rocket and Beego. Laravel Rust runs on Axum,
Tokio and SQLx, but a plain Axum app is not in the comparison. This repo adds one and runs
both through the same k6 workload.

## What is compared

| App | What it is |
| --- | --- |
| `chirp-laravel-rust` | The `laravel-rust` app from [Laravel's benchmark repo](https://github.com/laravel/laravel-framework-benchmarking-2026), unchanged, at commit `c506879`. |
| `chirp-axum-sqlx`, `QUERY_MODE=same` | [`axum-sqlx/`](axum-sqlx/): the same API written directly on Axum + SQLx, with no framework. Sends the same three SQL statements per page that Laravel Rust sends. |
| `chirp-axum-sqlx`, `QUERY_MODE=join` | Same app, with one JOIN instead of the separate authors query. |

Kept equal on purpose:

- Same crate versions Laravel Rust locks: axum 0.8.9, tokio 1.54.1, sqlx 0.9.1, serde_json 1.0.154.
- Same compiler (Rust 1.99.1), same release profile (`lto = "thin"`, `codegen-units = 1`), same Dockerfile.
- Same MySQL database, same data (10 authors, 200 chirps), same pool size (20).
- Same JSON: the Axum app's responses match Laravel Rust's byte for byte on every route.

Not equal: Laravel Rust also sends CORS, security and request-id headers on every response.
The Axum app does not. That is part of what the framework adds.

## How it runs

Everything runs in Docker. The app gets one pinned core and 4 GiB, like the 1 vCPU / 4 GiB
replica in the official test. MySQL and k6 get their own cores.

```sh
bench/setup.sh   # clone Laravel's repo, build both images, start and seed MySQL
bench/all.sh     # 6 ramps in alternating order + 3 steady runs, then scores
```

Core assignment defaults to app `0`, MySQL `1-3`, k6 `4-9`. Override with `APP_CPUS`,
`DB_CPUS` and `K6_CPUS` on machines with fewer cores.

## Changes to the official k6 script

[`bench/benchmark.local.js`](bench/benchmark.local.js) is Laravel's `k6/benchmark.js` with two
marked changes:

1. A `custom` profile with a configurable RPS range. On one fast core both Rust apps pass the
   official 2,000 RPS ceiling, so the official ramp cannot tell them apart.
2. The gzip check can be turned off. On Laravel Cloud the edge compresses responses, not the
   app, and there is no edge here.

Request mix, checks, VU limits and timeouts are untouched.

## Scoring

[`bench/score.py`](bench/score.py) follows the rule in Laravel's README: split the run into
10-second windows, take the full window with the most successful requests and zero HTTP
failures. It also reports p50/p95/p99 for that window, dropped arrivals, and CPU and memory
of the app container.
