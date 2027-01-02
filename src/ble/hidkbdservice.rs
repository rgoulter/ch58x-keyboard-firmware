// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/Profile/hidkbdservice.c and hiddev.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! BLE HID service with keyboard, mouse and consumer control report descriptors.
//!
//! Only keyboard notifications are sent by the firmware.
//! The service exposes encrypted read/write permissions for HID report values
//! and permits reading CCCDs without encryption.

use core::{ptr, slice};

use ch58x_hal as hal;
use hal::ble::ffi::{ATT_BT_UUID_SIZE, INVALID_CONNHANDLE};
use hal::ble::gatt::{
    GattAttrType, GattAttribute, ATT_ERR_ATTR_NOT_FOUND, GATT_CFG_NO_OPERATION, GATT_PERMIT_ENCRYPT_READ,
    GATT_PERMIT_ENCRYPT_WRITE, GATT_PERMIT_READ, GATT_PROP_NOTIFY, GATT_PROP_READ, GATT_PROP_WRITE_NO_RSP,
};
use hal::ble::gatt_uuid;
use hal::ble::gatt_uuid::{
    GATT_CLIENT_CHAR_CFG_UUID, GATT_REPORT_REF_UUID, HID_CTRL_PT_UUID, HID_INFORMATION_UUID as HID_INFO_UUID,
    PROTOCOL_MODE_UUID as HID_PROTO_MODE_UUID, REPORT_MAP_UUID as HID_REPORT_MAP_UUID, REPORT_UUID as HID_REPORT_UUID,
};
use hal::ble::gattservapp::{
    gattCharCfg_t, gattServiceCBs_t, GATTServApp, GATT_CLIENT_CFG_NOTIFY, GATT_MAX_ENCRYPT_KEY_SIZE,
};
use hal::println;

use crate::common::{
    hi_u16, lo_u16, AppEvent, APP_CHANNEL, HID_REPORT_TYPE_INPUT, HID_RPT_ID_CONSUMER_IN, HID_RPT_ID_KEY_IN,
    HID_RPT_ID_MOUSE_IN,
};

const HID_READ_WRITE_PERMISSIONS: u8 = GATT_PERMIT_ENCRYPT_READ | GATT_PERMIT_ENCRYPT_WRITE;
const HID_CCCD_PERMISSIONS: u8 = GATT_PERMIT_READ | GATT_PERMIT_ENCRYPT_WRITE;

// ported HID_FLAGS_REMOTE_WAKE, HID_FLAGS_NORMALLY_CONNECTABLE in hiddev.h
const HID_KBD_FLAGS_REMOTE_WAKE: u8 = 0x01;
const HID_KBD_FLAGS_NORMALLY_CONNECTABLE: u8 = 0x02;

// ported from hidInfo in hidkbdservice.c
static HID_INFO: [u8; 4] = [
    lo_u16(0x0111), // bcdHID
    hi_u16(0x0111),
    0x00,                                                           // bCountryCode
    HID_KBD_FLAGS_REMOTE_WAKE | HID_KBD_FLAGS_NORMALLY_CONNECTABLE, // bFlags
];

// Report map with Report IDs 1 (keyboard), 2 (mouse), 3 (consumer).
// Matches the C hidReportMap key/mouse/consumer collections.
#[rustfmt::skip]
static HID_REPORT_MAP: &[u8] = &[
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
        0x25, 0x65,                  // LOGICAL_MAXIMUM (101)
        0x05, 0x07,                  // USAGE_PAGE (Keyboard)
        0x19, 0x00,                  // USAGE_MINIMUM
        0x29, 0x65,                  // USAGE_MAXIMUM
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
            0x29, 0x03,              // USAGE_MAXIMUM (3)
            0x15, 0x00,              // LOGICAL_MINIMUM (0)
            0x25, 0x01,              // LOGICAL_MAXIMUM (1)
            0x75, 0x01,              // REPORT_SIZE (1)
            0x95, 0x03,              // REPORT_COUNT (3)
            0x81, 0x02,              // INPUT (Data,Var,Abs)

            0x75, 0x05,              // REPORT_SIZE (5)
            0x95, 0x01,              // REPORT_COUNT (1)
            0x81, 0x03,              // INPUT (Const,Var,Abs)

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
        0x2a, 0xff, 0x03,            // USAGE_MAXIMUM (1023)
        0x15, 0x00,                  // LOGICAL_MINIMUM (0)
        0x26, 0xff, 0x03,            // LOGICAL_MAXIMUM (1023)
        0x75, 0x10,                  // REPORT_SIZE (16)
        0x95, 0x02,                  // REPORT_COUNT (2)
        0x81, 0x00,                  // INPUT (Data,Ary,Abs)

    0xc0,                            // END_COLLECTION
];

