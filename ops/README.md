# ops

Infrastructure for local development, CI and testing.

Synthetic CSV files for import and load tests: see [testdata-generator](testdata-generator/README.md).

## Git hooks

Fast local checks that catch problems before they reach GitHub. Enable them once per clone:

```sh
git config core.hooksPath .githooks
```

- `pre-commit`: the repository rules from CI (`ops/ci/check-repo-rules.sh --staged`) and a secret scan. The scan uses [gitleaks](https://github.com/gitleaks/gitleaks) when it is installed, otherwise it matches common token formats.
- `commit-msg`: the first line follows the commit rules below.

They work in Git Bash on Windows and in the terminal on Linux and macOS, and also apply to commits made from an IDE. CI runs the same repository rules and checks the message of every commit in a pull request (merge commits excepted), and `security.yml` scans for secrets, so `git commit --no-verify` only postpones the failure.

## Branches and commits

Branches: `feature/<requirement ID>-<short name>` from the spec, e.g. `feature/FR-IMP-01-csv-reader` or `feature/NFR-PERF-04-testdata-generator`. Without a requirement ID, name the branch by its purpose: `fix/<short name>`, `chore/<short name>`, `feature/ops-<short name>`.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org) and are in English:

```text
<type>(<scope>): <what the commit does>
```

- Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`. `!` after the type or scope marks a breaking change: `feat(server)!: rename the search parameters`.
- The scope is optional: a lowercase name of the module or area (`server`, `import`, `ops`), or a requirement ID (`FR-IMP-01`, `NFR-PERF-04`). Examples: `feat(import): stream large CSV files`, `test(FR-IMP-01): cover the record reader`, `docs: describe the stand`.
- A requirement ID is never required. If the scope is a module name, the ID can go at the end of the subject: `feat(import): stream large CSV files (FR-IMP-01)`.
- `[CONTRACT]` and other labels belong in the pull request title, not in commit messages: `[CONTRACT] Define CSV column mapping API (FR-IMP-03)`.
- Merge, revert and `fixup!`/`squash!` commits keep the messages git generates.

## Local environment: PostgreSQL + PostGIS and Redis

| Service | Image | Host address |
|---|---|---|
| PostgreSQL 18 + PostGIS 3.6 | `postgis/postgis:18-3.6` (pinned by digest) | `localhost:5433` |
| Redis 8.10 | `redis:8.10.2-alpine` | `localhost:6379` |

Ports are bound to `127.0.0.1` only. PostgreSQL uses 5433 so it does not clash with a locally installed PostgreSQL on 5432.

### Requirements

Docker with Compose v2, one of:

- **Linux:** Docker Engine with the Compose plugin.
- **macOS:** Docker Desktop.
- **Windows:** Docker Desktop, or Docker Engine with the Compose plugin installed inside a WSL 2 distribution (no Docker Desktop).

### First-time setup

Create `.env` from the example and set real passwords **before the first start**: the database roles are created only once, on an empty data volume.

| Shell | Command (from the repository root) |
|---|---|
| Linux, macOS, WSL | `cp ops/compose/.env.example ops/compose/.env` |
| Windows cmd | `copy ops\compose\.env.example ops\compose\.env` |
| Windows PowerShell | `Copy-Item ops/compose/.env.example ops/compose/.env` |

### Start

All commands are run from the repository root.

**Linux, macOS, Windows with Docker Desktop** (any terminal; Docker Desktop must be running):

```sh
docker compose -f ops/compose/docker-compose.yml up -d
docker compose -f ops/compose/docker-compose.yml ps   # both services must be "healthy"
```

**Windows with Docker Engine in WSL 2** (from cmd or PowerShell):

```cmd
wsl -d Ubuntu -e docker compose -f ops/compose/docker-compose.yml up -d
wsl -d Ubuntu -e docker compose -f ops/compose/docker-compose.yml ps
```

- `wsl` starts in the same directory, translated to `/mnt/<drive>/...`.
- Replace `Ubuntu` with your distribution name (`wsl -l -v`), or drop `-d Ubuntu` if it is the default one.
- `-e` passes the arguments to Docker as is. Without it they go through the Linux shell, and quotes or `;` in SQL may break.
- Alternatively, open the WSL shell, `cd` to the repository and use the plain `docker compose` commands.
- The ports are reachable from Windows at `localhost`.

In the commands below, WSL users prefix `docker compose ...` with `wsl -d Ubuntu -e`.

### Check

```sh
docker compose -f ops/compose/docker-compose.yml exec postgres psql -U postgres -d hotspot -c "SELECT postgis_full_version();"
docker compose -f ops/compose/docker-compose.yml exec redis redis-cli ping
```

`-U postgres` and `-d hotspot` are the defaults of `POSTGRES_SUPERUSER` and `POSTGRES_DB`; use your values if you changed them.

### Connect

- JDBC URL: `jdbc:postgresql://localhost:5433/hotspot`
- Flyway migrations: `DB_MIGRATION_USER` / `DB_MIGRATION_PASSWORD`. This role owns the `public` schema and may run DDL.
- Application at runtime: `DB_APP_USER` / `DB_APP_PASSWORD`. This role can only read and modify data (no DDL); it gets access to every table the migration role creates.
- Redis: `localhost:6379`, no password (local development only).

