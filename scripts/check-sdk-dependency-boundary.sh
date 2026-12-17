#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

for package in tundra-sdk app-packages; do
  tree="$(cargo tree --locked --edges normal,build -p "$package" --prefix none --depth 1)"
  allowed=i18n
  if [[ "$package" == app-packages ]]; then allowed=tundra-sdk; fi
  if ! printf '%s\n' "$tree" | awk -v dependency="$allowed" 'NR > 1 && $1 != dependency { exit 1 } END { if (NR != 2) exit 1 }'; then
    echo "Expected $package to depend only on $allowed" >&2
    echo "$tree" >&2
    exit 1
  fi
done

cargo tree --locked -p app-packages --edges normal,build --prefix none |
  awk '$1 ~ /^(app|app-.*|shell|platform|ui|ratatui.*|crossterm|auto-admin|.*-runtime|workspace-protocol)$/ && NR > 1 { print "Unexpected dependency:", $1; bad = 1 } END { exit bad }'
