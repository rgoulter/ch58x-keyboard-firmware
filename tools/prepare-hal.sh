#!/bin/sh
# Prepare an independent, ignored checkout of the exact HAL source.
set -eu
cd "$(dirname "$0")/.."
revision=73633ddfae314e130842968a9610e7aca6ba7840
source_repository=${1:?provide a local ch58x-hal repository containing $revision}
if [ -e deps/ch58x-hal ]; then
    echo "deps/ch58x-hal already exists; checking it instead of replacing it."
else
    git -C "$source_repository" cat-file -e "$revision^{commit}"
    mkdir -p deps
    git clone --quiet --no-checkout --no-hardlinks "$source_repository" deps/ch58x-hal
    git -C deps/ch58x-hal checkout --quiet --detach "$revision"
fi
exec sh tools/check-hal.sh
