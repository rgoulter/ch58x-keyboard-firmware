#!/bin/sh
# Build a firmware image; never flash the board.
set -eu
cd "$(dirname "$0")/.."
sh tools/check-hal.sh
# Prepared inputs are local to the checkout; callers can override either archive.
export CH58X_CLOCK_CALIBRATION_ARCHIVE="${CH58X_CLOCK_CALIBRATION_ARCHIVE:-$PWD/inputs/libch58x_clock_calibration.a}"
export SMART_KEYMAP_LIB_DIR="${SMART_KEYMAP_LIB_DIR:-$PWD/target/keymap-lib}"
sh tools/check-calibration.sh "$CH58X_CLOCK_CALIBRATION_ARCHIVE"
if [ ! -f "$SMART_KEYMAP_LIB_DIR/libsmart_keymap.a" ]; then
    echo "Prepare Smart Keymap first: just keymap /path/to/smart-keymap /path/to/keymap.ncl" >&2
    exit 1
fi
case "$(rustc -V)" in
    *771916f90*) ;;
    *) echo "Use the pinned nightly-2026-08-09 toolchain." >&2; exit 1 ;;
esac
cargo build --release --locked --bin dual-mode-keyboard -j1 "$@"
target=riscv32imac-unknown-none-elf
host=$(rustc -Vv | sed -n 's/^host: //p')
llvm_objcopy="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-objcopy"
mkdir -p target/flash
cp "target/$target/release/dual-mode-keyboard" target/flash/wabble60.elf
"$llvm_objcopy" -O binary target/flash/wabble60.elf target/flash/wabble60.bin
shasum -a 256 target/flash/wabble60.bin
