#!/bin/sh
# Cross-build a firmware image.
set -eu
cd "$(dirname "$0")/.."
library_directory="${1:?provide the Smart Keymap archive directory}"
name="${2:?provide the image name}"
board_file="${3:?provide a board file}"
features="${4:-}"
mkdir -p target/board
sh tools/generate-board.sh "$board_file" target/board
BOARD_RS="$(realpath target/board/board.rs)"
export BOARD_RS
if [ ! -f "$library_directory/libsmart_keymap.a" ]; then
    printf 'No Smart Keymap library in %s\n' "$library_directory" >&2
    exit 1
fi
SMART_KEYMAP_LIB_DIR=$(realpath "$library_directory")
export SMART_KEYMAP_LIB_DIR

cargo build \
    --release \
    --locked \
    --bin dual-mode-keyboard \
    --features "$features" \
    --jobs 1

target=riscv32imac-unknown-none-elf
host=$(rustc -Vv | sed -n 's/^host: //p')
llvm_objcopy="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-objcopy"
mkdir -p target/flash
cp "target/$target/release/dual-mode-keyboard" "target/flash/$name.elf"
"$llvm_objcopy" -O binary "target/flash/$name.elf" "target/flash/$name.bin"
cd target/flash
sha256sum "$name.bin" | tee "$name.bin.sha256"