// ported from hidReportKeyInClientCharCfg
pub static mut HID_REPORT_CLIENT_CHARCFG: [gattCharCfg_t; 4] = unsafe { core::mem::zeroed() };

// ported from hidReportMouseInClientCharCfg
pub static mut HID_REPORT_MOUSE_CLIENT_CHARCFG: [gattCharCfg_t; 4] = unsafe { core::mem::zeroed() };

// ported from hidReportConsumerInClientCharCfg
pub static mut HID_REPORT_CONSUMER_CLIENT_CHARCFG: [gattCharCfg_t; 4] = unsafe { core::mem::zeroed() };

// HID_PROTOCOL_MODE_REPORT
pub static mut HID_PROTOCOL_MODE: u8 = 1;

/// Report Reference: { report ID, report type = Input }
static HID_REPORT_REF_KEY_IN: [u8; 2] = [HID_RPT_ID_KEY_IN, HID_REPORT_TYPE_INPUT];
static HID_REPORT_REF_MOUSE_IN: [u8; 2] = [HID_RPT_ID_MOUSE_IN, HID_REPORT_TYPE_INPUT];
static HID_REPORT_REF_CONSUMER_IN: [u8; 2] = [HID_RPT_ID_CONSUMER_IN, HID_REPORT_TYPE_INPUT];

/// Characteristic properties for input reports (C: READ | NOTIFY only).
static HID_REPORT_KEY_IN_PROPS: u8 = GATT_PROP_READ | GATT_PROP_NOTIFY;
static HID_REPORT_MOUSE_IN_PROPS: u8 = GATT_PROP_READ | GATT_PROP_NOTIFY;
static HID_REPORT_CONSUMER_IN_PROPS: u8 = GATT_PROP_READ | GATT_PROP_NOTIFY;
static HID_PROTO_MODE_PROPS: u8 = GATT_PROP_READ | GATT_PROP_WRITE_NO_RSP;
static HID_CTRL_PT_PROPS: u8 = GATT_PROP_WRITE_NO_RSP;

/// ATT handle of the keyboard input report value (filled after `register_service`).
pub static mut HID_REPORT_VALUE_HANDLE: u16 = 0;

// Indices into HID_ATTR_TABLE (must match layout below).
const HID_REPORT_VALUE_IDX: usize = 4;
const HID_REPORT_CCCD_IDX: usize = 5;
const HID_REPORT_MOUSE_VALUE_IDX: usize = 8;
const HID_REPORT_MOUSE_REF_IDX: usize = 10;
const HID_REPORT_CONSUMER_VALUE_IDX: usize = 12;
const HID_REPORT_CONSUMER_REF_IDX: usize = 14;