The roles and the `postgis` and `pg_trgm` extensions are created by `compose/initdb/20-roles.sh`.

### API mock server

Prism serves the example responses from `docs/openapi.yaml`, so clients can be built before the backend is ready. It needs the same `.env` file and a non-empty `docs/openapi.yaml`. It only starts with the `mock` profile. The image is built locally from `compose/mock/Dockerfile` on the first start (this needs access to the npm registry), so it runs natively on amd64 and arm64 (Apple Silicon):

```sh
docker compose -f ops/compose/docker-compose.yml --profile mock up -d mock
curl "http://localhost:4010/api/v1/access-points?page=0&size=2"
docker compose -f ops/compose/docker-compose.yml --profile mock rm -sf mock
```

- Android emulator: use `http://10.0.2.2:4010`.
- After changing `docs/openapi.yaml`, recreate the container (`up -d --force-recreate mock`).
- After changing `compose/mock/Dockerfile`, rebuild the image (`up -d --build mock`).
- Answers are static examples: there is no real data, login or permission check. Use the backend for anything that depends on them.
- Contract problems found while serving a response are printed in the log: `docker compose -f ops/compose/docker-compose.yml --profile mock logs mock`.

### API server

The `app` profile builds the server image from `server/Dockerfile` and starts it next to PostgreSQL and Redis. The build context is the repository root, because the image also needs `client/` (web templates and static files); `server/Dockerfile.dockerignore` limits what is sent to the build. The image uses Eclipse Temurin 25 (JRE only, layered jar), runs as a non-root user and has a healthcheck on `/actuator/health`. It needs the same `.env` file.

```sh
docker compose -f ops/compose/docker-compose.yml --profile app up -d --build app
docker compose -f ops/compose/docker-compose.yml --profile app ps    # app must be "healthy"
curl http://localhost:8080/actuator/health
```

- The application connects as `DB_APP_USER` (no DDL); Flyway migrations run as `DB_MIGRATION_USER`.
- After code changes run `up -d --build app` again. The first build downloads Gradle and the dependencies and takes a few minutes; later builds reuse the Docker cache.
- The host port is `APP_PORT` (default 8080).
- Without compose: `docker build -f server/Dockerfile -t hotspot-server .` from the repository root.
- If the build cannot download Gradle on a network without IPv6, pass `--build-arg GRADLE_OPTS=-Djava.net.preferIPv4Stack=true` to `docker build` (or set it under `build.args` in the compose file for a local run).
- On `master` the image is published to GitHub Container Registry as `ghcr.io/potionsnotusedlol/hotspot-tracker/server`, tagged `sha-<commit>` and `master`.
- The build can read the dependencies from an existing Gradle cache instead of downloading them: `--build-context gradle-ro-cache=<dir>`, where `<dir>` contains `modules-2` from a Gradle home without the `*.lock` files. CI does this with the cache of the runner, because Maven Central often answers 429 Too Many Requests to GitHub runners. Without the option the build downloads everything as before.

