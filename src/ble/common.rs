// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/APP/hidkbd.c and Profile/hiddev.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! Shared advertising, connection and application-event definitions.

use ch58x_hal as hal;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use hal::ble::ffi::{
    GAP_ADTYPE_16BIT_MORE, GAP_ADTYPE_APPEARANCE, GAP_ADTYPE_FLAGS, GAP_ADTYPE_FLAGS_BREDR_NOT_SUPPORTED,
    GAP_ADTYPE_FLAGS_LIMITED, GAP_ADTYPE_LOCAL_NAME_COMPLETE, GAP_ADTYPE_POWER_LEVEL,
    GAP_ADTYPE_SLAVE_CONN_INTERVAL_RANGE,
};
use hal::ble::gatt_uuid;

pub const fn lo_u16(x: u16) -> u8 {
    (x & 0xff) as u8
}
pub const fn hi_u16(x: u16) -> u8 {
    (x >> 8) as u8
}

// ---------------------------------------------------------------------------
// Conn-param (only after CONNECTED)
// ---------------------------------------------------------------------------

/// C hidkbd.c defaults (units of 1.25 ms / 10 ms)
pub const DEFAULT_DESIRED_MIN_CONN_INTERVAL: u16 = 8;
pub const DEFAULT_DESIRED_MAX_CONN_INTERVAL: u16 = 8;
pub const DEFAULT_DESIRED_SLAVE_LATENCY: u16 = 0;
pub const DEFAULT_DESIRED_CONN_TIMEOUT: u16 = 500;

// ---------------------------------------------------------------------------
// C hiddev.c advertising intervals (units of 0.625 ms) and LIM timeout (seconds)
// ---------------------------------------------------------------------------

pub const HID_INITIAL_ADV_INT_MIN: u16 = 48;
pub const HID_INITIAL_ADV_INT_MAX: u16 = 80;
pub const HID_HIGH_ADV_INT_MIN: u16 = 32;
pub const HID_HIGH_ADV_INT_MAX: u16 = 48;
pub const HID_LOW_ADV_INT_MIN: u16 = 160;
pub const HID_LOW_ADV_INT_MAX: u16 = 160;
pub const HID_INITIAL_ADV_TIMEOUT_SECS: u16 = 60;
pub const HID_HIGH_ADV_TIMEOUT_SECS: u16 = 5;
/// 0 = continuous in C low-adv path
pub const HID_LOW_ADV_TIMEOUT_SECS: u16 = 0;

pub const HID_RPT_ID_KEY_IN: u8 = 1;
pub const HID_RPT_ID_MOUSE_IN: u8 = 2;
pub const HID_RPT_ID_CONSUMER_IN: u8 = 3;
pub const HID_REPORT_TYPE_INPUT: u8 = 1;

/// TMOS app-task event: run PeripheralStartDevice (C START_DEVICE_EVT).
pub const START_DEVICE_EVT: u16 = 0x0001;

#[derive(Debug)]
pub enum AppEvent {
    Connected(u16),
    Disconnected(u16),
    BecameSecure(u16),
    HidReportSubscribed(u16),
    HidReportUnsubscribed(u16),
}

pub static APP_CHANNEL: Channel<CriticalSectionRawMutex, AppEvent, 8> = Channel::new();

// ---------------------------------------------------------------------------
// Scan response data.
// ---------------------------------------------------------------------------

pub static SCAN_RSP_DATA: &[u8] = &[
    0x05,
    GAP_ADTYPE_SLAVE_CONN_INTERVAL_RANGE,
    lo_u16(DEFAULT_DESIRED_MIN_CONN_INTERVAL),
    hi_u16(DEFAULT_DESIRED_MIN_CONN_INTERVAL),
    lo_u16(DEFAULT_DESIRED_MAX_CONN_INTERVAL),
    hi_u16(DEFAULT_DESIRED_MAX_CONN_INTERVAL),
    // HID and Battery service UUIDs.
    0x05,
    GAP_ADTYPE_16BIT_MORE,
    lo_u16(gatt_uuid::HID_SERV_UUID),
    hi_u16(gatt_uuid::HID_SERV_UUID),
    lo_u16(gatt_uuid::BATT_SERV_UUID),
    hi_u16(gatt_uuid::BATT_SERV_UUID),
    0x02,
    GAP_ADTYPE_POWER_LEVEL,
    0,
];

// ---------------------------------------------------------------------------
// Primary AD — port of C `advertData` in hidkbd.c
// LIMITED discoverable → stack uses TGAP_LIM_ADV_TIMEOUT (seconds).
// ---------------------------------------------------------------------------

#[rustfmt::skip]
pub static ADVERT_DATA: &[u8] = &[
    0x02,
    GAP_ADTYPE_FLAGS,
    GAP_ADTYPE_FLAGS_LIMITED | GAP_ADTYPE_FLAGS_BREDR_NOT_SUPPORTED,

    0x03,
    GAP_ADTYPE_APPEARANCE,
    lo_u16(0x03C1), // HID keyboard
    hi_u16(0x03C1),

    0x0D,
    GAP_ADTYPE_LOCAL_NAME_COMPLETE,
    b'H', b'I', b'D', b' ', b'K', b'e', b'y', b'b', b'o', b'a', b'r', b'd',
];

pub static ATT_DEVICE_NAME: &[u8] = b"HID Keyboard";
