# Server tests

The tests of the server run against a real PostGIS and Redis. The other crates need neither.

## Commands

| Command | Where the database and Redis come from |
|---|---|
| `bash ops/dev/cargo.sh server test` (from the repository root) | containers that the script starts; needs Docker only |
| `cargo test` (from `server/`) | the addresses in the variables below |

| Variable | Meaning |
|---|---|
| `TEST_DATABASE_URL` | a superuser of the server, on any database: every test creates its own database |
| `TEST_APP_DATABASE_URL` | the application role in the `hotspot` database |
| `TEST_MIGRATION_DATABASE_URL` | the migration role in the same database |
| `TEST_REDIS_URL` | Redis; every test uses its own key prefix |

The two roles come from `ops/compose/initdb/20-roles.sh`, the same script as on the stand. With the compose database the addresses are on port 5433 and use the passwords of `ops/compose/.env`.

The images are the same as in `ops/compose/docker-compose.yml` (PostGIS 18-3.6 by digest, Redis 8.10.2). When you change one, change the other.

## Writing a test

Tests of the HTTP API and of the web pages live in `server/tests/` and share `tests/common`:

```rust
#[tokio::test]
async fn a_guest_sees_the_catalog() {
    let app = TestApp::start().await;
    let reply = app.get("/catalog", None).await;
    assert_eq!(reply.status, StatusCode::OK);
}
```

`TestApp` gives a fresh database with the migrations, the application in the same process and a mail outbox instead of a relay. Unit tests of a module go next to it, in a `tests` submodule.

## Coverage

CI measures the line coverage of the server with `cargo-llvm-cov` and checks the minimums with `ops/ci/check-coverage.sh`: 85% for authentication and the load model, 70% for the service layer. Locally:

```sh
bash ops/dev/cargo.sh server llvm-cov
```

## Docker on Windows

Docker Desktop needs no setup. With Docker Engine inside WSL, run `ops/dev/cargo.sh` from the WSL shell.
