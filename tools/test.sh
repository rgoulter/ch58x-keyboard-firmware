#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/host-tests
rustc --edition=2021 --test tests/host.rs \
    -o target/host-tests/host
target/host-tests/host
python3 -m unittest discover -s tools -p 'test_*.py'
