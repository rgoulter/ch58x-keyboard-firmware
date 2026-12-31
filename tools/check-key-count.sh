#!/bin/sh
# Require the matrix and Smart Keymap to use the same number of keys.
set -eu
board_file=$(realpath "${1:?provide board file}")
keymap_file=$(realpath "${2:?provide keymap file}")
cd "$(dirname "$0")/.."
board_count=$(nickel export --import-path ncl --field key_count ncl/board-codegen.ncl "$board_file")
keymap_count=$(nickel export --field key_count --import-path submodules/smart-keymap/ncl \
    keymap-codegen.ncl keymap-ncl-to-json.ncl ncl/keymap-count.ncl "$keymap_file")
if [ "$board_count" != "$keymap_count" ]; then
    printf 'Board has %s keys, keymap has %s keys\n' "$board_count" "$keymap_count" >&2
    exit 1
fi
