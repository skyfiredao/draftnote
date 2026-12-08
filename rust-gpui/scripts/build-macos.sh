#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname -s)" != Darwin ]]; then
  echo 'The GPUI application must be built on macOS.' >&2
  exit 1
fi
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
cargo build --locked --release --no-default-features --features native-ui --bin draftnote-gpui
python3 scripts/package-macos.py "$@"
