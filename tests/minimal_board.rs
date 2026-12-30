// Exercise physical passkey entry on a board without edit or cancel keys.
#![allow(dead_code)]
#[path = "../src/matrix.rs"]
mod matrix;
#[path = "../src/physical_passkey.rs"]
mod physical_passkey;

#[test]
fn minimal_passkey_configuration_has_no_optional_keys() {
    assert_eq!(matrix::KEYS, 11);
    assert_eq!(matrix::BACKSPACE, None);
    assert_eq!(matrix::ESCAPE, None);
}
