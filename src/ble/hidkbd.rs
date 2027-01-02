// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/BLE/HID_Keyboard/APP/hidkbd.c and Profile/hiddev.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! GAP advertising, bonding and application TMOS task.
//!
//! Configure advertising before starting the peripheral from its own TMOS task.
//! Enabling advertising in the STARTED callback can cause reentrant GAP events;
//! the callback must not repeat that initialization.

use core::mem::size_of_val;
use core::ptr;
use core::sync::atomic::{AtomicU8, Ordering};

use ch58x_hal as hal;
use hal::ble::ffi::{
    tmos_msg_deallocate, tmos_msg_receive, tmos_start_task, GAPBondMgr_GetParameter, GAPBondMgr_SetParameter,
    GGS_AddService, GGS_SetParameter, TMOS_ProcessEventRegister, GAPBOND_BOND_COUNT, GAPBOND_PAIRING_MODE_WAIT_FOR_REQ,
    GAPBOND_PAIRING_STATE_BOND_SAVED, GAPBOND_PERI_BONDING_ENABLED, GAPBOND_PERI_DEFAULT_PASSCODE,
    GAPBOND_PERI_IO_CAPABILITIES, GAPBOND_PERI_MITM_PROTECTION, GAPBOND_PERI_PAIRING_MODE, GAPROLE_ADVERTISING,
    GAPROLE_ADVERT_DATA, GAPROLE_ADVERT_ENABLED, GAPROLE_BD_ADDR, GAPROLE_CONNECTED, GAPROLE_ERROR, GAPROLE_INIT,
    GAPROLE_SCAN_RSP_DATA, GAPROLE_STARTED, GAPROLE_WAITING, GGS_DEVICE_NAME_ATT, INVALID_CONNHANDLE, SYS_EVENT_MSG,
    TGAP_DISC_ADV_INT_MAX, TGAP_DISC_ADV_INT_MIN, TGAP_LIM_ADV_TIMEOUT,
};
use hal::ble::gap::{
    gapBondCBs_t, gapRoleEvent_t, gapRole_States_t, gapRolesCBs_t, GAPRole_GetParameter, GAPRole_PeripheralStartDevice,
    GAPRole_SetParameter, GAP_GetParamValue, GAP_SetParamValue, GAP_LINK_ESTABLISHED_EVENT,
};
use hal::ble::gattservapp::{GATTServApp, GATT_ALL_SERVICES};
use hal::println;

use crate::common::{
    AppEvent, ADVERT_DATA, APP_CHANNEL, ATT_DEVICE_NAME, HID_HIGH_ADV_INT_MAX, HID_HIGH_ADV_INT_MIN,
    HID_HIGH_ADV_TIMEOUT_SECS, HID_INITIAL_ADV_INT_MAX, HID_INITIAL_ADV_INT_MIN, HID_INITIAL_ADV_TIMEOUT_SECS,
    HID_LOW_ADV_INT_MAX, HID_LOW_ADV_INT_MIN, HID_LOW_ADV_TIMEOUT_SECS, SCAN_RSP_DATA, START_DEVICE_EVT,
};
use crate::devinfo::SYSTEM_ID;
use crate::diagnostics::{self, DIAGNOSTICS};

/// App TMOS task id (not the HAL reg-calibration task).
static APP_TASK_ID: AtomicU8 = AtomicU8::new(0xFF);

/// RAM image of advertising payloads (filled in `common_init`).
static mut ADVERT_RAM: [u8; 31] = [0; 31];
static mut ADVERT_RAM_LEN: u16 = 0;
static mut SCAN_RSP_RAM: [u8; 31] = [0; 31];
static mut SCAN_RSP_RAM_LEN: u16 = 0;

fn log_status(what: &str, status: Result<(), core::num::NonZeroU8>) {
    match status {
        Ok(()) => println!("{}: Ok", what),
        Err(e) => println!("{}: err status=0x{:02x}", what, e.get()),
    }
}

