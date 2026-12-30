// Exercise the same matrix and passkey code with a different physical layout.
#![allow(dead_code)]
#[path = "../src/matrix.rs"]
mod matrix;
#[path = "../src/physical_passkey.rs"]
mod physical_passkey;

#[test]
fn alternate_mapping_uses_configured_indices_and_holes() {
    assert_eq!(matrix::KEYS, 13);
    assert_eq!(matrix::key_index(0, 0), Some(12));
    assert_eq!(matrix::key_index(2, 2), None);
    assert_eq!(matrix::DIGITS[0], 9);
    assert_eq!(matrix::ENTER, 10);
}
