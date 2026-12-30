#!/usr/bin/env bash
# Checks repository rules that general-purpose analyzers don't know about.
# Usage:
#   check-repo-rules.sh [base-commit]   changes from base-commit to HEAD (CI)
#   check-repo-rules.sh --staged        changes staged for the next commit (pre-commit hook)
# Rules that compare changes are skipped when the base commit is missing or unknown.
set -euo pipefail

migrations="server/migrations"
failed=0

if [ "${1:-}" = "--staged" ]; then
  diff_range=(--cached)
  prefix=""
else
  base="${1:-}"
  diff_range=()
  if [ -n "$base" ] && git cat-file -e "$base^{commit}" 2> /dev/null; then
    diff_range=("$base" HEAD)
  fi
  prefix="::error::"
fi

fail() {
  echo "${prefix}$1"
  failed=1
}

# Build output, local caches, environment files and signing keys must not be tracked.
# git ls-files lists the index, so in the hook this covers what is about to be committed.
while IFS= read -r file; do
  fail "Must not be committed: $file"
done < <(git ls-files \
  | grep -E '(^|/)(\.gradle|build|target)/|\.(jks|keystore|p12)$|(^|/)\.env(\.[^/]*)?$' \
  | grep -vE '(^|/)\.env\.example$' || true)

# A repository cloned inside the repository is committed as a gitlink
while IFS= read -r file; do
  fail "Nested repository committed: $file"
done < <(git ls-files -s | awk '$1 == "160000" { print $4 }')

# Timestamped names keep migrations from different branches from colliding
while IFS= read -r file; do
  name="${file##*/}"
  if ! grep -qE '^[0-9]{12}_[a-z0-9_]+\.sql$' <<< "$name"; then
    fail "Migration name must look like 202610061530_create_table.sql: $file"
  fi
done < <(git ls-files "$migrations/*")

# Comments are in English; Cyrillic is fine in string literals. The bytes 0xD0 and 0xD1 start
# every Cyrillic letter in UTF-8; matching bytes works with both GNU and BSD grep.
cyrillic=$(printf '^[[:space:]]*//.*[\320\321]')
while IFS= read -r match; do
  fail "Comment must be in English: $match"
done < <(git ls-files '*.rs' | while IFS= read -r file; do
  if [ -f "$file" ]; then
    LC_ALL=C grep -nE "$cyrillic" "$file" | cut -d: -f1 | while IFS= read -r line; do
      echo "$file:$line"
    done || true
  fi
done)

if [ ${#diff_range[@]} -gt 0 ]; then
  # Applied migrations are immutable: a change must be a new migration
  while IFS=$'\t' read -r status file; do
    fail "Existing migrations must not be changed ($status): $file"
  done < <(git diff --name-status --no-renames --diff-filter=MD "${diff_range[@]}" -- "$migrations")

  # Images are pinned to an exact version. No \b here: BSD grep on macOS doesn't support it.
  while IFS= read -r line; do
    fail "Pin an exact image version instead of latest: ${line#+}"
  done < <(git diff -U0 "${diff_range[@]}" -- '*.yml' '*.yaml' '*.rs' '*.kts' '*Dockerfile*' \
    | grep -E '^\+[^+].*[a-z0-9._/-]+:latest([^A-Za-z0-9._-]|$)' || true)
fi

# Commit messages of the branch follow the rule of the commit-msg hook, which is easy to skip locally
# (hooks not enabled, git commit --no-verify, a commit made on GitHub). Merge commits keep their own messages.
if [ "${1:-}" != "--staged" ] && [ ${#diff_range[@]} -gt 0 ] && [ -f .githooks/commit-msg ]; then
  message_file=$(mktemp)
  while IFS= read -r commit; do
    git log -1 --format=%B "$commit" > "$message_file"
    if ! bash .githooks/commit-msg "$message_file" > /dev/null 2>&1; then
      fail "Commit message of ${commit:0:7} must follow Conventional Commits in English: $(head -n 1 "$message_file")"
    fi
  done < <(git rev-list --no-merges "${diff_range[0]}..HEAD")
  rm -f "$message_file"
fi

exit "$failed"