### Monitoring

The `monitoring` profile starts Prometheus, Grafana and the PostgreSQL and Redis exporters. It needs the same `.env` file.

```sh
docker compose -f ops/compose/docker-compose.yml --profile monitoring up -d
```

| Service | Address | Notes |
|---|---|---|
| Grafana | `http://localhost:3000` | login `GRAFANA_ADMIN_USER` / `GRAFANA_ADMIN_PASSWORD` from `.env` (default `admin` / `admin`) |
| Prometheus | `http://localhost:9090` | `Status > Targets` shows what is scraped |

- The dashboard **Hotspot / Infrastructure overview** is provisioned from `ops/grafana/dashboards`. It shows the targets, the JVM and HikariCP of the server, PostgreSQL and Redis. Add or change dashboards as JSON files there, not in the Grafana interface: provisioned dashboards are read-only.
- Prometheus is configured in `ops/prometheus/prometheus.yml` and keeps the data for 7 days.
- The server is scraped at `app:8080/actuator/prometheus` when it runs with the `app` profile. For now the target `app` is down and the JVM and HikariCP panels are empty: the server has no Prometheus registry yet, and Spring Security answers 401 on the endpoint. The server needs `micrometer-registry-prometheus`, the `prometheus` endpoint exposed, and access for the scraper without a user login (for example a management port that is not published). The rest of the dashboard works without it.
- The exporters connect to PostgreSQL as the application role.
- Ports are bound to `127.0.0.1`; change `GRAFANA_PORT` and `PROMETHEUS_PORT` in `.env` if they are taken.

### Stop and reset

```sh
docker compose -f ops/compose/docker-compose.yml --profile '*' down      # stop, keep data
docker compose -f ops/compose/docker-compose.yml --profile '*' down -v   # stop and delete all data
```

`down` only touches the services of the profiles it is given. A plain `down` stops PostgreSQL and Redis but leaves the services started with a profile (`app`, `monitoring`, `mock`) running, and the network stays in use. `--profile '*'` selects all of them. To stop only one group, name its profile: `--profile monitoring down`.

The init script runs only on the first start with an empty data volume. After changing it, or the roles and passwords in `.env`, recreate the database with `down -v`.

### Troubleshooting

- **`address already in use` / a service stays in `Created`:** the host port is taken (often by a locally installed PostgreSQL or Redis). Change `POSTGRES_PORT`, `REDIS_PORT` or `MOCK_PORT` in `.env` and run `up -d` again.
- **Mac with Apple Silicon:** the PostGIS image is published for amd64 only, so compose starts PostgreSQL with `platform: linux/x86_64` and Docker Desktop runs it under emulation. It works, just slower; keep "Use Rosetta for x86_64/amd64 emulation" enabled in Docker Desktop settings. The mock server and the server image are built for the host platform and need no emulation.
- **Image pull fails or hangs:** Docker Hub may be slow or unreachable from some networks. Configure a registry mirror in the Docker daemon settings (`registry-mirrors` in `/etc/docker/daemon.json` or in Docker Desktop settings) and retry.

### FR-DB-06 concurrent statistics refresh

New clusters grant TEMPORARY to the migration role that owns the materialized views. On existing clusters the database owner must grant that role TEMPORARY on the application database before enabling refresh. The application role only needs execution of public.refresh_wifi_stats(). The default schedule is 03:00 Europe/Moscow. Configure hotspot.statistics.cron to override it.
