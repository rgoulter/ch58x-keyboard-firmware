//! GAP / bond init — stage 0.2: **working C firmware start sequence**.
//!
//! ## Why (from stage 0.1 UART)
//! - TGAP set/get all Ok; ADVERT_ENABLED=1 returned Ok
//! - Then ERROR: `opcode=0x02 status=0x07` (ADV_DATA_UPDATE + INVALID_TIMEOUT)
//! - Plus `event ptr is null` when we enabled advertising **inside** STARTED CB
//!
//! ## What C does differently (and works on this board)
//! 1. Separate TMOS **app** task (`HidDev_ProcessEvent`), not the HAL task
//! 2. `PeripheralStartDevice` only from `START_DEVICE_EVT` after TMOS is circulating
//! 3. `ADVERT_ENABLED=TRUE` set in init; STARTED CB does **not** call SetParameter
//! 4. LIMITED AD flags + `TGAP_LIM_ADV_TIMEOUT` in seconds (hiddev.c)
//!
//! ## What this file does
//! - Registers `app_tmos_task`, schedules StartDevice with `tmos_start_task(..., 0)`
//! - RAM copies of AD/scan-rsp (in case stack keeps pointers)
//! - No GAPRole_SetParameter from state-change CB for advertising

use ch58x_hal as hal;
use core::mem::size_of_val;
use core::ptr;
use core::sync::atomic::{AtomicU8, Ordering};

use hal::ble::ffi::{
    tmos_msg_deallocate, tmos_msg_receive, tmos_start_task, GAPBOND_IO_CAP_NO_INPUT_NO_OUTPUT,
    GAPBOND_PAIRING_MODE_INITIATE, GAPBOND_PAIRING_MODE_NO_PAIRING,
    GAPBOND_PAIRING_MODE_WAIT_FOR_REQ, GAPBOND_PERI_BONDING_ENABLED,
    GAPBOND_PERI_DEFAULT_PASSCODE, GAPBOND_PERI_IO_CAPABILITIES, GAPBOND_PERI_MITM_PROTECTION,
    GAPBOND_PERI_PAIRING_MODE, GAPBondMgr_PasscodeRsp, GAPBondMgr_SetParameter,
    GAPROLE_ADVERTISING, GAPROLE_ADVERT_DATA, GAPROLE_ADVERT_ENABLED, GAPROLE_BD_ADDR,
    GAPROLE_CONNECTED, GAPROLE_ERROR, GAPROLE_INIT, GAPROLE_SCAN_RSP_DATA, GAPROLE_STARTED,
    GAPROLE_WAITING, GGS_AddService, GGS_DEVICE_NAME_ATT, GGS_SetParameter, INVALID_CONNHANDLE,
    SYS_EVENT_MSG, TGAP_DISC_ADV_INT_MAX, TGAP_DISC_ADV_INT_MIN, TGAP_LIM_ADV_TIMEOUT,
    TMOS_ProcessEventRegister, TMOS_SystemProcess,
};
use hal::ble::ffi::{
    GAPBOND_BOND_COUNT, GAPBOND_PAIRING_STATE_BOND_SAVED, GAPBondMgr_GetParameter,
};
use hal::ble::gap::{
    GAPRole_GetParameter, GAPRole_PeripheralStartDevice, GAPRole_SetParameter, GAP_GetParamValue,
    GAP_LINK_ESTABLISHED_EVENT, GAP_SetParamValue, gapBondCBs_t, gapRoleEvent_t, gapRole_States_t,
    gapRolesCBs_t,
};
use hal::ble::gattservapp::{GATTServApp, GATT_ALL_SERVICES};
use hal::println;

use crate::common::{
    AppEvent, APP_CHANNEL, ADVERT_DATA, ATT_DEVICE_NAME, BRINGUP_ENABLE_PAIRING,
    BRINGUP_PAIR_INITIATE, HID_HIGH_ADV_INT_MAX, HID_HIGH_ADV_INT_MIN,
    HID_HIGH_ADV_TIMEOUT_SECS, HID_INITIAL_ADV_INT_MAX, HID_INITIAL_ADV_INT_MIN,
    HID_INITIAL_ADV_TIMEOUT_SECS, HID_LOW_ADV_INT_MAX, HID_LOW_ADV_INT_MIN,
    HID_LOW_ADV_TIMEOUT_SECS, SCAN_RSP_DATA, START_DEVICE_EVT,
};
use crate::devinfo::SYSTEM_ID;

