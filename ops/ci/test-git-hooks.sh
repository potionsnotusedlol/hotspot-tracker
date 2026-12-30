#!/usr/bin/env bash
# Makes real commits in a throwaway repository to check that the git hooks accept and reject what they should.
# Usage: test-git-hooks.sh [repository-root]
# Set SKIP_SECRET_CASES=1 to skip the cases that depend on the built-in secret patterns (e.g. when gitleaks is installed).
set -uo pipefail

src=$(cd "${1:-.}" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work" || exit 1

git init -q
git config core.autocrlf false
git config user.email test@example.com
git config user.name test
git config core.hooksPath .githooks
mkdir -p ops/ci .githooks
cp "$src/ops/ci/check-repo-rules.sh" ops/ci/
cp "$src/.githooks/pre-commit" "$src/.githooks/commit-msg" .githooks/
chmod +x .githooks/*

migrations=server/migrations
mkdir -p "$migrations"
echo 'create table a(id int);' > "$migrations/202611011200_a.sql"
git add -A
if ! git commit -qm "chore: base"; then
  echo "FAIL: the base commit was rejected"
  exit 1
fi
base=$(git rev-parse HEAD)
failures=0

# Usage: expect ok|rejected "description" "commit message"
expect() {
  local output result line
  if output=$(git commit -qm "$3" 2>&1); then result=ok; else result=rejected; fi
  if [ "$result" = "$1" ]; then
    echo "PASS  $2"
  else
    echo "FAIL  $2: expected $1, got $result"
    while IFS= read -r line; do
      echo "      $line"
    done <<< "$output"
    failures=$((failures + 1))
  fi
  git reset -q --hard "$base"
  git clean -qfdx
}

stage() {
  mkdir -p "$(dirname "$1")"
  printf '%s\n' "$2" > "$1"
  git add -f "$1"
}

stage a.txt hello; expect ok "good message" "docs: add notes"
stage a.txt hello; expect ok "scope and breaking mark" "feat(server)!: change api"
stage a.txt hello; expect ok "requirement id as scope" "feat(FR-IMP-01): add reader"
stage a.txt hello; expect ok "non-functional id and breaking mark" "test(NFR-PERF-04)!: change data"
stage a.txt hello; expect rejected "incomplete requirement id" "feat(FR-IMP): add reader"
stage a.txt hello; expect rejected "uppercase scope" "feat(Import): add reader"
stage a.txt hello; expect rejected "message without type" "added stuff"
stage a.txt hello; expect rejected "unknown type" "update: something"
stage a.txt hello; expect rejected "non-English message" "$(printf 'docs: \320\277\321\200\320\270\320\262\320\265\321\202')"
stage a.txt hello; expect ok "merge message" "Merge branch 'x' into y"
stage server/.gradle/cache bin; expect rejected "tracked .gradle" "chore: add files"
stage tgbot/target/app.jar bin; expect rejected "tracked target" "chore: add files"
stage ops/.env 'A=1'; expect rejected "tracked .env" "chore: add files"
stage ops/compose/.env.example 'A=1'; expect ok ".env.example" "chore: add files"
stage "$migrations/1_auth.sql" 'select 1;'; expect rejected "migration without timestamp" "feat: add migration"
stage "$migrations/202611021200_b.sql" 'select 1;'; expect ok "timestamped migration" "feat: add migration"
printf -- '-- changed\n' >> "$migrations/202611011200_a.sql"; git add -A
expect rejected "changed migration" "fix: change migration"
stage ops/compose.yml 'image: postgres:latest'; expect rejected "latest image tag" "chore: add image"
stage ops/compose.yml 'image: postgres:18.1'; expect ok "pinned image tag" "chore: add image"
stage config.rs 'let password = "correct-horse-battery";'; expect ok "ordinary test password" "test: add config"
stage lib.rs "$(printf '// \320\277\321\200')"; expect rejected "comment in Russian" "docs: add a comment"
stage lib.rs "$(printf 'let city = "\320\234";')"; expect ok "Russian string literal" "feat: add a name"

# CI mode: the rules run over the commits of the branch, so a message that skipped the hook is still caught.
# Usage: expect_branch ok|rejected "description" "commit message"
expect_branch() {
  local result
  stage b.txt "$3"
  git commit -q --no-verify -m "$3"
  if bash ops/ci/check-repo-rules.sh "$base" > /dev/null 2>&1; then result=ok; else result=rejected; fi
  if [ "$result" = "$1" ]; then
    echo "PASS  $2"
  else
    echo "FAIL  $2: expected $1, got $result"
    failures=$((failures + 1))
  fi
  git reset -q --hard "$base"
  git clean -qfdx
}

expect_branch rejected "CI: message committed with --no-verify" "added stuff"
expect_branch ok "CI: good message" "feat(FR-IMP-01): add reader"
# A real merge is skipped whatever its message says
git switch -q -c side; stage c.txt side; git commit -q --no-verify -m "chore: side"
git switch -q -; stage b.txt main; git commit -q --no-verify -m "chore: main"
git merge -q --no-ff --no-verify -m "merge: pull updates" side
if bash ops/ci/check-repo-rules.sh "$base" > /dev/null 2>&1; then echo "PASS  CI: merge commit"; else echo "FAIL  CI: merge commit: expected ok, got rejected"; failures=$((failures + 1)); fi
git reset -q --hard "$base"; git clean -qfdx; git branch -q -D side

if [ "${SKIP_SECRET_CASES:-0}" != "1" ]; then
  # Built at run time, so the repository itself contains no token-like string
  stage tgbot/token.txt "1234567890:$(printf 'A%.0s' {1..35})"; expect rejected "Telegram bot token" "chore: add token"
  stage key.pem '-----BEGIN RSA PRIVATE KEY-----'; expect rejected "private key" "chore: add key"
fi

echo "bash $BASH_VERSION, $(git --version)"
if [ "$failures" -ne 0 ]; then
  echo "$failures case(s) failed"
  exit 1
fi
echo "All cases passed"
