# Results: Laravel Rust vs plain Axum + SQLx

Measured 2026-12-02 on a desktop Linux machine, Docker on the host (no VM).

**Short answer.** On one core, with the same SQL, the plain Axum + SQLx app serves about
45% more requests per second than Laravel Rust at saturation, and about 60% more with one JOIN.
At the same 1,500 RPS, Laravel Rust uses about a third more CPU: 0.38 ms of CPU per request
against 0.29 ms. Repetitions of the same variant agree within 3%, so the gaps are real.

## Machine and setup

| | |
| --- | --- |
| CPU | AMD Ryzen 7 5700X3D, 8 cores / 16 threads (SMT), 96 MiB L3, up to 4.43 GHz. `amd-pstate-epp`, EPP `balance_performance`, boost on (left as found, same for every run). |
| RAM, OS | 31 GiB. CachyOS, kernel 7.3.3-1-cachyos. |
| Docker | 29.9.3, native, cgroup v2. No buildx (see caveats). |
| Images | Built as in the README: Rust 1.99.1 on bookworm, same Dockerfile for both apps. MySQL 8.4.13, k6 2.3.0. |
| App core | CPU 0, the highest-ranked core on this chip (CPPC 196). Its SMT sibling, CPU 8, runs no benchmark container. |
| MySQL | CPUs `1-3,9-11` (3 cores with their siblings). |
| k6 | CPUs `4-7,12-15` (4 cores with their siblings). Peak use 2.4 to 3.6 of 8 threads, so k6 was never the limit. |
| Ramp | 1,000 to 7,000 RPS over 3 minutes, same for all variants, in the alternating order of `bench/all.sh`. |
| Steady | 1,500 RPS for 45 s. |

App, MySQL and k6 each had their own cores. The machine was not otherwise idle (caveat 3).

Before measuring, both Axum modes returned the same status codes and bodies as Laravel Rust
(`cmp` found no difference) on `/up`, `/api/v1/chirps`, `?page=2`, `?page=4`, `?page=5`,
`?page=abc`, `/api/v1/chirps/200`, `/api/v1/chirps/99999` and `/api/v1/chirps/abc`.

Sizing: one 60-second probe per app (500 to 16,000 RPS) saturated at about 2,340 RPS for
Laravel Rust and 3,480 for Axum (`same`), roughly half of what the M4 did. So the ramp ceiling
went from 12,000 to 7,000 (about twice the highest saturation point), the start from 2,000 to
1,000, and the steady rate from 2,000 to 1,500, which Laravel Rust held with zero drops.

## Ramp (1,000 to 7,000 RPS, 3 min)

Best clean 10-second window as `bench/score.py` picks it. "Sustained" is the mean RPS of the
last 60 seconds, when every app is past saturation. Every run had zero HTTP failures and zero
failed checks.

| Run | Best window RPS | p50 ms | p95 ms | p99 ms | Dropped in window | Dropped in run | App CPU % | Peak mem MiB | Sustained RPS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| laravel-1 | 2,367 | 2.7 | 292.5 | 353.6 | 598 | 337,727 | 86 | 156 | 2,264 |
| laravel-2 | 2,407 | 1.5 | 186.9 | 233.9 | 374 | 327,966 | 89 | 170 | 2,325 |
| axum-same-1 | 3,442 | 467.8 | 508.8 | 530.1 | 23,922 | 195,110 | 85 | 65 | 3,419 |
| axum-same-2 | 3,471 | 465.7 | 493.1 | 513.3 | 23,625 | 192,240 | 85 | 66 | 3,460 |
| axum-join-1 | 3,823 | 455.8 | 489.3 | 508.7 | 30,071 | 172,828 | 88 | 58 | 3,700 |
| axum-join-2 | 3,792 | 458.3 | 505.9 | 528.8 | 30,403 | 170,374 | 88 | 62 | 3,721 |

The latency columns do not compare across apps (caveat 5). Use the steady table for latency.

## Steady (1,500 RPS, 45 s)

App CPU is the mean of the 10 to 40 s windows (the first window includes the stats reader
starting). p50 and p99 cover every request of the run.

| Run | App CPU % | CPU ms per request | p50 ms | p99 ms | Dropped | Peak mem MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| laravel | 57.2 | 0.38 | 0.93 | 2.41 | 0 | 24 |
| axum-same | 43.1 | 0.29 | 0.63 | 1.95 | 0 | 10 |
| axum-join | 43.6 | 0.29 | 0.64 | 1.81 | 0 | 11 |

