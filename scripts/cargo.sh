#!/usr/bin/env bash
# `cargo <command> <args>`, built by Forge where Forge is installed.
#
#     scripts/cargo.sh clippy --workspace --all-targets -- -D warnings
#     scripts/cargo.sh test -p flower-app data
#
# Forge (https://github.com/0xtlt/forge) is cargo with another code
# generation backend and one build store for the machine, which every
# checkout builds from and which Diaryx, kdbx and unit build Blitz, Stylo and
# wgpu into too. It takes cargo's commands and flags as they are. The lanes in
# .config/ship.figl call this.
#
# Where Forge is missing (a spindle), or with FLOWER_CARGO=1, it is cargo.
set -euo pipefail

cd "$(dirname "$0")/.."

command=${1:?"usage: scripts/cargo.sh <command> [args...]"}
shift

if [[ -z ${FLOWER_CARGO:-} || ${FLOWER_CARGO} == 0 ]] && command -v forge >/dev/null 2>&1; then
    exec forge "$command" "$@"
fi
exec cargo "$command" "$@"
