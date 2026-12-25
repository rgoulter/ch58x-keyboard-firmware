#!/bin/sh
# Build a firmware image; never flash the board.
set -eu
cd "$(dirname "$0")/.."
sh tools/check-hal.sh
: "${CH58X_CLOCK_CALIBRATION_ARCHIVE:?set CH58X_CLOCK_CALIBRATION_ARCHIVE to the calibrated SDK archive}"
: "${SMART_KEYMAP_LIB_DIR:?set SMART_KEYMAP_LIB_DIR to the Smart Keymap archive directory}"
test -f "$CH58X_CLOCK_CALIBRATION_ARCHIVE"
test -f "$SMART_KEYMAP_LIB_DIR/libsmart_keymap.a"
# HAL's vendor calibration is part of the runtime, not an interchangeable keymap.
if [ "$(shasum -a 256 "$CH58X_CLOCK_CALIBRATION_ARCHIVE" | cut -d ' ' -f 1)" != d71566c6965ebed5f4831500ff60efabfc572b6d309a8148234522f78dcb7a79 ]; then
    echo "Calibration archive does not match the board-tested input." >&2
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