fn log_bond_count(stage: &str) {
    let mut count = 0u8;
    let status = unsafe { GAPBondMgr_GetParameter(GAPBOND_BOND_COUNT, ptr::from_mut(&mut count).cast()) };
    match status {
        Ok(()) => println!("bond count ({}): {}", stage, count),
        Err(err) => println!("bond count ({}): read failed (status=0x{:02x})", stage, err.get()),
    }
}

pub unsafe fn hid_dev_high_advertising() {
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MIN, HID_HIGH_ADV_INT_MIN);
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MAX, HID_HIGH_ADV_INT_MAX);
    let _ = GAP_SetParamValue(TGAP_LIM_ADV_TIMEOUT, HID_HIGH_ADV_TIMEOUT_SECS);
    let on: u8 = 1;
    let _ = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &on as *const _ as _);
    println!("adv: high");
}

pub unsafe fn hid_dev_low_advertising() {
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MIN, HID_LOW_ADV_INT_MIN);
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MAX, HID_LOW_ADV_INT_MAX);
    let _ = GAP_SetParamValue(TGAP_LIM_ADV_TIMEOUT, HID_LOW_ADV_TIMEOUT_SECS);
    let on: u8 = 1;
    let _ = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &on as *const _ as _);
    println!("adv: low");
}

/// Configure GAP, bonding and the GAP/GATT services.
pub unsafe fn common_init() {
    // Copy AD into RAM (C keeps advertData in RAM/.data).
    let alen = ADVERT_DATA.len().min(31);
    let slen = SCAN_RSP_DATA.len().min(31);
    ADVERT_RAM[..alen].copy_from_slice(&ADVERT_DATA[..alen]);
    SCAN_RSP_RAM[..slen].copy_from_slice(&SCAN_RSP_DATA[..slen]);
    ADVERT_RAM_LEN = alen as u16;
    SCAN_RSP_RAM_LEN = slen as u16;

    // Set the initial advertising interval and timeout before enabling advertising.
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MIN, HID_INITIAL_ADV_INT_MIN);
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MAX, HID_INITIAL_ADV_INT_MAX);
    let _ = GAP_SetParamValue(TGAP_LIM_ADV_TIMEOUT, HID_INITIAL_ADV_TIMEOUT_SECS);
    println!(
        "common_init TGAP: int={}/{} lim_to={}s",
        GAP_GetParamValue(TGAP_DISC_ADV_INT_MIN),
        GAP_GetParamValue(TGAP_DISC_ADV_INT_MAX),
        GAP_GetParamValue(TGAP_LIM_ADV_TIMEOUT)
    );

    // C: ADVERT_ENABLED = TRUE before StartDevice; STARTED CB does nothing.
    {
        let advert_enabled: u8 = 1;
        let status = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &advert_enabled as *const _ as _);
        DIAGNOSTICS.adv_status(status.map_or_else(|e| e.get(), |()| 0));
        log_status("SetParam ADVERT_ENABLED=1", status);
        log_status(
            "SetParam SCAN_RSP",
            GAPRole_SetParameter(GAPROLE_SCAN_RSP_DATA, SCAN_RSP_RAM_LEN, SCAN_RSP_RAM.as_ptr() as _),
        );
        log_status(
            "SetParam ADVERT_DATA",
            GAPRole_SetParameter(GAPROLE_ADVERT_DATA, ADVERT_RAM_LEN, ADVERT_RAM.as_ptr() as _),
        );
        println!(
            "common_init: C-HID AD scan_rsp={} advert={} (LIMITED|keyboard)",
            SCAN_RSP_RAM_LEN, ADVERT_RAM_LEN
        );
    }

    log_status(
        "GGS device name",
        GGS_SetParameter(
            GGS_DEVICE_NAME_ATT,
            ATT_DEVICE_NAME.len() as _,
            ATT_DEVICE_NAME.as_ptr() as _,
        ),
    );

    {
        // Keyboard-only passkey entry with MITM protection requested.
        // Bonding and SNV allow the bond to persist across resets.
        let passkey: u32 = 0;
        let mitm: u8 = 1;
        let io_cap = hal::ble::ffi::GAPBOND_IO_CAP_KEYBOARD_ONLY;
        let (pair_mode, bonding) = (GAPBOND_PAIRING_MODE_WAIT_FOR_REQ, 1u8);
        let _ = GAPBondMgr_SetParameter(
            GAPBOND_PERI_DEFAULT_PASSCODE,
            size_of_val(&passkey) as _,
            &passkey as *const _ as _,
        );
        let _ = GAPBondMgr_SetParameter(GAPBOND_PERI_PAIRING_MODE, 1, &pair_mode as *const _ as _);
        let _ = GAPBondMgr_SetParameter(GAPBOND_PERI_MITM_PROTECTION, 1, &mitm as *const _ as _);
        let _ = GAPBondMgr_SetParameter(GAPBOND_PERI_IO_CAPABILITIES, 1, &io_cap as *const _ as _);
        let _ = GAPBondMgr_SetParameter(GAPBOND_PERI_BONDING_ENABLED, 1, &bonding as *const _ as _);
        println!(
            "common_init: bond pair_mode={} (0=none 1=wait 2=initiate) io_cap={} bonding={}",
            pair_mode, io_cap, bonding
        );
    }

    {
        GGS_AddService(GATT_ALL_SERVICES).unwrap();
        configure_preferred_connection_parameters();
        GATTServApp::add_service(GATT_ALL_SERVICES).unwrap();
        println!("common_init: GAP+GATT services added");
    }
}

