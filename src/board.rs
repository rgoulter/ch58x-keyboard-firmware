// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/USB/Device/CompoundDev/src/Main.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

// USB descriptors for the keyboard and vendor status interfaces.

// Endpoint zero can carry at most 64 bytes per packet,
// which matches the bMaxPacketSize0 field in the device descriptor.
pub const EP0_SIZE: u8 = 0x40;

// The composite device exposes the keyboard and a vendor status interface.
pub const INTERFACE_COUNT: u8 = 2;

// The vendor-defined status interface is separate from the keyboard interface.
pub const STATUS_INTERFACE: u8 = 1;
const STATUS_REPORT_SIZE: u8 = crate::status_report::REPORT_SIZE as u8;

// The highest interface index is one, since interface numbering starts at zero.
pub const INTERFACE_MAX_INDEX: u8 = 1;

// The device descriptor identifies the device class, vendor, and product,
// and it reports the endpoint-zero packet size to the host.
#[rustfmt::skip]
pub const DEV_DESCR: [u8; 18] = [
    0x12, 0x01, // bLength, bDescriptorType.
    0x10, 0x01, // bcdUSB.
    0x00, 0x00, 0x00, EP0_SIZE, // Class, subclass, protocol, max packet size.
    0x3d, 0x41, // idVendor.
    0x07, 0x21, // idProduct.
    0x00, 0x00, // bcdDevice.
    0x01, 0x02, 0x00, 0x01, // Manufacturer, product, serial, configurations.
];

// Neither boot subclass nor boot protocol applies to the status interface.
const SECOND_HID_SUBCLASS: u8 = 0;
const SECOND_HID_PROTOCOL: u8 = 0;

// The configuration descriptor bundles the configuration, interface, HID,
// and endpoint descriptors that the host reads as one block.
#[rustfmt::skip]
pub const CFG_DESCR: [u8; 59] = [
    0x09, 0x02, 0x3b, 0x00, 0x02, 0x01, 0x00, 0xA0, 0x32, // Configuration descriptor.
    0x09, 0x04, 0x00, 0x00, 0x01, 0x03, 0x01, 0x01, 0x00, // Interface descriptor for keyboard.
    0x09, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, 0x3e, 0x00, // HID class descriptor.
    0x07, 0x05, 0x81, 0x03, 0x08, 0x00, 0x0a, // Endpoint descriptor.
    0x09, 0x04, STATUS_INTERFACE, 0x00, 0x01, 0x03, SECOND_HID_SUBCLASS, SECOND_HID_PROTOCOL, 0x00,
    0x09, 0x21, 0x10, 0x01, 0x00, 0x01, 0x22, STATUS_REP_DESC.len() as u8, 0x00,
    0x07, 0x05, 0x82, 0x03, 0x04, 0x00, 0x0a, // Endpoint descriptor.
];

// The device qualifier descriptor reports how the device would behave
// at the other USB speed.
#[rustfmt::skip]
pub const QUAL_DESCR: [u8; 10] = [
    0x0A, 0x06, // bLength, bDescriptorType.
    0x00, 0x02, // bcdUSB.
    0xFF, 0x00, 0xFF, 0x40, // Class, subclass, protocol, max packet size.
    0x01, 0x00, // Configurations, reserved.
];

// The language-ID string descriptor reports the single LANGID
// that the string descriptors use.
#[rustfmt::skip]
pub const LANG_DESCR: [u8; 4] = [
    0x04, 0x03, // bLength, bDescriptorType.
    0x09, 0x04, // wLANGID.
];

// The manufacturer string descriptor carries the UTF-16LE text "wch.cn".
#[rustfmt::skip]
pub const MANUF_DESCR: [u8; 14] = [
    0x0E, 0x03, // bLength, bDescriptorType.
    b'w', 0, b'c', 0, b'h', 0, // UTF-16LE characters.
    b'.', 0, b'c', 0, b'n', 0, // UTF-16LE characters.
];

