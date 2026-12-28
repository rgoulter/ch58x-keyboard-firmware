#!/bin/sh
# Install the authorized, verified SDK input into the ignored local inputs directory.
set -eu
source_archive=${1:?provide the SDK clock calibration archive}
case "$source_archive" in
    /*) ;;
    *) source_archive="$PWD/$source_archive" ;;
esac
cd "$(dirname "$0")/.."
sh tools/check-calibration.sh "$source_archive"
mkdir -p inputs
temporary=$(mktemp inputs/.clock-calibration.XXXXXX)
trap 'rm -f "$temporary"' EXIT HUP INT TERM
cp "$source_archive" "$temporary"
sh tools/check-calibration.sh "$temporary"
mv "$temporary" inputs/libch58x_clock_calibration.a