#[cfg(feature = "dual-mode-wabble60-passkey-status")]
#[path = "../diagnostics.rs"]
pub mod diagnostics;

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
    let status =
        unsafe { GAPBondMgr_GetParameter(GAPBOND_BOND_COUNT, ptr::from_mut(&mut count).cast()) };
    match status {
        Ok(()) => println!("bond count ({}): {}", stage, count),
        Err(err) => println!("bond count ({}): read failed (status=0x{:02x})", stage, err.get()),
    }
}

/// C `hidDevInitialAdvertising` timing.
pub unsafe fn hid_dev_initial_advertising() {
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MIN, HID_INITIAL_ADV_INT_MIN);
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MAX, HID_INITIAL_ADV_INT_MAX);
    let _ = GAP_SetParamValue(TGAP_LIM_ADV_TIMEOUT, HID_INITIAL_ADV_TIMEOUT_SECS);
    let mut on: u8 = 1;
    let st = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &on as *const _ as _);
    log_status("hid_dev_initial_advertising ADVERT_ENABLED=1", st);
    println!(
        "TGAP initial: int={}/{} lim_to={}s readback int={}/{} lim={}",
        HID_INITIAL_ADV_INT_MIN,
        HID_INITIAL_ADV_INT_MAX,
        HID_INITIAL_ADV_TIMEOUT_SECS,
        GAP_GetParamValue(TGAP_DISC_ADV_INT_MIN),
        GAP_GetParamValue(TGAP_DISC_ADV_INT_MAX),
        GAP_GetParamValue(TGAP_LIM_ADV_TIMEOUT)
    );
}

pub unsafe fn hid_dev_high_advertising() {
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MIN, HID_HIGH_ADV_INT_MIN);
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MAX, HID_HIGH_ADV_INT_MAX);
    let _ = GAP_SetParamValue(TGAP_LIM_ADV_TIMEOUT, HID_HIGH_ADV_TIMEOUT_SECS);
    let mut on: u8 = 1;
    let _ = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &on as *const _ as _);
    println!("adv: high");
}

pub unsafe fn hid_dev_low_advertising() {
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MIN, HID_LOW_ADV_INT_MIN);
    let _ = GAP_SetParamValue(TGAP_DISC_ADV_INT_MAX, HID_LOW_ADV_INT_MAX);
    let _ = GAP_SetParamValue(TGAP_LIM_ADV_TIMEOUT, HID_LOW_ADV_TIMEOUT_SECS);
    let mut on: u8 = 1;
    let _ = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &on as *const _ as _);
    println!("adv: low");
}

pub unsafe fn pump_tmos(times: u32) {
    for _ in 0..times {
        TMOS_SystemProcess();
    }
}

