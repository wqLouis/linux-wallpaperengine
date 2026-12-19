#!/usr/bin/env bash
# Forwarding shim — the universal Linux & macOS installer lives at
# packaging/install.sh.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -x "${SCRIPT_DIR}/../install.sh" ]]; then
  exec "${SCRIPT_DIR}/../install.sh" "$@"
fi
exec bash -c "$(curl -fsSL https://raw.githubusercontent.com/wqLouis/linux-wallpaperengine/master/packaging/install.sh)" -- "$@"