unsafe fn configure_preferred_connection_parameters() {
    use hal::ble::ffi::{GGS_GetParameter, GGS_PERI_CONN_PARAM_ATT};

    use crate::common::{
        DEFAULT_DESIRED_CONN_TIMEOUT, DEFAULT_DESIRED_MAX_CONN_INTERVAL, DEFAULT_DESIRED_MIN_CONN_INTERVAL,
        DEFAULT_DESIRED_SLAVE_LATENCY,
    };

    // WCH gapPeriConnectParams_t is four consecutive aligned uint16_t fields:
    // minimum interval, maximum interval, latency and supervision timeout.
    let mut preferred = [
        DEFAULT_DESIRED_MIN_CONN_INTERVAL,
        DEFAULT_DESIRED_MAX_CONN_INTERVAL,
        DEFAULT_DESIRED_SLAVE_LATENCY,
        DEFAULT_DESIRED_CONN_TIMEOUT,
    ];
    let expected = preferred;
    let mut actual = [0u16; 4];
    let set = GGS_SetParameter(
        GGS_PERI_CONN_PARAM_ATT,
        size_of_val(&preferred) as u8,
        preferred.as_mut_ptr().cast(),
    );
    let get = GGS_GetParameter(GGS_PERI_CONN_PARAM_ATT, actual.as_mut_ptr().cast());
    if set.is_ok() && get.is_ok() && actual == expected {
        DIAGNOSTICS.reached(diagnostics::PREFERRED_CONFIGURED);
    }
}

