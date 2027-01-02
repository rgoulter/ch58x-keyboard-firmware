// Host tests of the same modules used by the embedded binary. No hardware mocks.
#![allow(dead_code)]

#[path = "../src/conn_interval.rs"]
mod conn_interval;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/full_route.rs"]
mod full_route;
#[path = "../src/hid_report.rs"]
mod hid_report;
#[path = "../src/isr_cell.rs"]
mod isr_cell;
#[path = "../src/keymap.rs"]
mod keymap;
#[path = "../src/matrix.rs"]
mod matrix;
#[path = "../src/physical_passkey.rs"]
mod physical_passkey;
#[path = "../src/route.rs"]
mod route;
#[path = "../src/ble/scan_response.rs"]
mod scan_response;
#[path = "../src/status_report.rs"]
mod status_report;
#[path = "../src/transport_policy/mod.rs"]
#[allow(unused_imports)]
mod transport_policy;
#[path = "../src/usb_proto.rs"]
mod usb_proto;

#[test]
fn wabble60_matrix_matches_physical_layout() {
    for c in 0..8 {
        for r in 0..8 {
            let i = c * 8 + r;
            let expected = (i < 60).then_some(i % 5 * 12 + i / 5);
            assert_eq!(matrix::key_index(c, r), expected);
        }
    }
}

#[test]
fn wabble60_passkey_positions_match_physical_layout() {
    assert_eq!(matrix::DIGITS, [10, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(matrix::ENTER, 55);
    assert_eq!(matrix::BACKSPACE, Some(23));
    assert_eq!(matrix::ESCAPE, Some(24));
}
