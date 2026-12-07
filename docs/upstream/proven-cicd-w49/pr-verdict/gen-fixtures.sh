#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Regenerate fixtures/*.json from gen-fixtures.jq. Usage: bash gen-fixtures.sh [OUTDIR]
# tests/pr-verdict-fixtures.sh regenerates into a scratch directory and fails on any difference, so the
# committed corpus can never drift from its generator.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/fixtures}
mkdir -p "$out"
find "$out" -maxdepth 1 -name '*.json' -delete
jq -n -c -f "$here/gen-fixtures.jq" | jq -c '.[]' | while IFS= read -r fx; do
  name=$(jq -r '.name' <<< "$fx")
  [[ $name =~ ^[a-z0-9-]+$ ]] || { echo "bad fixture name: $name" >&2; exit 1; }
  jq . <<< "$fx" > "$out/$name.json"
done
