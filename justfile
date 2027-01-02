set shell := ["sh", "-eu", "-c"]

keymap_path := env_var_or_default("SMART_KEYMAP_CUSTOM_KEYMAP", "ncl/keymaps/ortho-5x12-qwerty.ncl")
board_path := env_var_or_default("CH58X_BOARD", "ncl/boards/wabble60.ncl")
keymap_lib := justfile_directory() + "/target/keymap/riscv32imac-unknown-none-elf/release"

default:
    @just --list

# Generate the Smart Keymap library.
keymap keymap_file=keymap_path:
    sh tools/build-keymap.sh {{quote(keymap_file)}}

# Build dual-mode keyboard firmware.
build keymap_file=keymap_path board_file=board_path features="":
    sh tools/check-key-count.sh {{quote(board_file)}} {{quote(keymap_file)}}
    sh tools/build-keymap.sh {{quote(keymap_file)}}
    sh tools/build.sh {{quote(keymap_lib)}} "$(basename {{quote(board_file)}} .ncl)" {{quote(board_file)}} {{quote(features)}}

# Build against an existing Smart Keymap library.
build-reference library_directory board_file=board_path features="":
    sh tools/build.sh {{quote(library_directory)}} "$(basename {{quote(board_file)}} .ncl)-reference" {{quote(board_file)}} {{quote(features)}}

# Exercise transport routing, matrix mapping, passkey handling, USB requests and diagnostics.
test:
    sh tools/test.sh

fmt-check:
    rustfmt --edition 2021 --check src/main.rs tests/host.rs tests/alternate_board.rs tests/minimal_board.rs build.rs

# Cross-build a non-WABBLE board configuration, then leave the default image ready.
check-alternate:
    just build tests/alternate-keymap.ncl tests/alternate-board.ncl

# Cross-build with the optional Battery Service enabled.
check-battery-service:
    just build {{quote(keymap_path)}} {{quote(board_path)}} ble-battery-service

check: fmt-check test check-alternate check-battery-service build

# Read the vendor USB diagnostic interface (Linux).
status:
    python3 tools/read_status.py
