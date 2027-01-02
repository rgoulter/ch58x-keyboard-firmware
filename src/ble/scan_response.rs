// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/APP/hidkbd.c and Profile/hiddev.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! BLE scan response advertising the HID and optional Battery Service UUIDs.

// Desired connection interval (units of 1.25 ms).
pub const DEFAULT_DESIRED_MIN_CONN_INTERVAL: u16 = 8;
pub const DEFAULT_DESIRED_MAX_CONN_INTERVAL: u16 = 8;

const ADTYPE_SLAVE_CONN_INTERVAL_RANGE: u8 = 0x12;
const ADTYPE_16BIT_MORE: u8 = 0x02;
const ADTYPE_POWER_LEVEL: u8 = 0x0a;
const HID_SERV_UUID: u16 = 0x1812;
#[cfg(feature = "ble-battery-service")]
const BATT_SERV_UUID: u16 = 0x180f;

#[cfg(not(feature = "ble-battery-service"))]
#[rustfmt::skip]
pub static SCAN_RSP_DATA: &[u8] = &[
    0x05, ADTYPE_SLAVE_CONN_INTERVAL_RANGE,
    DEFAULT_DESIRED_MIN_CONN_INTERVAL.to_le_bytes()[0], DEFAULT_DESIRED_MIN_CONN_INTERVAL.to_le_bytes()[1],
    DEFAULT_DESIRED_MAX_CONN_INTERVAL.to_le_bytes()[0], DEFAULT_DESIRED_MAX_CONN_INTERVAL.to_le_bytes()[1],

    0x03, ADTYPE_16BIT_MORE,
    HID_SERV_UUID.to_le_bytes()[0], HID_SERV_UUID.to_le_bytes()[1],

    0x02, ADTYPE_POWER_LEVEL, 0,
];

#[cfg(feature = "ble-battery-service")]
#[rustfmt::skip]
pub static SCAN_RSP_DATA: &[u8] = &[
    0x05, ADTYPE_SLAVE_CONN_INTERVAL_RANGE,
    DEFAULT_DESIRED_MIN_CONN_INTERVAL.to_le_bytes()[0], DEFAULT_DESIRED_MIN_CONN_INTERVAL.to_le_bytes()[1],
    DEFAULT_DESIRED_MAX_CONN_INTERVAL.to_le_bytes()[0], DEFAULT_DESIRED_MAX_CONN_INTERVAL.to_le_bytes()[1],

    0x05, ADTYPE_16BIT_MORE,
    HID_SERV_UUID.to_le_bytes()[0], HID_SERV_UUID.to_le_bytes()[1],
    BATT_SERV_UUID.to_le_bytes()[0], BATT_SERV_UUID.to_le_bytes()[1],

    0x02, ADTYPE_POWER_LEVEL, 0,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(feature = "ble-battery-service"))]
    fn advertises_hid_only() {
        assert_eq!(
            SCAN_RSP_DATA,
            &[0x05, 0x12, 8, 0, 8, 0, 0x03, 0x02, 0x12, 0x18, 0x02, 0x0a, 0],
        );
    }

    #[test]
    #[cfg(feature = "ble-battery-service")]
    fn advertises_hid_and_battery() {
        assert_eq!(
            SCAN_RSP_DATA,
            &[0x05, 0x12, 8, 0, 8, 0, 0x05, 0x02, 0x12, 0x18, 0x0f, 0x18, 0x02, 0x0a, 0],
        );
    }
}
