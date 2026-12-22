#!/usr/bin/env bash
# Use Criterion's machine-readable output and propagate failures through tee.
set -euo pipefail
output=${1:?expected output filename}
cargo bench --locked --bench hash_benchmarks -- --output-format bencher --noplot | tee "$output"
if ! grep -Eq '^test .+ \.\.\. bench: +[1-9][0-9,]* ns/iter' "$output"; then
  echo "No hash benchmark measurements were recorded." >&2
  exit 1
fi
