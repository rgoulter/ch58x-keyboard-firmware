#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/host-tests
rustc --edition=2021 --test tests/host.rs \
    --cfg 'feature="dual-mode-wabble60-keymap"' \
    --cfg 'feature="dual-mode-wabble60-passkey"' \
    --cfg 'feature="dual-mode-wabble60-passkey-status"' \
    --cfg 'feature="dual-mode-wabble60-fast-conn"' \
    --cfg 'feature="dual-mode-wabble60-preferred-conn"' \
    -o target/host-tests/host
target/host-tests/host
python3 -m unittest discover -s tools -p 'test_*.py'
