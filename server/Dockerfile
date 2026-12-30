# Image of the API server. Build context: the repository root, so the build can also read
# client/ (web templates and static files) next to server/. Files sent to the build are
# listed in server/Dockerfile.dockerignore.
#   docker build -f server/Dockerfile -t hotspot-server .
# Base images are pinned by exact version and digest: change the tag and the digest together.

# Build stage: a static binary with the templates, static files and migrations inside
FROM rust:1.101.0-alpine3.24@sha256:35e1d77c3d3b5ba76e45a220f399bb331f6fdec5542b902bbbf76f4cd5c925ac AS build
RUN apk add --no-cache build-base cmake perl
WORKDIR /workspace/server

# The dependencies change rarely: build them first, from empty sources, so this layer is cached
COPY server/Cargo.toml server/Cargo.lock ./
RUN mkdir src \
    && echo 'fn main() {}' > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

# Web templates and static files, at ../client as in the repository
COPY client /workspace/client
COPY server/askama.toml ./
COPY server/migrations migrations
COPY server/src src
# Newer than the empty sources, so cargo builds them
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

# Runtime stage: the binary only, non-root user
FROM alpine:3.24@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf
# Alpine fixes vulnerabilities between its releases: install the fixed packages so that the
# image scan reports only issues without a fix
RUN apk upgrade --no-cache \
    && addgroup -S -g 10001 app && adduser -S -D -H -u 10001 -G app -h /app app \
    && mkdir -p /app/var/reports /app/var/imports && chown -R app:app /app/var
WORKDIR /app
COPY --from=build /workspace/server/target/release/hotspot-server ./

LABEL org.opencontainers.image.source="https://github.com/potionsnotusedlol/hotspot-tracker" \
      org.opencontainers.image.description="Wi-Fi Moscow API server"

USER 10001:10001
EXPOSE 8080
ENV REPORTS_DIR=/app/var/reports IMPORTS_DIR=/app/var/imports

# Healthy only when the health check reports UP (the database and Redis are included)
HEALTHCHECK --interval=15s --timeout=3s --start-period=30s --retries=5 \
    CMD wget -q --spider http://127.0.0.1:8080/actuator/health || exit 1

ENTRYPOINT ["/app/hotspot-server"]
