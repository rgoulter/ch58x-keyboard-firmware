// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/Profile/devinfoservice.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! Device Information service (port of devinfoservice.c)
//! Adapted for the Rust BLE HID keyboard example.

use core::{ptr, slice};

use ch58x_hal as hal;
use hal::ble::ffi::ATT_BT_UUID_SIZE;
use hal::ble::gatt::{GattAttrType, GattAttribute, ATT_ERR_ATTR_NOT_FOUND, GATT_PERMIT_READ, GATT_PROP_READ};
use hal::ble::gatt_uuid;
use hal::ble::gatt_uuid::{MANUFACTURER_NAME_UUID, MODEL_NUMBER_UUID, PNP_ID_UUID, SYSTEM_ID_UUID};
use hal::ble::gattservapp::{gattServiceCBs_t, GATTServApp, GATT_MAX_ENCRYPT_KEY_SIZE};

use crate::common::{hi_u16, lo_u16};

// ported from attDeviceName[GAP_DEVICE_NAME_LEN] in hidkbd.c
// GAP GATT Attributes
// len = 21 GAP_DEVICE_NAME_LEN
// max_len = 248
// NOTE: this is used by common_init too, so also pub here or keep in common? we'll pub use or duplicate for now.
pub static ATT_DEVICE_NAME: &[u8] = b"HID Keyboard";

// devInfoMfrName, devInfoModelNumber, devInfoPnpId in devinfoservice.c
pub static DEVINFO_MANUFACTURER_NAME: &[u8] = b"WCH-BLE";
pub static DEVINFO_MODEL_NUMBER: &[u8] = b"CH582";
pub static DEVINFO_PNP_ID: [u8; 7] = [
    0x01,           // Vendor ID source (1=Bluetooth SIG)
    lo_u16(0x07D7), // Vendor ID
    hi_u16(0x07D7),
    lo_u16(0x0001), // Product ID
    hi_u16(0x0001),
    lo_u16(0x0100), // Product Version
    hi_u16(0x0100),
];

// ported from DEVINFO_SYSTEM_ID_LEN from devinfoservice.h
// System ID characteristic
pub const DEVINFO_SYSTEM_ID_LEN: usize = 8;

// ported from devInfoSystemId[DEVINFO_SYSTEM_ID_LEN] in devinfoservice.c
pub static mut SYSTEM_ID: [u8; 8] = [0u8; 8];
// ported from devInfoAttrTbl in devinfoservice.c
// The list must start with a Service attribute followed by
// all attributes associated with this Service attribute.
// Must use static mut fixed sized array, as it will be changed by Service to assign handles.
pub static mut DEVICE_INFO_TABLE: [GattAttribute; 9] = [
    // Device Information Service
    GattAttribute {
        type_: GattAttrType::PRIMARY_SERVICE,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        // The first must be a Service attribute
        value: &GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &gatt_uuid::DEVINFO_SERV_UUID as *const _ as *const u8,
        } as *const _ as _,
    },
    // System ID Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const u8,
    },
    // System ID Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &SYSTEM_ID_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: ptr::null(),
    },
    // Manufacturer Name String Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const _ as _,
    },
    // Manufacturer Name String Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &MANUFACTURER_NAME_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: ptr::null(),
    },
    // Model Number String Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const _ as _,
    },
    // Model Number String Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &MODEL_NUMBER_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: ptr::null(),
    },
    // PnP ID Declaration
    GattAttribute {
        type_: GattAttrType::CHARACTERISTIC,
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: &GATT_PROP_READ as *const _ as _,
    },
    // PnP ID Value
    GattAttribute {
        type_: GattAttrType {
            len: ATT_BT_UUID_SIZE,
            uuid: &PNP_ID_UUID as *const _ as _,
        },
        permissions: GATT_PERMIT_READ,
        handle: 0,
        value: ptr::null(),
    },
];

// ported from DevInfo_AddService in devinfoservice.c
pub unsafe fn devinfo_init() {
    // DevInfo_AddService
    unsafe {
        // ported from devInfo_ReadAttrCB in devinfoservice.c
        unsafe extern "C" fn dev_info_on_read_attr(
            _conn_handle: u16,
            attr: *mut GattAttribute,
            value: *mut u8,
            plen: *mut u16,
            _offset: u16,
            max_len: u16,
            _method: u8,
        ) -> u8 {
            let raw_uuid = slice::from_raw_parts((*attr).type_.uuid, 2);
            let uuid = u16::from_le_bytes([raw_uuid[0], raw_uuid[1]]);
            // No println here: ATT CBs run under the stack; UART spam delays SMP.

            match uuid {
                SYSTEM_ID_UUID => {
                    *plen = DEVINFO_SYSTEM_ID_LEN as _;
                    ptr::copy(SYSTEM_ID.as_ptr(), value, DEVINFO_SYSTEM_ID_LEN);
                }
                MANUFACTURER_NAME_UUID => {
                    *plen = DEVINFO_MANUFACTURER_NAME.len() as _;
                    ptr::copy(DEVINFO_MANUFACTURER_NAME.as_ptr(), value, *plen as _);
                }
                MODEL_NUMBER_UUID => {
                    *plen = DEVINFO_MODEL_NUMBER.len() as _;
                    ptr::copy(DEVINFO_MODEL_NUMBER.as_ptr(), value, *plen as _);
                }
                PNP_ID_UUID => {
                    *plen = DEVINFO_PNP_ID.len() as _;
                    ptr::copy(DEVINFO_PNP_ID.as_ptr(), value, *plen as _);
                }
                _ => {
                    return ATT_ERR_ATTR_NOT_FOUND;
                }
            }

            return 0;
        }
        // ported from devInfoCBs in devinfoservice.c
        static DEV_INFO_SERVICE_CB: gattServiceCBs_t = gattServiceCBs_t {
            pfnReadAttrCB: Some(dev_info_on_read_attr),
            pfnWriteAttrCB: None,
            pfnAuthorizeAttrCB: None,
        };
        // DevInfo_AddService(); // Device Information Service
        // might fail, must check
        GATTServApp::register_service(
            &mut DEVICE_INFO_TABLE[..],
            GATT_MAX_ENCRYPT_KEY_SIZE,
            &DEV_INFO_SERVICE_CB,
        )
        .unwrap();
    }
}
