#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/host-tests
sh tools/generate-board.sh ncl/boards/wabble60.ncl target/host-tests
export BOARD_RS="$(realpath target/host-tests/board.rs)"
rustc --edition=2021 --test tests/host.rs \
    -o target/host-tests/host
target/host-tests/host
mkdir -p target/host-tests/alternate
sh tools/generate-board.sh tests/alternate-board.ncl target/host-tests/alternate
BOARD_RS="$(realpath target/host-tests/alternate/board.rs)" rustc --edition=2021 --test tests/alternate_board.rs \
    -o target/host-tests/alternate/host
target/host-tests/alternate/host
mkdir -p target/host-tests/minimal
sh tools/generate-board.sh tests/minimal-board.ncl target/host-tests/minimal
BOARD_RS="$(realpath target/host-tests/minimal/board.rs)" rustc --edition=2021 --test tests/minimal_board.rs \
    -o target/host-tests/minimal/host
target/host-tests/minimal/host
python3 -m unittest discover -s tools -p 'test_*.py'
