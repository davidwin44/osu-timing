#!/usr/bin/env bash
# Builds the Rattle command line. Run in WSL or x86-64 Linux.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
rattle_run=${RATTLE_RUN:-$(command -v rattle-run || echo "$HOME/.cache/osu-rattle-3237c1496/unpacked/rattle-x86_64-linux/bin/rattle-run")}
mkdir -p "$here/.build"
cd "$here"
"$rattle_run" --build-only --release --name osu_timing -o "$here/.build/osu-timing" . "$@"
