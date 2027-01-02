// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/Profile/hidkbdservice.c and hiddev.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! Shared USB/BLE HID report map and the Smart Keymap payload formats.

pub const HID_RPT_ID_KEY_IN: u8 = 1;
pub const HID_RPT_ID_MOUSE_IN: u8 = 2;
pub const HID_RPT_ID_CONSUMER_IN: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    Keyboard,
    Mouse,
    Consumer,
}

impl ReportKind {
    pub const ALL: [Self; 3] = [Self::Keyboard, Self::Mouse, Self::Consumer];

    pub const fn id(self) -> u8 {
        match self {
            Self::Keyboard => HID_RPT_ID_KEY_IN,
            Self::Mouse => HID_RPT_ID_MOUSE_IN,
            Self::Consumer => HID_RPT_ID_CONSUMER_IN,
        }
    }

    pub const fn len(self) -> usize {
        match self {
            Self::Keyboard => 8,
            Self::Mouse => 5,
            Self::Consumer => 4,
        }
    }

    pub fn payload(self, report: &[u8; 8]) -> &[u8] {
        &report[..self.len()]
    }

    // USB report protocol prefixes the ID; boot protocol supports only the keyboard.
    pub fn usb_packet(self, report: &[u8; 8], boot: bool, packet: &mut [u8; 9]) -> Option<usize> {
        if boot {
            if self != Self::Keyboard {
                return None;
            }
            packet[..8].copy_from_slice(report);
            return Some(8);
        }
        packet[0] = self.id();
        packet[1..=self.len()].copy_from_slice(self.payload(report));
        Some(self.len() + 1)
    }
}

