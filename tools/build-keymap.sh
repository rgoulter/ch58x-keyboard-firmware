#!/bin/sh
# Build the Smart Keymap C ABI library for the embedded target.
set -eu
cd "$(dirname "$0")/.."
root="$(pwd)"
keymap_file="${1:?provide a keymap file}"
if [ ! -f "$keymap_file" ]; then
    printf 'No such keymap file: %s\n' "$keymap_file" >&2
    exit 1
fi
keymap_file=$(realpath "$keymap_file")

if [ ! -f submodules/smart-keymap/Cargo.toml ]; then
    echo 'Initialize Smart Keymap with git submodule update --init submodules/smart-keymap.' >&2
    exit 1
fi
cd submodules/smart-keymap
SMART_KEYMAP_NICKEL_TIMEOUT_SECS="${SMART_KEYMAP_NICKEL_TIMEOUT_SECS:-300}" \
    SMART_KEYMAP_CUSTOM_KEYMAP="$keymap_file" \
    cargo build \
        --release \
        --locked \
        --jobs 1 \
        --package smart_keymap \
        --target riscv32imac-unknown-none-elf \
        --no-default-features \
        --target-dir "$root/target/keymap"
