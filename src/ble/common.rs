// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/APP/hidkbd.c and Profile/hiddev.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! Shared constants for `ble-hid-keyboard` bring-up.
//!
//! ## Stage log summary
//! - Stage 0 / 0.1: StartDevice(hal) / enable-from-STARTED → GAPROLE_ERROR
//! - Stage 0.2: app TMOS task + START_DEVICE_EVT → **1→2→4 OK** (services skipped)
//! - Stage 1: DevInfo → **OK**
//! - Stage 2: HID + `GATT_Notification` → **OK on device** (OS key inject needs pair)
//! - Stage 3 (current): SNV + bonding + pair CBs for Apple HOGP

use core::sync::atomic::AtomicU16;

use ch58x_hal as hal;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
pub use hal::ble::ffi::INVALID_CONNHANDLE;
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
// Bring-up stage flags
// ---------------------------------------------------------------------------

/// Stage 2: false → HID keyboard service.
pub const BRINGUP_SKIP_HID_SERVICE: bool = false;
/// Stage 1: false → Device Information.
pub const BRINGUP_SKIP_DEVINFO: bool = false;

/// Stage 3: enable SMP pairing + bonding (required for macOS/iOS as a keyboard).
/// Stage 2 used NO_PAIRING — Apple then offers no useful “Pair” and drops/is flaky.
pub const BRINGUP_ENABLE_PAIRING: bool = true;
/// If true, peripheral initiates security (C often WAIT_FOR_REQ; INITIATE helps iOS).
pub const BRINGUP_PAIR_INITIATE: bool = false;
/// Stage 3: persist bonds in Data-Flash (HAL `Config::enable_snv`).
pub const BRINGUP_ENABLE_SNV: bool = true;

/// Plain (non-ENCRYPT) HID char perms so CCCD works during first pair experiments.
/// Set false later to match C `GATT_PERMIT_ENCRYPT_*` once pairing is solid.
pub const BRINGUP_PLAIN_HID_PERMS: bool = true;

// Legacy name used in a few logs; prefer BRINGUP_ENABLE_PAIRING.
pub const BRINGUP_MATCH_LED_BUTTON_BOND: bool = false;

// ---------------------------------------------------------------------------
// Conn-param (only after CONNECTED)
// ---------------------------------------------------------------------------

/// C hidkbd.c defaults (units of 1.25 ms / 10 ms)
pub const DEFAULT_DESIRED_MIN_CONN_INTERVAL: u16 = 8;
pub const DEFAULT_DESIRED_MAX_CONN_INTERVAL: u16 = 8;
pub const DEFAULT_DESIRED_SLAVE_LATENCY: u16 = 0;
pub const DEFAULT_DESIRED_CONN_TIMEOUT: u16 = 500;
pub const CONN_PARAM_UPDATE_DELAY_SECS: u64 = 8;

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

// led-button-style fast/slow (fallback reconnect path)
pub const DEFAULT_FAST_ADV_INTERVAL: u16 = 32;
pub const DEFAULT_FAST_ADV_DURATION: u16 = 30000;
pub const DEFAULT_SLOW_ADV_INTERVAL: u16 = 1600;
pub const DEFAULT_SLOW_ADV_DURATION: u16 = 0;

pub const HID_RPT_ID_KEY_IN: u8 = 1;
pub const HID_RPT_ID_MOUSE_IN: u8 = 2;
pub const HID_RPT_ID_CONSUMER_IN: u8 = 3;
pub const HID_REPORT_TYPE_INPUT: u8 = 1;

/// TMOS app-task event: run PeripheralStartDevice (C START_DEVICE_EVT).
pub const START_DEVICE_EVT: u16 = 0x0001;

pub static CONN_HANDLE: AtomicU16 = AtomicU16::new(INVALID_CONNHANDLE);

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
// Scan response — port of C `scanRspData` in hidkbd.c (known-good on this board)
// ---------------------------------------------------------------------------

pub static SCAN_RSP_DATA: &[u8] = &[
    0x05,
    GAP_ADTYPE_SLAVE_CONN_INTERVAL_RANGE,
    lo_u16(DEFAULT_DESIRED_MIN_CONN_INTERVAL),
    hi_u16(DEFAULT_DESIRED_MIN_CONN_INTERVAL),
    lo_u16(DEFAULT_DESIRED_MAX_CONN_INTERVAL),
    hi_u16(DEFAULT_DESIRED_MAX_CONN_INTERVAL),
    // HID + Battery service UUIDs (even if we skip registering them in stage 0.2 —
    // advertising UUIDs do not require the service to exist for make-discoverable)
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