/// Handle GAP state transitions and adjust advertising on connection changes.
unsafe extern "C" fn on_gap_state_change(new_state: gapRole_States_t, event: *mut gapRoleEvent_t) {
    println!("on_gap_state_change: {}", new_state);

    static mut LAST_STATE: gapRole_States_t = GAPROLE_INIT;
    static mut CURRENT_CONN_HANDLE: u16 = INVALID_CONNHANDLE;

    // Null event is legal on some transitions; don't dereference blindly.
    let opcode = if event.is_null() {
        println!("on_gap_state_change: event=null");
        diagnostics::STATUS_NOT_RECORDED
    } else {
        (*event).gap.opcode
    };

    DIAGNOSTICS.gap(
        new_state as u32,
        opcode,
        if event.is_null() {
            diagnostics::STATUS_NOT_RECORDED
        } else {
            (*event).gap.hdr.status
        },
    );

    match new_state {
        GAPROLE_CONNECTED => {
            if !event.is_null() && opcode == GAP_LINK_ESTABLISHED_EVENT {
                CURRENT_CONN_HANDLE = (*event).linkCmpl.connectionHandle;
                println!("on_gap_state_change: connected.. !! handle={}", CURRENT_CONN_HANDLE);
                // Disable advertising while connected.
                let off: u8 = 0;
                let _ = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &off as *const _ as _);
                let _ = APP_CHANNEL.try_send(AppEvent::Connected(CURRENT_CONN_HANDLE));
            } else {
                println!("on_gap_state_change: CONNECTED opcode=0x{:02x}", opcode);
            }
        }
        _ if LAST_STATE == GAPROLE_CONNECTED && new_state != GAPROLE_CONNECTED => {
            // opcode 0x06 = GAP_LINK_TERMINATED_EVENT; reason is HCI disconnect code:
            // 0x13 remote user, 0x08 timeout, 0x05 auth fail, 0x16 local host, …
            let reason = if !event.is_null() && opcode == 0x06 {
                (*event).linkTerminate.reason
            } else {
                0xFF
            };
            println!(
                "on_gap_state_change: link loss opcode=0x{:02x} reason=0x{:02x} new_state={}",
                opcode, reason, new_state
            );
            physical_passkey::put(physical_passkey::Signal::Finish(CURRENT_CONN_HANDLE));
            let _ = APP_CHANNEL.try_send(AppEvent::Disconnected(CURRENT_CONN_HANDLE));
            hid_dev_high_advertising();
        }
        GAPROLE_WAITING if LAST_STATE == GAPROLE_ADVERTISING => {
            // Limited timeout expired → low continuous (C hidDevLowAdvertising)
            println!("on_gap_state_change: WAITING after adv (lim timeout?) → low");
            hid_dev_low_advertising();
        }
        GAPROLE_STARTED => {
            // Advertising was already enabled during initialization.
            println!("on_gap_state_change: initialized.. (no SetParameter here)");
            log_bond_count("startup");
            let mut system_id = [0u8; 8];
            let _ = GAPRole_GetParameter(GAPROLE_BD_ADDR, system_id.as_mut_ptr() as _);
            println!(
                "bd_addr: {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                system_id[5], system_id[4], system_id[3], system_id[2], system_id[1], system_id[0]
            );
            system_id[7] = system_id[5];
            system_id[6] = system_id[4];
            system_id[5] = system_id[3];
            system_id[4] = 0;
            system_id[3] = 0;
            ptr::copy(system_id.as_ptr(), SYSTEM_ID.as_mut_ptr(), 8);
        }
        GAPROLE_ADVERTISING => {
            println!("on_gap_state_change: advertising (discoverable)");
        }
        GAPROLE_ERROR => {
            if event.is_null() {
                println!("on_gap_state_change: ERROR event=null");
            } else {
                println!(
                    "on_gap_state_change: ERROR opcode=0x{:02x} status=0x{:02x} hdr.event=0x{:02x}",
                    (*event).gap.opcode,
                    (*event).gap.hdr.status,
                    (*event).gap.hdr.event
                );
            }
        }
        _ => {
            println!(
                "on_gap_state_change: !!! unhandled state={} opcode=0x{:02x}",
                new_state, opcode
            );
        }
    }

    LAST_STATE = new_state;
}

/// Peripheral application TMOS task, separate from the HAL calibration task.
unsafe extern "C" fn app_tmos_task(task_id: u8, events: u16) -> u16 {
    if events & SYS_EVENT_MSG != 0 {
        // Drain messages. State CBs already ran; we only free the msg like C.
        loop {
            let msg = tmos_msg_receive(task_id);
            if msg.is_null() {
                break;
            }
            let _ = tmos_msg_deallocate(msg);
        }
        return events ^ SYS_EVENT_MSG;
    }

    if events & START_DEVICE_EVT != 0 {
        println!(
            "app_tmos_task: START_DEVICE_EVT on task_id={} → PeripheralStartDevice",
            task_id
        );

        // Receive passkey requests and pairing progress from the stack.
        static BOND_CB: gapBondCBs_t = gapBondCBs_t {
            passcodeCB: Some(on_gap_passcode_request),
            pairStateCB: Some(on_gap_pair_state),
            oobCB: None,
        };
        static APP_CB: gapRolesCBs_t = gapRolesCBs_t {
            pfnStateChange: Some(on_gap_state_change),
            pfnRssiRead: None,
            pfnParamUpdate: None,
        };

        let r = GAPRole_PeripheralStartDevice(task_id, &BOND_CB, &APP_CB);
        DIAGNOSTICS.start_status(r.map_or_else(|e| e.get(), |()| 0));
        println!("Start device {:?}", r);
        return events ^ START_DEVICE_EVT;
    }

    if events != 0 {
        println!("app_tmos_task: unhandled events=0x{:04x} task={}", events, task_id);
    }
    0
}

