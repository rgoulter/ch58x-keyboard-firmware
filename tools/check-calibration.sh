#!/bin/sh
# Verify the board-tested SDK clock calibration archive.
set -eu
archive=${1:?provide the SDK clock calibration archive}
if [ ! -f "$archive" ]; then
    echo "Calibration archive not found: $archive" >&2
    exit 1
fi
expected=d71566c6965ebed5f4831500ff60efabfc572b6d309a8148234522f78dcb7a79
actual=$(shasum -a 256 "$archive" | cut -d ' ' -f 1)
if [ "$actual" != "$expected" ]; then
    echo "Calibration archive does not match the board-tested input." >&2
    exit 1
fi
