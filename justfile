default:
    @just --list

# Provision the unpublished, pinned HAL from an existing local repository.
prepare-hal source:
    sh tools/prepare-hal.sh "{{source}}"

# Install the authorized, pinned SDK clock calibration archive.
prepare-calibration archive:
    sh tools/prepare-calibration.sh "{{archive}}"

# Build the C ABI static library from a Nickel keymap (Smart Keymap checkout at cb2f834b).
keymap source keymap:
    sh tools/build-keymap.sh "{{source}}" "{{keymap}}"

# Cross-build using the prepared SDK calibration and Smart Keymap archives.
build *args:
    sh tools/build.sh {{args}}

# Test transport routing, matrix mapping, passkey handling, USB requests and diagnostics on host.
test:
    sh tools/test.sh

# Read only the Linux USB diagnostic interface (requires attached WABBLE).
status:
    python3 tools/read_status.py