/// Ask the central for the keyboard's preferred parameters on an encrypted link.
pub fn request_keyboard_interval(conn_handle: u16) {
    use crate::common::{
        DEFAULT_DESIRED_CONN_TIMEOUT, DEFAULT_DESIRED_MAX_CONN_INTERVAL, DEFAULT_DESIRED_MIN_CONN_INTERVAL,
        DEFAULT_DESIRED_SLAVE_LATENCY,
    };
    let app_id = APP_TASK_ID.load(Ordering::Relaxed);
    let result = unsafe {
        hal::ble::gap::GAPRole_PeripheralConnParamUpdateReq(
            conn_handle,
            DEFAULT_DESIRED_MIN_CONN_INTERVAL,
            DEFAULT_DESIRED_MAX_CONN_INTERVAL,
            DEFAULT_DESIRED_SLAVE_LATENCY,
            DEFAULT_DESIRED_CONN_TIMEOUT,
            app_id,
        )
    };
    DIAGNOSTICS.interval_status(result.map_or_else(|err| err.get(), |()| 0));
}

/// Register the application task and schedule peripheral startup on the TMOS loop.
pub fn peripheral_start(_hal_task_id: u8) {
    unsafe {
        let app_id = TMOS_ProcessEventRegister(Some(app_tmos_task));
        APP_TASK_ID.store(app_id, Ordering::Relaxed);
        println!(
            "peripheral_start: registered app_task_id={} (hal was {})",
            app_id, _hal_task_id
        );

        // C: tmos_set_event(hidDevTaskId, START_DEVICE_EVT)
        // We use tmos_start_task(..., time=0) for "run ASAP".
        let ok = tmos_start_task(app_id, START_DEVICE_EVT, 0);
        if ok != 0 {
            DIAGNOSTICS.reached(diagnostics::START_SCHEDULED);
        }
        println!("peripheral_start: scheduled START_DEVICE_EVT (tmos_start_task={})", ok);
    }
}

#[path = "../physical_passkey.rs"]
pub mod physical_passkey;

/// Request physical keyboard passkey entry from the foreground loop.
unsafe extern "C" fn on_gap_passcode_request(_device_addr: *mut u8, conn_handle: u16, ui_inputs: u8, ui_outputs: u8) {
    DIAGNOSTICS.passkey_requested();
    physical_passkey::put(physical_passkey::Signal::Request {
        handle: conn_handle,
        accepts_input: ui_inputs != 0 && ui_outputs == 0,
    });
}

/// WCH gapBondCBs_t.pairStateCB — log SMP progress; BecameSecure on COMPLETE/BONDED.
unsafe extern "C" fn on_gap_pair_state(conn_handle: u16, state: u8, status: u8) {
    DIAGNOSTICS.pair(state, status);
    if state != 0 {
        physical_passkey::put(physical_passkey::Signal::Finish(conn_handle));
    }
    // 0=STARTED 1=COMPLETE 2=BONDED 3=BOND_SAVED (needs SNV)
    let name = match state {
        0 => "STARTED",
        1 => "COMPLETE",
        2 => "BONDED",
        3 => "BOND_SAVED",
        _ => "?",
    };
    println!(
        "pairStateCB: state={} ({}) status={} conn={}",
        state, name, status, conn_handle
    );
    if u16::from(state) == GAPBOND_PAIRING_STATE_BOND_SAVED {
        log_bond_count("after BOND_SAVED");
    }
    if status == 0 && (state == 1 || state == 2 || state == 3) {
        let _ = APP_CHANNEL.try_send(AppEvent::BecameSecure(conn_handle));
    }
}