/// GAP Role + bond + services. Mirrors C HidEmu_Init GAP pieces + HidDev service adds.
pub unsafe fn common_init() {
    // Copy AD into RAM (C keeps advertData in RAM/.data).
    let alen = ADVERT_DATA.len().min(31);
    let slen = SCAN_RSP_DATA.len().min(31);
    ADVERT_RAM[..alen].copy_from_slice(&ADVERT_DATA[..alen]);
    SCAN_RSP_RAM[..slen].copy_from_slice(&SCAN_RSP_DATA[..slen]);
    ADVERT_RAM_LEN = alen as u16;
    SCAN_RSP_RAM_LEN = slen as u16;

    // Timing before any enable (C sets these before re-enable; for first start
    // defaults often work, but we match hidDevInitialAdvertising explicitly).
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
        let mut advert_enabled: u8 = 1;
        let status = GAPRole_SetParameter(GAPROLE_ADVERT_ENABLED, 1, &advert_enabled as *const _ as _);
        #[cfg(feature = "dual-mode-wabble60-passkey-status")]
        diagnostics::adv_status(status.map_or_else(|e| e.get(), |()| 0));
        log_status("SetParam ADVERT_ENABLED=1", status);
        log_status(
            "SetParam SCAN_RSP",
            GAPRole_SetParameter(
                GAPROLE_SCAN_RSP_DATA,
                SCAN_RSP_RAM_LEN,
                SCAN_RSP_RAM.as_ptr() as _,
            ),
        );
        log_status(
            "SetParam ADVERT_DATA",
            GAPRole_SetParameter(
                GAPROLE_ADVERT_DATA,
                ADVERT_RAM_LEN,
                ADVERT_RAM.as_ptr() as _,
            ),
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
        // Stage 2: NO_PAIRING (connect-only). Stage 3: C-like keyboard bond for Apple.
        // IO: NO_INPUT_NO_OUTPUT (Just Works). Bonding + SNV so pair COMPLETE can persist.
        let passkey: u32 = 0;
        let mitm: u8 = u8::from(cfg!(feature = "dual-mode-wabble60-passkey"));
        let io_cap = if cfg!(feature = "dual-mode-wabble60-passkey") {
            hal::ble::ffi::GAPBOND_IO_CAP_KEYBOARD_ONLY
        } else {
            GAPBOND_IO_CAP_NO_INPUT_NO_OUTPUT
        };
        let (pair_mode, bonding): (u8, u8) = if BRINGUP_ENABLE_PAIRING {
            let mode = if BRINGUP_PAIR_INITIATE {
                GAPBOND_PAIRING_MODE_INITIATE
            } else {
                GAPBOND_PAIRING_MODE_WAIT_FOR_REQ
            };
            (mode, 1)
        } else {
            (GAPBOND_PAIRING_MODE_NO_PAIRING, 0)
        };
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
        #[cfg(feature = "dual-mode-wabble60-preferred-conn")]
        configure_preferred_connection_parameters();
        GATTServApp::add_service(GATT_ALL_SERVICES).unwrap();
        println!("common_init: GAP+GATT services added");
    }
}

#[cfg(feature = "dual-mode-wabble60-preferred-conn")]
unsafe fn configure_preferred_connection_parameters() {
    use crate::common::{
        DEFAULT_DESIRED_CONN_TIMEOUT, DEFAULT_DESIRED_MAX_CONN_INTERVAL,
        DEFAULT_DESIRED_MIN_CONN_INTERVAL, DEFAULT_DESIRED_SLAVE_LATENCY,
    };
    use hal::ble::ffi::{GGS_GetParameter, GGS_PERI_CONN_PARAM_ATT};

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
        diagnostics::reached(diagnostics::PREFERRED_CONFIGURED);
    }
}