// The product string descriptor carries the UTF-16LE text "CH58x".
#[rustfmt::skip]
pub const PROD_DESCR: [u8; 12] = [
    0x0C, 0x03, // bLength, bDescriptorType.
    b'C', 0, b'H', 0, b'5', 0, // UTF-16LE characters.
    b'8', 0, b'x', 0, // UTF-16LE characters.
];

// The keyboard report descriptor tells the host how to interpret
// the eight-byte keyboard input reports.
#[rustfmt::skip]
pub const KEY_REP_DESC: [u8; 62] = [
    0x05, 0x01,                      // Usage Page (Generic Desktop)
    0x09, 0x06,                      // Usage (Keyboard)
    0xa1, 0x01,                      // Collection (Application)

        0x05, 0x07,                  // Usage Page (Keyboard)
        0x19, 0xe0,                  // Usage Minimum (Left Control)
        0x29, 0xe7,                  // Usage Maximum (Right GUI)
        0x15, 0x00,                  // Logical Minimum (0)
        0x25, 0x01,                  // Logical Maximum (1)
        0x75, 0x01,                  // Report Size (1)
        0x95, 0x08,                  // Report Count (8)
        0x81, 0x02,                  // Input (Data, Variable, Absolute)

        0x95, 0x01,                  // Report Count (1)
        0x75, 0x08,                  // Report Size (8)
        0x81, 0x01,                  // Input (Constant)

        0x95, 0x03,                  // Report Count (3)
        0x75, 0x01,                  // Report Size (1)
        0x05, 0x08,                  // Usage Page (LEDs)
        0x19, 0x01,                  // Usage Minimum (Num Lock)
        0x29, 0x03,                  // Usage Maximum (Scroll Lock)
        0x91, 0x02,                  // Output (Data, Variable, Absolute)

        0x95, 0x05,                  // Report Count (5)
        0x75, 0x01,                  // Report Size (1)
        0x91, 0x01,                  // Output (Constant)

        0x95, 0x06,                  // Report Count (6)
        0x75, 0x08,                  // Report Size (8)
        0x26, 0xff, 0x00,            // Logical Maximum (255)
        0x05, 0x07,                  // Usage Page (Keyboard)
        0x19, 0x00,                  // Usage Minimum (0)
        0x29, 0x91,                  // Usage Maximum (145)
        0x81, 0x00,                  // Input (Data, Array, Absolute)

    0xc0,                            // End Collection
];

// Read-only vendor-defined status feature report.
#[rustfmt::skip]
pub const STATUS_REP_DESC: [u8; 21] = [
    0x06, 0x00, 0xff,                // Usage Page (Vendor-defined)
    0x09, 0x01,                      // Usage (1)
    0xa1, 0x01,                      // Collection (Application)

        0x09, 0x02,                  // Usage (Status)
        0x15, 0x00,                  // Logical Minimum (0)
        0x26, 0xff, 0x00,            // Logical Maximum (255)
        0x75, 0x08,                  // Report Size (8)
        0x95, STATUS_REPORT_SIZE,    // Report Count (32)
        0xb1, 0x02,                  // Feature (Data, Variable, Absolute)

    0xc0,                            // End Collection
];

// Offset 18 marks the start of the keyboard HID class descriptor
// inside the configuration descriptor.
pub const CFG_HID_KEY_OFFSET: usize = 18;

// Offset 43 marks the start of the status HID class descriptor
// inside the configuration descriptor.
pub const CFG_HID_STATUS_OFFSET: usize = 43;

// Each HID class descriptor is nine bytes long,
// as its bLength field reports.
pub const HID_DESC_LEN: usize = 9;

// The other-speed configuration is built by copying the configuration descriptor
// and replacing its type byte with the other-speed value.
// The copy runs in a const context, so it iterates by index instead of slicing.
const fn build_other_speed_cfg() -> [u8; 59] {
    let mut out = [0u8; 59];
    out[0] = 0x09;
    out[1] = 0x07;
    let mut i = 2;
    while i < 59 {
        out[i] = CFG_DESCR[i];
        i += 1;
    }
    out
}

// The other-speed configuration descriptor shares the tail of the configuration descriptor
// and differs only in its descriptor-type byte.
#[rustfmt::skip]
pub const OTHER_SPEED_CFG_DESCR: [u8; 59] = build_other_speed_cfg();

