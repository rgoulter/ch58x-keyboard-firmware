#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

mkdir -p target/host-tests
sh tools/generate-board.sh ncl/boards/wabble60.ncl target/host-tests
export BOARD_RS="$(realpath target/host-tests/board.rs)"
rustc \
    --edition=2021 \
    --test \
    --emit link=target/host-tests/host \
    tests/host.rs
target/host-tests/host

mkdir -p target/host-tests/alternate
sh tools/generate-board.sh tests/alternate-board.ncl target/host-tests/alternate
BOARD_RS="$(realpath target/host-tests/alternate/board.rs)" \
    rustc \
        --edition=2021 \
        --test \
        --emit link=target/host-tests/alternate/host \
        tests/alternate_board.rs
target/host-tests/alternate/host

mkdir -p target/host-tests/minimal
sh tools/generate-board.sh tests/minimal-board.ncl target/host-tests/minimal
BOARD_RS="$(realpath target/host-tests/minimal/board.rs)" \
    rustc \
        --edition=2021 \
        --test \
        --emit link=target/host-tests/minimal/host \
        tests/minimal_board.rs
target/host-tests/minimal/host

rustc \
    --edition=2021 \
    --test \
    --cfg 'feature="ble-battery-service"' \
    --emit link=target/host-tests/scan-response-battery-service \
    src/ble/scan_response.rs
target/host-tests/scan-response-battery-service

python3 -m unittest discover -s tools -p 'test_*.py'