## Differences

Means of the two repetitions.

| | Best window RPS | Sustained RPS | Steady CPU at 1,500 RPS |
| --- | --- | --- | --- |
| Laravel Rust | 2,387 | 2,295 | 57.2% |
| Axum `same` | 3,457 (+44.8%) | 3,440 (+49.9%) | 43.1% (Laravel Rust uses 33% more) |
| Axum `join` | 3,808 (+59.5%) | 3,711 (+61.7%) | 43.6% (Laravel Rust uses 31% more) |

Spread between the two repetitions of each variant: Laravel Rust 1.7% (best window) and 2.7%
(sustained), Axum `same` 0.8% and 1.2%, Axum `join` 0.8% and 0.6%. The smallest gap between
variants is `join` over `same`, 7.9% sustained and 10.2% best window, so even that one is
larger than the noise. The Laravel Rust gap (45 to 62%) is more than ten times larger.

The steady runs were done once per variant. `same` and `join` (43.1% vs 43.6%) are within the
window-to-window noise (41.7 to 45.3%), so treat them as equal at that load.

## Caveats

1. **Build.** This Docker has no buildx, and the old builder rejects `RUN --mount=type=cache`
   in `bench/Dockerfile.rust`. Both images were built from a copy of that file with only the
   cache flag removed; it caches downloaded crates, not build output. The committed Dockerfile
   is unchanged, so `bench/setup.sh` still needs buildx as written.
2. **Rates changed.** Ramp and steady rates in `bench/all.sh` were resized for this CPU (see
   setup). The committed `all.sh` has the rates used here.
3. **Host not idle.** About 20 unrelated containers, a desktop session and a browser kept
   running, unpinned, with 27 GiB in swap. They can land on any core, including CPU 0 and
   CPU 8. During a probe the app took about 55% of CPU 0 and host processes 2 to 3%; CPU 8 was
   about 16% busy with host work. The alternating order and the under-3% spread between
   repetitions suggest this did not move the comparison, but absolute numbers on an idle
   machine would be somewhat higher.
4. **App CPU tops out at 85 to 93%, not 100%.** The rest of core 0 goes to kernel network work
   that is not charged to the container (about 4% softirq at 1,500 RPS, more at higher rates,
   and the Axum apps move more requests) and to host processes. Throughput is the saturation
   measure, not that column.
5. **Ramp latencies are taken at different points.** Laravel Rust's best window is the last
   one before it saturates; after that it drops about 5% and holds near 2,300 RPS with p50
   around 720 ms. The Axum best windows are already in saturation, where requests queue (p50
   around 460 ms). Comparing those p50s says nothing about the frameworks.
6. **Not the same as the M4.** The single 60-second probe on the Mac gave Axum about +22%
   (6,100 vs 5,000 RPS). Here it is about +45%, at roughly half the absolute RPS. How big the
   gap is depends on the machine; both machines put Axum ahead.
7. **Headers.** As the README says, Laravel Rust also sends CORS, security and request-id
   headers on every response. That cost is part of what is measured here.
8. **Files.** Each run's `score.json` and `summary.txt` are in `bench/results/<run>/`,
   including the three sizing probes (`probe-*`). The raw `samples.json.gz` files are not
   committed.
9. **Code layout.** These runs used the single-file `axum-sqlx/src/main.rs` (commit `8f95250`).
   The app was split into modules afterwards, with no logic change. The split version returns
   the same status codes and bodies as Laravel Rust on the nine requests; its throughput was
   not measured again.

## What the numbers show

Laravel Rust's layer is not free. On one core, with the same SQL statements and the same JSON,
it costs about 0.09 ms of CPU per request (0.38 vs 0.29 ms), which is about a third more CPU at
the same load and 31% less throughput at saturation. It also uses 2 to 3 times the memory.
Writing the page query as one JOIN, as most people would, adds another 8 to 10% for Axum. Latency at a load both handle is close: p50 0.93 ms vs 0.63 ms, p99 2.4 ms vs 1.9 ms.
Laravel PHP was not part of this run, so this says nothing about the 18x. It says that plain
Axum + SQLx serves 1.45 to 1.6 times the requests of Laravel Rust on one core of this machine.