// HOGP-minimal attribute table (three input reports: key, mouse, consumer).
pub static mut HID_ATTR_TABLE: [GattAttribute; 21] = [
    // 0: HID Service
    GattAttribute {
        type_: GattAttrType::PRIMARY_SERVICE,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &gatt_uuid::HID_SERV_UUID as *const _ as _,
        } as *const _ as _,
    },
    // 1: HID Report Map Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const _ as _,
    },
    // 2: HID Report Map Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_REPORT_MAP_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_ENCRYPT_READ,
        handle: 0,
        value: HID_REPORT_MAP.as_ptr(),
    },
    // 3: HID Report Declaration (keyboard input)
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &HID_REPORT_KEY_IN_PROPS as *const _ as _,
    },
    // 4: HID Report Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_REPORT_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_ENCRYPT_READ,
        handle: 0,
        value: ptr::null(),
    },
    // 5: HID Report CCCD
    GattAttribute {
        type_: GattAttrType::CLIENT_CHAR_CFG,
        permissions: HID_CCCD_PERMISSIONS,
        handle: 0,
        value: unsafe { HID_REPORT_CLIENT_CHARCFG.as_ptr() as _ },
    },
    // 6: HID Report Reference (required by HOGP for Report characteristics)
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &GATT_REPORT_REF_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: HID_REPORT_REF_KEY_IN.as_ptr(),
    },
    // 7: HID Report Declaration (mouse input)
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &HID_REPORT_MOUSE_IN_PROPS as *const _ as _,
    },
    // 8: HID Report Value (mouse input)
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_REPORT_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_ENCRYPT_READ,
        handle: 0,
        value: ptr::null(),
    },
    // 9: HID Report CCCD (mouse input)
    GattAttribute {
        type_: GattAttrType::CLIENT_CHAR_CFG,
        permissions: HID_CCCD_PERMISSIONS,
        handle: 0,
        value: unsafe { HID_REPORT_MOUSE_CLIENT_CHARCFG.as_ptr() as _ },
    },
    // 10: HID Report Reference (mouse input)
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &GATT_REPORT_REF_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: HID_REPORT_REF_MOUSE_IN.as_ptr(),
    },
    // 11: HID Report Declaration (consumer input)
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &HID_REPORT_CONSUMER_IN_PROPS as *const _ as _,
    },
    // 12: HID Report Value (consumer input)
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_REPORT_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_ENCRYPT_READ,
        handle: 0,
        value: ptr::null(),
    },
    // 13: HID Report CCCD (consumer input)
    GattAttribute {
        type_: GattAttrType::CLIENT_CHAR_CFG,
        permissions: HID_CCCD_PERMISSIONS,
        handle: 0,
        value: unsafe { HID_REPORT_CONSUMER_CLIENT_CHARCFG.as_ptr() as _ },
    },
    // 14: HID Report Reference (consumer input)
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &GATT_REPORT_REF_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: HID_REPORT_REF_CONSUMER_IN.as_ptr(),
    },
    // 15: HID Protocol Mode Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &HID_PROTO_MODE_PROPS as *const _ as _,
    },
    // 16: HID Protocol Mode Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_PROTO_MODE_UUID as *const _ as _,
        },
        permissions: HID_READ_WRITE_PERMISSIONS,
        handle: 0,
        value: unsafe { &HID_PROTOCOL_MODE as *const _ as _ },
    },
    // 17: HID Information Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const _ as _,
    },
    // 18: HID Information Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_INFO_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_ENCRYPT_READ,
        handle: 0,
        value: HID_INFO.as_ptr(),
    },
    // 19: HID Control Point Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &HID_CTRL_PT_PROPS as *const _ as _,
    },
    // 20: HID Control Point Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &HID_CTRL_PT_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_ENCRYPT_WRITE,
        handle: 0,
        value: ptr::null(),
    },
];