// This helper checks that the other-speed descriptor tail still matches
// the configuration descriptor tail byte for byte.
const fn other_speed_tail_matches() -> bool {
    let mut i = 2;
    while i < 59 {
        if OTHER_SPEED_CFG_DESCR[i] != CFG_DESCR[i] {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = assert!(EP0_SIZE == 0x40);
const _: () = assert!(INTERFACE_COUNT == 2);
const _: () = assert!(INTERFACE_MAX_INDEX as u16 + 1 == INTERFACE_COUNT as u16);
const _: () = assert!(DEV_DESCR.len() == 18);
const _: () = assert!(DEV_DESCR[0] == 0x12);
const _: () = assert!(DEV_DESCR[1] == 0x01);
const _: () = assert!(DEV_DESCR[7] == EP0_SIZE);
const _: () = assert!(CFG_DESCR.len() == 59);
const _: () = assert!(CFG_DESCR[0] == 0x09);
const _: () = assert!(CFG_DESCR[1] == 0x02);
const _: () = assert!(CFG_DESCR[2] as u16 | ((CFG_DESCR[3] as u16) << 8) == CFG_DESCR.len() as u16);
const _: () = assert!(CFG_DESCR[4] == INTERFACE_COUNT);
const _: () = assert!(QUAL_DESCR.len() == 10);
const _: () = assert!(QUAL_DESCR[0] == 0x0A);
const _: () = assert!(QUAL_DESCR[1] == 0x06);
const _: () = assert!(LANG_DESCR.len() == 4);
const _: () = assert!(LANG_DESCR[0] == 0x04);
const _: () = assert!(LANG_DESCR[1] == 0x03);
const _: () = assert!(MANUF_DESCR.len() == 14);
const _: () = assert!(MANUF_DESCR[0] == 0x0E);
const _: () = assert!(MANUF_DESCR[1] == 0x03);
const _: () = assert!(PROD_DESCR.len() == 12);
const _: () = assert!(PROD_DESCR[0] == 0x0C);
const _: () = assert!(PROD_DESCR[1] == 0x03);
const _: () = assert!(KEY_REP_DESC.len() == 62);
const _: () = assert!(STATUS_REP_DESC.len() == 21);
const _: () = assert!(CFG_HID_KEY_OFFSET == 18);
const _: () = assert!(CFG_HID_STATUS_OFFSET == 43);
const _: () = assert!(HID_DESC_LEN == 9);
const _: () = assert!(CFG_DESCR[CFG_HID_KEY_OFFSET] == 0x09);
const _: () = assert!(CFG_DESCR[CFG_HID_KEY_OFFSET + 1] == 0x21);
const _: () = assert!(CFG_DESCR[CFG_HID_STATUS_OFFSET] == 0x09);
const _: () = assert!(CFG_DESCR[CFG_HID_STATUS_OFFSET + 1] == 0x21);
const _: () = assert!(
    CFG_DESCR[CFG_HID_KEY_OFFSET + 7] as u16 | ((CFG_DESCR[CFG_HID_KEY_OFFSET + 8] as u16) << 8)
        == KEY_REP_DESC.len() as u16
);
const _: () = assert!(
    CFG_DESCR[CFG_HID_STATUS_OFFSET + 7] as u16 | ((CFG_DESCR[CFG_HID_STATUS_OFFSET + 8] as u16) << 8)
        == STATUS_REP_DESC.len() as u16
);
const _: () = assert!(OTHER_SPEED_CFG_DESCR.len() == CFG_DESCR.len());
const _: () = assert!(OTHER_SPEED_CFG_DESCR[0] == 0x09);
const _: () = assert!(OTHER_SPEED_CFG_DESCR[1] == 0x07);
const _: () = assert!(OTHER_SPEED_CFG_DESCR[2] == CFG_DESCR[2]);
const _: () = assert!(OTHER_SPEED_CFG_DESCR[58] == CFG_DESCR[58]);
const _: () = assert!(other_speed_tail_matches());
