#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
revision=b1a5d4d476877a4bb2321aaded5d0c3f857b0561
if [ ! -d deps/ch58x-hal/.git ]; then
    echo "Prepare the pinned HAL first: just prepare-hal /path/to/ch58x-hal" >&2
    exit 1
fi
if [ "$(git -C deps/ch58x-hal rev-parse HEAD)" != "$revision" ] ||
   [ -n "$(git -C deps/ch58x-hal status --porcelain --untracked-files=no)" ]; then
    echo "HAL must be a clean checkout at $revision" >&2
    exit 1
fi
