#!/usr/bin/env bash
# Checks the line coverage of the parts of the server that have their own minimum.
# Usage: check-coverage.sh <report>, where the report is written by
#   cargo llvm-cov --json --summary-only --output-path <report>
set -euo pipefail

report=$1
failed=0

# Usage: require <minimum percent> <regular expression of file names> <what it is>
require() {
  local percent
  percent=$(jq -r --arg names "$2" '
    [.data[0].files[] | select(.filename | test($names)) | .summary.lines]
    | if (map(.count) | add // 0) == 0 then "none"
      else (map(.covered) | add) * 100 / (map(.count) | add) | floor
      end' "$report")
  if [ "$percent" = none ]; then
    echo "$3: no code yet"
  elif [ "$percent" -lt "$1" ]; then
    echo "::error::$3: $percent% of lines are covered, at least $1% are required"
    failed=1
  else
    echo "$3: $percent% of lines covered (at least $1%)"
  fi
}

require 85 '/src/auth/' "Authentication"
require 85 '/src/(load/|services/load\.rs)' "Load model"
require 70 '/src/(services/|reports/service\.rs)' "Service layer"

exit "$failed"
