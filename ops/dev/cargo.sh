#!/usr/bin/env bash
# Runs cargo for one crate in the official Rust image, with PostGIS and Redis for the tests.
#
# Usage: bash ops/dev/cargo.sh <crate directory> <cargo arguments...>
# Example: bash ops/dev/cargo.sh server test
# Coverage: bash ops/dev/cargo.sh server llvm-cov --json --summary-only --output-path /target/coverage.json
set -euo pipefail

repo=$(cd "$(dirname "$0")/../.." && pwd)
crate=$1
shift

toolchain=hotspot-rust:1.101.0
database=hotspot-rust-db
redis=hotspot-rust-redis
network=hotspot-rust
redis_image=redis:8.10.2-alpine
postgis=postgis/postgis:18-3.6@sha256:60f6ad1d21ea86a67d47780b9a0d1e1d200500f62b19293fa834d0dea80b8677

docker image inspect "$toolchain" >/dev/null 2>&1 ||
    printf 'FROM rust:1.101.0\nRUN rustup component add rustfmt clippy\n' | docker build -q -t "$toolchain" - >/dev/null
# The coverage tool is compiled only when it is asked for.
if [ "${1:-}" = "llvm-cov" ]; then
    covered=hotspot-rust-cov:1.101.0
    docker image inspect "$covered" >/dev/null 2>&1 ||
        printf 'FROM %s\nRUN rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --version 0.9.4 --locked\n' "$toolchain" |
        docker build -q -t "$covered" - >/dev/null
    toolchain=$covered
fi
docker network inspect "$network" >/dev/null 2>&1 || docker network create "$network" >/dev/null
# The same init script as in ops/compose creates the two roles in the hotspot database.
docker start "$database" >/dev/null 2>&1 ||
    docker run -d --name "$database" --network "$network" \
        -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=hotspot \
        -e DB_MIGRATION_USER=hotspot_migrator -e DB_MIGRATION_PASSWORD=migrator-test-secret \
        -e DB_APP_USER=hotspot_app -e DB_APP_PASSWORD=app-test-secret \
        -v "$repo/ops/compose/initdb/20-roles.sh:/docker-entrypoint-initdb.d/20-roles.sh:ro" \
        "$postgis" >/dev/null
docker start "$redis" >/dev/null 2>&1 ||
    docker run -d --name "$redis" --network "$network" "$redis_image" >/dev/null
for _ in $(seq 1 30); do
    docker exec "$database" pg_isready -h "$database" -U postgres >/dev/null 2>&1 && break
    sleep 1
done

exec docker run --rm --network "$network" \
    -v "$repo:/work" \
    -v hotspot-rust-registry:/usr/local/cargo/registry \
    -v hotspot-rust-target:/target \
    -e CARGO_TARGET_DIR="/target/$crate" \
    -e CARGO_NET_RETRY=10 \
    -e CARGO_HTTP_MULTIPLEXING=false \
    -e TEST_DATABASE_URL="postgres://postgres:postgres@$database:5432/postgres" \
    -e TEST_APP_DATABASE_URL="postgres://hotspot_app:app-test-secret@$database:5432/hotspot" \
    -e TEST_MIGRATION_DATABASE_URL="postgres://hotspot_migrator:migrator-test-secret@$database:5432/hotspot" \
    -e TEST_REDIS_URL="redis://$redis:6379" \
    -w "/work/$crate" \
    "$toolchain" cargo "$@"
