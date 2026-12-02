#!/bin/bash
# Run one k6 pass against one app image.
# Cores (override with APP_CPUS, DB_CPUS, K6_CPUS): app = 0, one core like the official 1 vCPU replica; MySQL = 1-3; k6 = 4-9.
# usage: run.sh <image> <label> <start_rps> <end_rps> <duration> [extra docker args for the app...]
set -euo pipefail

image=$1; label=$2; start_rps=$3; end_rps=$4; duration=$5; shift 5
bench=$(cd "$(dirname "$0")" && pwd)
out="$bench/results/$label"
rm -rf "$out"; mkdir -p "$out"

docker update --cpuset-cpus="${DB_CPUS:-1-3}" chirp-mysql >/dev/null
docker rm -f chirp-app >/dev/null 2>&1 || true
docker run -d --name chirp-app --network chirpbench --cpuset-cpus="${APP_CPUS:-0}" --memory=4g \
  -e PORT=8000 "$@" "$image" serve --host 0.0.0.0 >/dev/null

for _ in $(seq 1 50); do
  docker run --rm --network chirpbench curlimages/curl:8.11.1 -fsS -o /dev/null \
    http://chirp-app:8000/up 2>/dev/null && break
  sleep 0.2
done

# CPU and memory once per second, read from outside the containers.
stamp() { perl -MTime::HiRes=time -ne 'BEGIN{$|=1} s/\e\[[0-9;]*[A-Za-z]//g; next unless /\S/; printf "%.3f %s", time, $_'; }
docker stats --format '{{.Name}} {{.CPUPerc}} {{.MemUsage}}' chirp-app chirp-mysql 2>/dev/null | stamp > "$out/stats.txt" &
( sleep 4; docker stats --format '{{.Name}} {{.CPUPerc}} {{.MemUsage}}' chirp-k6 2>/dev/null | stamp > "$out/stats-k6.txt" ) &

status=0
docker run --rm --name chirp-k6 --network chirpbench --cpuset-cpus="${K6_CPUS:-4-9}" --user root \
  --ulimit nofile=65536:65536 -v "$bench":/bench grafana/k6:2.3.0 run \
  --quiet --no-color --summary-mode full \
  --summary-trend-stats 'avg,min,med,max,p(50),p(90),p(95),p(99),p(99.9)' \
  --out "json=/bench/results/$label/samples.json.gz" \
  -e BASE_URL=http://chirp-app:8000 -e PROFILE=custom -e REQUIRE_GZIP=false \
  -e START_RPS="$start_rps" -e END_RPS="$end_rps" -e DURATION="$duration" \
  /bench/benchmark.local.js > "$out/summary.txt" 2>&1 || status=$?

pkill -f 'docker stats --format' 2>/dev/null || true
docker logs chirp-app > "$out/app.log" 2>&1 || true
docker rm -f chirp-app >/dev/null 2>&1 || true
echo "k6 exit=$status label=$label"
