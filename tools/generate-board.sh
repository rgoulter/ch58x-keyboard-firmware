#!/bin/sh
# Generate Rust matrix and passkey configuration.
set -eu
board=$(realpath "${1:?provide a board file}")
output=$(realpath "${2:?provide output directory}")
cd "$(dirname "$0")/.."
mkdir -p "$output"
tmp=$(mktemp "$output/board.rs.XXXXXX")
trap 'rm -f "$tmp"' EXIT
nickel export --import-path ncl --format text --field board_rs ncl/board-codegen.ncl "$board" > "$tmp"
if ! cmp -s "$tmp" "$output/board.rs"; then
    mv "$tmp" "$output/board.rs"
fi
