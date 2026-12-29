// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/Profile/battservice.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! Minimal Battery Service (0x180F) — required by many HOGP hosts.
//!
//! Scan response already advertises BATT_SERV_UUID; C firmware always calls
//! `Batt_AddService()`. Missing battery service is a common reason Apple
//! connects as keyboard then drops after GATT discovery.

use core::ptr;

use ch58x_hal as hal;
use hal::ble::ffi::ATT_BT_UUID_SIZE;
use hal::ble::gatt::{GattAttrType, GattAttribute, GATT_PERMIT_READ, GATT_PROP_READ};
use hal::ble::gatt_uuid;
use hal::ble::gattservapp::{gattServiceCBs_t, GATTServApp, GATT_MAX_ENCRYPT_KEY_SIZE};
use hal::println;

/// Fixed 100% for bring-up (no ADC).
static mut BATT_LEVEL: u8 = 100;

static mut BATT_ATTR_TABLE: [GattAttribute; 3] = [
    GattAttribute {
        type_: GattAttrType::PRIMARY_SERVICE,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &gatt_uuid::BATT_SERV_UUID as *const _ as *const u8,
        } as *const _ as _,
    },
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const u8,
    },
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &gatt_uuid::BATT_LEVEL_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: unsafe { &BATT_LEVEL as *const u8 },
    },
];

pub unsafe fn batt_init() {
    unsafe extern "C" fn batt_on_read_attr(
        _conn_handle: u16,
        attr: *mut GattAttribute,
        value: *mut u8,
        plen: *mut u16,
        offset: u16,
        _max_len: u16,
        _method: u8,
    ) -> u8 {
        if offset > 0 {
            return hal::ble::gatt::ATT_ERR_ATTR_NOT_LONG;
        }
        let uuid = (*attr).type_.uuid;
        // 16-bit UUID little-endian
        let u = u16::from_le_bytes([*uuid, *uuid.add(1)]);
        if u == gatt_uuid::BATT_LEVEL_UUID {
            *plen = 1;
            *value = BATT_LEVEL;
            0
        } else {
            hal::ble::gatt::ATT_ERR_ATTR_NOT_FOUND
        }
    }

    static BATT_CB: gattServiceCBs_t = gattServiceCBs_t {
        pfnReadAttrCB: Some(batt_on_read_attr),
        pfnWriteAttrCB: None,
        pfnAuthorizeAttrCB: None,
    };

    GATTServApp::register_service(&mut BATT_ATTR_TABLE[..], GATT_MAX_ENCRYPT_KEY_SIZE, &BATT_CB).unwrap();
    println!("batt_init: Battery Level = {}%", BATT_LEVEL);
}
