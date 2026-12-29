set shell := ["sh", "-eu", "-c"]

keymap_path := env_var_or_default("SMART_KEYMAP_CUSTOM_KEYMAP", "submodules/smart-keyboard-config/keymaps/ortho-5x12/keymap.ncl")
keymap_lib := justfile_directory() + "/target/keymap/riscv32imac-unknown-none-elf/release"

default:
    @just --list

# Generate the Smart Keymap library for a 60-key layout.
keymap keymap_file=keymap_path:
    sh tools/build-keymap.sh {{quote(keymap_file)}}

# Build dual-mode keyboard firmware.
build keymap_file=keymap_path: (keymap keymap_file)
    sh tools/build.sh {{quote(keymap_lib)}} wabble60

# Build against an existing Smart Keymap library.
build-reference library_directory:
    sh tools/build.sh {{quote(library_directory)}} wabble60-reference

# Exercise transport routing, matrix mapping, passkey handling, USB requests and diagnostics.
test:
    sh tools/test.sh

fmt-check:
    rustfmt --edition 2021 --check src/main.rs tests/host.rs build.rs

check: fmt-check test build

# Read the vendor USB diagnostic interface (Linux).
status:
    python3 tools/read_status.py
