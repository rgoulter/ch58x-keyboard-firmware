use std::env;
use std::path::PathBuf;

fn main() {
    let board = PathBuf::from(env::var_os("BOARD_RS").expect("set BOARD_RS to the generated board Rust file"));
    assert!(board.is_file(), "missing {}", board.display());
    println!("cargo:rerun-if-env-changed=BOARD_RS");
    println!("cargo:rerun-if-changed={}", board.display());
    let keymap = PathBuf::from(
        env::var_os("SMART_KEYMAP_LIB_DIR").expect("set SMART_KEYMAP_LIB_DIR to the keymap archive directory"),
    );
    let archive = keymap.join("libsmart_keymap.a");
    assert!(archive.is_file(), "missing {}", archive.display());
    println!("cargo:rustc-link-search=native={}", keymap.display());
    println!("cargo:rerun-if-env-changed=SMART_KEYMAP_LIB_DIR");
    println!("cargo:rerun-if-changed={}", archive.display());
}
