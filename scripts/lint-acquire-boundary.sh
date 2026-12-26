#!/usr/bin/env bash
# Keep the existing command usable from any working directory.
set -euo pipefail
cd "$(dirname "$0")/.."
exec node scripts/validation/check-boundaries.mjs
