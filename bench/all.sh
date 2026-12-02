#!/bin/bash
# Full battery: ramps in alternating order (so drift hits every app equally), then steady runs.
set -uo pipefail
cd "$(dirname "$0")"
laravel() { ./run.sh chirp-laravel-rust "$1" "$2" "$3" "$4" --env-file laravel.env; }
axum()    { ./run.sh chirp-axum-sqlx "$1" "$2" "$3" "$4" --env-file axum.env -e QUERY_MODE="$5"; }

laravel ramp-laravel-1   2000 12000 3m
axum    ramp-axum-same-1 2000 12000 3m same
axum    ramp-axum-join-1 2000 12000 3m join
axum    ramp-axum-join-2 2000 12000 3m join
axum    ramp-axum-same-2 2000 12000 3m same
laravel ramp-laravel-2   2000 12000 3m

laravel steady-laravel   2000 2000 45s
axum    steady-axum-same 2000 2000 45s same
axum    steady-axum-join 2000 2000 45s join

for run in results/ramp-* results/steady-*; do python3 score.py "$run"; done