// Report map with Report IDs 1 (keyboard), 2 (mouse), 3 (consumer).
#[rustfmt::skip]
pub const REPORT_MAP: &[u8] = &[
    0x05, 0x01,                      // USAGE_PAGE (Generic Desktop)
    0x09, 0x06,                      // USAGE (Keyboard)
    0xa1, 0x01,                      // COLLECTION (Application)

        0x85, HID_RPT_ID_KEY_IN,     // REPORT_ID (1)
        0x05, 0x07,                  // USAGE_PAGE (Keyboard)
        0x19, 0xe0,                  // USAGE_MINIMUM (Keyboard LeftControl)
        0x29, 0xe7,                  // USAGE_MAXIMUM (Keyboard Right GUI)
        0x15, 0x00,                  // LOGICAL_MINIMUM (0)
        0x25, 0x01,                  // LOGICAL_MAXIMUM (1)
        0x75, 0x01,                  // REPORT_SIZE (1)
        0x95, 0x08,                  // REPORT_COUNT (8)
        0x81, 0x02,                  // INPUT (Data,Var,Abs)

        0x95, 0x01,                  // REPORT_COUNT (1)
        0x75, 0x08,                  // REPORT_SIZE (8)
        0x81, 0x01,                  // INPUT (Const) — C uses 0x01 not 0x03

        0x95, 0x05,                  // REPORT_COUNT (5)
        0x75, 0x01,                  // REPORT_SIZE (1)
        0x05, 0x08,                  // USAGE_PAGE (LEDs)
        0x19, 0x01,                  // USAGE_MINIMUM (Num Lock)
        0x29, 0x05,                  // USAGE_MAXIMUM (Kana)
        0x91, 0x02,                  // OUTPUT (Data,Var,Abs)

        0x95, 0x01,                  // REPORT_COUNT (1)
        0x75, 0x03,                  // REPORT_SIZE (3)
        0x91, 0x01,                  // OUTPUT (Const)

        0x95, 0x06,                  // REPORT_COUNT (6)
        0x75, 0x08,                  // REPORT_SIZE (8)
        0x15, 0x00,                  // LOGICAL_MINIMUM (0)
        0x26, 0xff, 0x00,            // LOGICAL_MAXIMUM (255)
        0x05, 0x07,                  // USAGE_PAGE (Keyboard)
        0x19, 0x00,                  // USAGE_MINIMUM
        0x29, 0x91,                  // USAGE_MAXIMUM (145)
        0x81, 0x00,                  // INPUT (Data,Ary,Abs)

    0xc0,                            // END_COLLECTION

    // Mouse
    0x05, 0x01,                      // USAGE_PAGE (Generic Desktop)
    0x09, 0x02,                      // USAGE (Mouse)
    0xa1, 0x01,                      // COLLECTION (Application)

        0x85, HID_RPT_ID_MOUSE_IN,   // REPORT_ID (2)
        0x09, 0x01,                  // USAGE (Pointer)
        0xa1, 0x00,                  // COLLECTION (Physical)

            0x05, 0x09,              // USAGE_PAGE (Buttons)
            0x19, 0x01,              // USAGE_MINIMUM (1)
            0x29, 0x08,              // USAGE_MAXIMUM (8)
            0x15, 0x00,              // LOGICAL_MINIMUM (0)
            0x25, 0x01,              // LOGICAL_MAXIMUM (1)
            0x75, 0x01,              // REPORT_SIZE (1)
            0x95, 0x08,              // REPORT_COUNT (8)
            0x81, 0x02,              // INPUT (Data,Var,Abs)

            0x05, 0x01,              // USAGE_PAGE (Generic Desktop)
            0x09, 0x30,              // USAGE (X)
            0x09, 0x31,              // USAGE (Y)
            0x09, 0x38,              // USAGE (Wheel)
            0x15, 0x81,              // LOGICAL_MINIMUM (-127)
            0x25, 0x7f,              // LOGICAL_MAXIMUM (127)
            0x75, 0x08,              // REPORT_SIZE (8)
            0x95, 0x03,              // REPORT_COUNT (3)
            0x81, 0x06,              // INPUT (Data,Var,Rel)

        0xc0,                        // END_COLLECTION (Physical)

        0x05, 0x0c,                  // USAGE_PAGE (Consumer)
        0x0a, 0x38, 0x02,            // USAGE (AC Pan)
        0x15, 0x81,                  // LOGICAL_MINIMUM (-127)
        0x25, 0x7f,                  // LOGICAL_MAXIMUM (127)
        0x75, 0x08,                  // REPORT_SIZE (8)
        0x95, 0x01,                  // REPORT_COUNT (1)
        0x81, 0x06,                  // INPUT (Data,Var,Rel)

    0xc0,                            // END_COLLECTION

    // Consumer Control
    0x05, 0x0c,                      // USAGE_PAGE (Consumer)
    0x09, 0x01,                      // USAGE (Consumer Control)
    0xa1, 0x01,                      // COLLECTION (Application)

        0x85, HID_RPT_ID_CONSUMER_IN,// REPORT_ID (3)
        0x19, 0x00,                  // USAGE_MINIMUM (0)
        0x2a, 0xff, 0x00,            // USAGE_MAXIMUM (255)
        0x15, 0x00,                  // LOGICAL_MINIMUM (0)
        0x26, 0xff, 0x00,            // LOGICAL_MAXIMUM (255)
        0x75, 0x08,                  // REPORT_SIZE (8)
        0x95, 0x04,                  // REPORT_COUNT (4)
        0x81, 0x00,                  // INPUT (Data,Ary,Abs)

    0xc0,                            // END_COLLECTION
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_map_input_lengths_match_payloads() {
        // Assemble: walk HID short items and count the bits in each Input report.
        let mut offset = 0;
        let mut size = 0;
        let mut count = 0;
        let mut id = 0;
        let mut bits = [0; 4];

        // Act:
        while offset < REPORT_MAP.len() {
            let prefix = REPORT_MAP[offset];
            offset += 1;
            let len = match prefix & 3 {
                3 => 4,
                n => n as usize,
            };
            let value = REPORT_MAP[offset..offset + len]
                .iter()
                .enumerate()
                .fold(0usize, |value, (i, byte)| value | (usize::from(*byte) << (i * 8)));
            offset += len;
            match prefix & 0xfc {
                0x74 => size = value,
                0x94 => count = value,
                0x84 => id = value,
                0x80 => bits[id] += size * count,
                _ => {}
            }
        }

        // Assert:
        assert_eq!(bits[0], 0);
        for kind in ReportKind::ALL {
            assert_eq!(bits[kind.id() as usize], kind.len() * 8);
        }
    }

    #[test]
    fn usb_and_ble_report_payloads_preserve_all_fields() {
        let keyboard = [2, 0, 4, 0, 0, 0, 0, 0];
        let mouse = [1, 0xfe, 3, 0xff, 4, 0, 0, 0];
        let consumer = [0xe9, 0xea, 0xcd, 0, 0, 0, 0, 0];
        let mut packet = [0; 9];

        for (kind, report, expected) in [
            (ReportKind::Keyboard, keyboard, &[1, 2, 0, 4, 0, 0, 0, 0, 0][..]),
            (ReportKind::Mouse, mouse, &[2, 1, 0xfe, 3, 0xff, 4][..]),
            (ReportKind::Consumer, consumer, &[3, 0xe9, 0xea, 0xcd, 0][..]),
        ] {
            let len = kind.usb_packet(&report, false, &mut packet).unwrap();

            assert_eq!(&packet[..len], expected);
            assert_eq!(kind.payload(&report), &expected[1..]);
        }
    }

    #[test]
    fn boot_protocol_keeps_the_original_keyboard_report_only() {
        let keyboard = [2, 0, 4, 0, 0, 0, 0, 0];
        let mut packet = [0; 9];

        let len = ReportKind::Keyboard.usb_packet(&keyboard, true, &mut packet);

        assert_eq!(len, Some(8));
        assert_eq!(&packet[..8], &keyboard);
        assert_eq!(ReportKind::Mouse.usb_packet(&keyboard, true, &mut packet), None);
        assert_eq!(ReportKind::Consumer.usb_packet(&keyboard, true, &mut packet), None);
    }
}