// ported from Hid_AddService in hidkbdservice.c
pub unsafe fn hid_init() {
    // ported from HidDev_ReadAttrCB in hiddev.c (subset)
    unsafe extern "C" fn hid_on_read_attr(
        _conn_handle: u16,
        attr: *mut GattAttribute,
        value: *mut u8,
        plen: *mut u16,
        offset: u16,
        max_len: u16,
        _method: u8,
    ) -> u8 {
        let raw_uuid = slice::from_raw_parts((*attr).type_.uuid, 2);
        let uuid = u16::from_le_bytes([raw_uuid[0], raw_uuid[1]]);
        // Quiet on the hot path: UART in ATT CBs can stall SMP ("pairing took too long").
        match uuid {
            HID_REPORT_MAP_UUID => {
                let map_len = HID_REPORT_MAP.len() as u16;
                if offset >= map_len {
                    return ATT_ERR_ATTR_NOT_FOUND; // C: ATT_ERR_INVALID_OFFSET
                }
                let remaining = map_len - offset;
                let n = core::cmp::min(max_len, remaining);
                *plen = n;
                ptr::copy(HID_REPORT_MAP.as_ptr().add(offset as usize), value, n as usize);
            }
            HID_INFO_UUID => {
                *plen = HID_INFO.len() as _;
                ptr::copy(HID_INFO.as_ptr(), value, *plen as _);
            }
            HID_REPORT_UUID => {
                // Empty report bodies; length follows the report map
                // (keyboard 8, mouse 5, consumer 4). Pick by handle: all
                // three report values share this UUID.
                let handle = (*attr).handle;
                let len = if handle == HID_ATTR_TABLE[HID_REPORT_MOUSE_VALUE_IDX].handle {
                    5u16
                } else if handle == HID_ATTR_TABLE[HID_REPORT_CONSUMER_VALUE_IDX].handle {
                    4u16
                } else {
                    8u16
                };
                *plen = len;
                for i in 0..len {
                    *value.offset(i as _) = 0;
                }
            }
            HID_PROTO_MODE_UUID => {
                *plen = 1;
                *value = HID_PROTOCOL_MODE;
            }
            GATT_REPORT_REF_UUID => {
                // One UUID (0x2908) shared by all three references: pick by handle.
                let handle = (*attr).handle;
                let r = if handle == HID_ATTR_TABLE[HID_REPORT_MOUSE_REF_IDX].handle {
                    &HID_REPORT_REF_MOUSE_IN
                } else if handle == HID_ATTR_TABLE[HID_REPORT_CONSUMER_REF_IDX].handle {
                    &HID_REPORT_REF_CONSUMER_IN
                } else {
                    &HID_REPORT_REF_KEY_IN
                };
                *plen = r.len() as _;
                ptr::copy(r.as_ptr(), value, *plen as _);
            }
            _ => {
                return ATT_ERR_ATTR_NOT_FOUND;
            }
        }

        0
    }

    // ported from HidDev_WriteAttrCB in hiddev.c (subset)
    unsafe extern "C" fn hid_on_write_attr(
        conn_handle: u16,
        attr: *mut GattAttribute,
        value: *mut u8,
        len: u16,
        offset: u16,
        _method: u8,
    ) -> u8 {
        let raw_uuid = slice::from_raw_parts((*attr).type_.uuid, 2);
        let uuid = u16::from_le_bytes([raw_uuid[0], raw_uuid[1]]);

        match uuid {
            GATT_CLIENT_CHAR_CFG_UUID => {
                // Stored into this attribute's own CCCD table (pAttr->pValue).
                let status =
                    GATTServApp::process_ccc_write_req(conn_handle, attr, value, len, offset, GATT_CLIENT_CFG_NOTIFY);
                // Only the keyboard CCCD drives the app's subscribe events;
                // mouse/consumer writes stay silent.
                let is_keyboard_cccd = (*attr).handle == HID_ATTR_TABLE[HID_REPORT_CCCD_IDX].handle;
                if status.is_ok() && is_keyboard_cccd {
                    let val = u16::from_le_bytes([*value, *value.offset(1)]);
                    let ev = if val == GATT_CFG_NO_OPERATION {
                        AppEvent::HidReportUnsubscribed(conn_handle)
                    } else {
                        AppEvent::HidReportSubscribed(conn_handle)
                    };
                    let _ = APP_CHANNEL.try_send(ev);
                }
            }
            HID_PROTO_MODE_UUID => {
                if len == 1 {
                    HID_PROTOCOL_MODE = *value;
                }
            }
            HID_CTRL_PT_UUID => {
                // Accept suspend and exit-suspend; the application does not act on them.
            }
            _ => {
                return ATT_ERR_ATTR_NOT_FOUND;
            }
        }
        0
    }

    static HID_SERVICE_CB: gattServiceCBs_t = gattServiceCBs_t {
        pfnReadAttrCB: Some(hid_on_read_attr),
        pfnWriteAttrCB: Some(hid_on_write_attr),
        pfnAuthorizeAttrCB: None,
    };
    GATTServApp::init_char_cfg(INVALID_CONNHANDLE, HID_REPORT_CLIENT_CHARCFG.as_mut_ptr());
    GATTServApp::init_char_cfg(INVALID_CONNHANDLE, HID_REPORT_MOUSE_CLIENT_CHARCFG.as_mut_ptr());
    GATTServApp::init_char_cfg(INVALID_CONNHANDLE, HID_REPORT_CONSUMER_CLIENT_CHARCFG.as_mut_ptr());
    GATTServApp::register_service(&mut HID_ATTR_TABLE[..], GATT_MAX_ENCRYPT_KEY_SIZE, &HID_SERVICE_CB).unwrap();
    HID_REPORT_VALUE_HANDLE = HID_ATTR_TABLE[HID_REPORT_VALUE_IDX].handle;
    println!("hid_init: HID report value handle = {}", HID_REPORT_VALUE_HANDLE);
}
