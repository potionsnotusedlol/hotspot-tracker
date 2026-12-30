# Dependencies

Every Rust crate (`server/`, `tgbot/`, `ops/testdata-generator/`) is a separate build with its own `Cargo.toml` and `Cargo.lock`. The lock file records the exact version and the SHA-256 of every dependency, transitive ones included; cargo refuses a download that does not match. CI builds with `--locked`, so a change of `Cargo.toml` without the lock file fails.

## Adding or updating a dependency

1. Change the version in `Cargo.toml` of the crate. Write the full version, not a range such as `1`.
2. Update the lock file: `cargo update -p <name>` (or `bash ops/dev/cargo.sh <crate> update -p <name>`).
3. Check the diff of `Cargo.lock`: only the dependencies you meant to change, and their transitive dependencies, should change.
4. Commit `Cargo.toml` and `Cargo.lock` together.

Merging `master` into a branch with its own dependency changes can conflict in the lock file. Take the lock file from `master`, then run `cargo build` to add your dependencies again.

Known vulnerabilities in the lock files are reported by the Trivy job of the Security workflow.

## Updating Rust

The version is written in `server/Dockerfile` (with the digest of the image), `.github/workflows/rust-crate.yml`, `.github/workflows/build.yml` and `ops/dev/cargo.sh`. Change them together.

The Android client is a Gradle build and is described in `android/README.md`.
