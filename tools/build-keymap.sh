#!/bin/sh
# Build the real libsmart_keymap C ABI from a Nickel keymap and pinned source.
set -eu
cd "$(dirname "$0")/.."
source_dir=$(cd "${1:?provide a pinned Smart Keymap checkout}" && pwd)
keymap_dir=$(cd "$(dirname "${2:?provide a Nickel keymap file}")" && pwd)
keymap_file="$keymap_dir/$(basename "$2")"
revision=cb2f834b5494dce978b28b0d17ba7382347022da
if [ "$(git -C "$source_dir" rev-parse HEAD)" != "$revision" ] ||
   [ -n "$(git -C "$source_dir" status --porcelain --untracked-files=no)" ]; then
    echo "Smart Keymap must be clean at $revision" >&2
    exit 1
fi
root=$(pwd)
cd "$source_dir"
SMART_KEYMAP_CUSTOM_KEYMAP="$keymap_file" \
    cargo build --release --locked --package smart_keymap --target riscv32imac-unknown-none-elf \
    --no-default-features --target-dir "$root/target/keymap" -j1
mkdir -p "$root/target/keymap-lib"
cp "$root/target/keymap/riscv32imac-unknown-none-elf/release/libsmart_keymap.a" "$root/target/keymap-lib/"
shasum -a 256 "$root/target/keymap-lib/libsmart_keymap.a"