/// State CB: **no** advertising SetParameter here (avoids re-entrancy ERROR/null event).
unsafe extern "C" fn on_gap_state_change(new_state: gapRole_States_t, event: *mut gapRoleEvent_t) {
    println!("on_gap_state_change: {}", new_state);

    static mut LAST_STATE: gapRole_States_t = GAPROLE_INIT;
    static mut CURRENT_CONN_HANDLE: u16 = INVALID_CONNHANDLE;

    // Null event is legal on some transitions; don't dereference blindly.
    let opcode = if event.is_null() {
        println!("on_gap_state_change: event=null");
        0xFF
    } else {
        (*event).gap.opcode
    };

    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    diagnostics::gap(
        new_state as u32,
        opcode,
        if event.is_null() { 0xff } else { (*event).gap.hdr.status },
    );

    match new_state {
        GAPROLE_CONNECTED => {
            if !event.is_null() && opcode == GAP_LINK_ESTABLISHED_EVENT {
                CURRENT_CONN_HANDLE = (*event).linkCmpl.connectionHandle;
                println!(
                    "on_gap_state_change: connected.. !! handle={}",
                    CURRENT_CONN_HANDLE
                );
                // C disables advertising while connected — defer to mainloop to
                // avoid SetParameter in CB? C does it in CB successfully; keep
                // C behaviour but use stack var.
                let mut off: u8 = 0;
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
            #[cfg(feature = "dual-mode-wabble60-passkey")]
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
            // C: "nothing to do for now!" — advertising already enabled in init.
            println!("on_gap_state_change: initialized.. (no SetParameter here)");
            log_bond_count("startup");
            let mut system_id = [0u8; 8];
            let _ = GAPRole_GetParameter(GAPROLE_BD_ADDR, system_id.as_mut_ptr() as _);
            println!(
                "bd_addr: {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                system_id[5],
                system_id[4],
                system_id[3],
                system_id[2],
                system_id[1],
                system_id[0]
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

/// Dedicated app TMOS task (C `HidDev_ProcessEvent`).
///
/// Rationale: stage 0/0.1 passed **HAL** task id (reg-calibration) to
/// `PeripheralStartDevice`. C always uses a separate app task id.
unsafe extern "C" fn app_tmos_task(task_id: u8, events: u16) -> u16 {
    if events & SYS_EVENT_MSG != 0 {
        // Drain messages. State CBs already ran; we only free the msg like C.
        loop {
            let msg = tmos_msg_receive(task_id);
            if msg.is_null() {
                break;
            }
            // Optional: could publish to embassy channel; deallocate for now.
            let _ = tmos_msg_deallocate(msg);
        }
        return events ^ SYS_EVENT_MSG;
    }

    if events & START_DEVICE_EVT != 0 {
        println!(
            "app_tmos_task: START_DEVICE_EVT on task_id={} → PeripheralStartDevice",
            task_id
        );

        // Stage 3: passcode + pairState required for SMP; stage 2 had None/None.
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
        #[cfg(feature = "dual-mode-wabble60-passkey-status")]
        diagnostics::start_status(r.map_or_else(|e| e.get(), |()| 0));
        println!("Start device {:?}", r);
        return events ^ START_DEVICE_EVT;
    }

    if events != 0 {
        println!(
            "app_tmos_task: unhandled events=0x{:04x} task={}",
            events, task_id
        );
    }
    0
}

/// Ask the central for the keyboard's preferred parameters on an encrypted link.
#[cfg(feature = "dual-mode-wabble60-fast-conn")]
pub fn request_keyboard_interval(conn_handle: u16) {
    use crate::common::{
        DEFAULT_DESIRED_CONN_TIMEOUT, DEFAULT_DESIRED_MAX_CONN_INTERVAL,
        DEFAULT_DESIRED_MIN_CONN_INTERVAL, DEFAULT_DESIRED_SLAVE_LATENCY,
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
    diagnostics::interval_status(result.map_or_else(|err| err.get(), |()| 0));
}

/// Register app task and schedule StartDevice (C HidDev_Init end).
/// Call after common_init + TMOS is being pumped.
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
        #[cfg(feature = "dual-mode-wabble60-passkey-status")]
        if ok != 0 {
            diagnostics::reached(diagnostics::START_SCHEDULED);
        }
        println!(
            "peripheral_start: scheduled START_DEVICE_EVT (tmos_start_task={})",
            ok
        );
    }
}

#[cfg(feature = "dual-mode-wabble60-passkey")]
#[path = "../physical_passkey.rs"]
pub mod physical_passkey;

/// WCH gapBondCBs_t.passcodeCB — Just Works: always respond with passcode 0.
unsafe extern "C" fn on_gap_passcode_request(
    _device_addr: *mut u8,
    conn_handle: u16,
    ui_inputs: u8,
    ui_outputs: u8,
) {
    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    diagnostics::request();
    #[cfg(feature = "dual-mode-wabble60-passkey")]
    physical_passkey::put(physical_passkey::Signal::Request {
        handle: conn_handle,
        accepts_input: ui_inputs != 0 && ui_outputs == 0,
    });
    #[cfg(not(feature = "dual-mode-wabble60-passkey"))]
    {
        println!(
            "passcodeCB: conn={} ui_in={} ui_out={} → PasscodeRsp(0)",
            conn_handle, ui_inputs, ui_outputs
        );
        // status 0 = SUCCESS
        let _ = GAPBondMgr_PasscodeRsp(conn_handle, 0, 0);
    }
}

/// WCH gapBondCBs_t.pairStateCB — log SMP progress; BecameSecure on COMPLETE/BONDED.
unsafe extern "C" fn on_gap_pair_state(conn_handle: u16, state: u8, status: u8) {
    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    diagnostics::pair(state, status);
    #[cfg(feature = "dual-mode-wabble60-passkey")]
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
