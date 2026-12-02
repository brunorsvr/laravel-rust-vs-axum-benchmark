#!/bin/bash
# One-time setup: fetch Laravel's benchmark repo at the commit we tested, build both
# app images with the same Dockerfile, start MySQL and seed it with Laravel Rust's migrations.
set -euo pipefail
cd "$(dirname "$0")/.."
UPSTREAM_COMMIT=c506879610e97635bfc5c197125fce49c95023a2

[ -d upstream ] || git clone https://github.com/laravel/laravel-framework-benchmarking-2026 upstream
git -C upstream checkout -q "$UPSTREAM_COMMIT"

docker network inspect chirpbench >/dev/null 2>&1 || docker network create chirpbench
docker build -f bench/Dockerfile.rust --build-arg BIN=chirper-laravel-rust -t chirp-laravel-rust upstream/laravel-rust
docker build -f bench/Dockerfile.rust --build-arg BIN=chirper-axum-sqlx -t chirp-axum-sqlx axum-sqlx

docker rm -f chirp-mysql >/dev/null 2>&1 || true
docker run -d --name chirp-mysql --network chirpbench --memory=4g \
  -e MYSQL_ALLOW_EMPTY_PASSWORD=yes -e MYSQL_DATABASE=chirper_rust mysql:8.4 --max-connections=500
until docker exec chirp-mysql mysql -uroot -N -e 'select 1' >/dev/null 2>&1; do sleep 2; done

# Same settings as the README of Laravel's repo; the key is a throwaway generated here.
[ -f bench/laravel.env ] || cat > bench/laravel.env <<ENV
APP_ENV=production
APP_DEBUG=false
APP_URL=http://chirp-app:8000
APP_KEY=base64:$(openssl rand -base64 32)
DB_CONNECTION=mysql
DATABASE_URL=mysql://root@chirp-mysql:3306/chirper_rust
DB_MAX_CONNECTIONS=20
LOG_CHANNEL=stderr
LOG_LEVEL=warning
ENV

docker run --rm --network chirpbench --env-file bench/laravel.env chirp-laravel-rust migrate --force
mkdir -p bench/results
echo "Ready. Run bench/all.sh"
