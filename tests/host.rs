// Host tests of the same modules used by the embedded binary. No hardware mocks.
#![allow(dead_code)]

#[path = "../src/route.rs"]
mod route;
#[path = "../src/full_route.rs"]
mod full_route;
#[path = "../src/transport_policy/mod.rs"]
#[allow(unused_imports)]
mod transport_policy;
#[path = "../src/wabble.rs"]
mod wabble;
#[path = "../src/keymap.rs"]
mod keymap;
#[path = "../src/usb_proto.rs"]
mod usb_proto;
#[path = "../src/isr_cell.rs"]
mod isr_cell;
#[path = "../src/physical_passkey.rs"]
mod physical_passkey;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/conn_interval.rs"]
mod conn_interval;
