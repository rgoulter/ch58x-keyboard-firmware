//! CH58x USB and Bluetooth keyboard firmware.
#![no_std]
#![no_main]

use core::ptr;

use ch58x_hal as hal;
use hal::ble::ffi::{TMOS_GetSystemClock, TMOS_SystemProcess};
use hal::ble::gap::GAPRole;
use hal::ble::gatt::{
    attHandleValueNoti_t, gattMsg_t, GATT_Notification, GATT_bm_alloc, GATT_bm_free, ATT_HANDLE_VALUE_NOTI,
};
use hal::ble::linkdb::{LinkDB, LINK_ENCRYPTED};
use hal::gpio::{Input, Level, Output, OutputDrive, Pull};
use hal::println;
use panic_halt as _;

mod board;
mod conn_interval;
mod diagnostics;
mod full_route;
mod hid_report;
mod isr_cell;
mod keymap;
mod route;
mod status_report;
#[allow(dead_code, unused_imports)] // Future link-control actions are intentionally not wired yet.
mod transport_policy;
mod usb;
mod usb_hw;
mod usb_proto;
#[macro_use]
mod matrix;

#[cfg(feature = "ble-battery-service")]
#[path = "ble/battservice.rs"]
mod battservice;
#[path = "ble/devinfo.rs"]
mod devinfo;
#[path = "ble/hidkbd.rs"]
mod hidkbd;
#[path = "ble/hidkbdservice.rs"]
mod hidkbdservice;

#[path = "ble/common.rs"]
mod common;

#[qingke_rt::entry]
fn main() -> ! {
    let mut config = hal::Config::default();
    config.clock.use_pll_60mhz();
    let p = hal::init(config);
    println!("synchronous HOGP startup milestone; BLE {}", hal::ble::lib_version());

    let mut config = hal::ble::Config::default();
    config.use_factory_mac_address().enable_snv(true);
    let (task_id, mut subscriber) = hal::ble::init_with_internal_32k(config).unwrap();
    diagnostics::DIAGNOSTICS.reached(diagnostics::BLE_INIT);
    GAPRole::peripheral_init().unwrap();
    diagnostics::DIAGNOSTICS.reached(diagnostics::GAP_INIT);
    unsafe {
        hidkbd::common_init();
        devinfo::devinfo_init();
        hidkbdservice::hid_init();
        #[cfg(feature = "ble-battery-service")]
        battservice::batt_init();
    }
    diagnostics::DIAGNOSTICS.reached(diagnostics::SERVICES);
    let (mut cols, rows) = matrix_pins!(p);
    unsafe {
        keymap::keymap_init();
        keymap::keymap_set_ms_per_tick(5);
    }

    hidkbd::peripheral_start(task_id);

    usb::init();

    let mut connection = None;
    let mut ble_epoch: u32 = 0;
    let mut interval_update = conn_interval::IntervalUpdate::default();
    let mut last_poll = 0;
    let mut routers = [
        full_route::Router::default(),
        full_route::Router::mouse(),
        full_route::Router::default(),
    ];
    let mut next_report = 0;
    let mut ble_report_epochs = [0u32; 3];
    let mut ble_subscribed = [false; 3];
    let mut observed_ble_epoch = 0;
    let mut debouncer = matrix::Debouncer::default();
    let mut report = keymap::KeymapReport::default();
    let mut gate = hidkbd::physical_passkey::Gate::default();

    let mut pumps = 0u32;
    loop {
        unsafe { TMOS_SystemProcess() };
        {
            pumps = pumps.wrapping_add(1);
        }
        while let Some(_event) = subscriber.try_next_message_pure() {}
        while let Ok(event) = common::APP_CHANNEL.try_receive() {
            println!("app event: {:?}", event);
            match event {
                common::AppEvent::Connected(handle) => {
                    ble_epoch = ble_epoch.wrapping_add(1);
                    connection = Some(handle);
                }
                common::AppEvent::Disconnected(handle) if connection == Some(handle) => {
                    connection = None;
                    ble_epoch = ble_epoch.wrapping_add(1);
                    if !LinkDB::is_connected(handle) {
                        hidkbdservice::clear_subscriptions(handle);
                    }
                }
                _ => {}
            }
        }

        let now = unsafe { TMOS_GetSystemClock() };
        const POLL_TICKS: u32 = 8; // 5 ms at 625 µs per TMOS tick
        if now.wrapping_sub(last_poll) < POLL_TICKS {
            continue;
        }
        last_poll = now;
        diagnostics::DIAGNOSTICS.pumps(pumps);
        if let Some(handle) = connection {
            if !LinkDB::is_connected(handle) {
                hidkbdservice::clear_subscriptions(handle);
                connection = None;
                ble_epoch = ble_epoch.wrapping_add(1);
            }
        }

        let encrypted = connection.is_some_and(|handle| LinkDB::state(handle, LINK_ENCRYPTED) != 0);
        if interval_update.poll(now, connection.map(|_| ble_epoch), encrypted) {
            if let Some(handle) = connection {
                hidkbd::request_keyboard_interval(handle);
            }
        }
        for (index, kind) in hid_report::ReportKind::ALL.into_iter().enumerate() {
            let ready = encrypted && connection.is_some_and(|handle| hidkbdservice::subscribed(handle, kind));
            if observed_ble_epoch != ble_epoch || ble_subscribed[index] != ready {
                ble_report_epochs[index] = ble_report_epochs[index].wrapping_add(1);
                ble_subscribed[index] = ready;
            }
        }
        observed_ble_epoch = ble_epoch;
        {
            let mut raw = [false; matrix::KEYS];
            for (c, col) in cols.iter_mut().enumerate() {
                col.set_high();
                hal::delay_us(5);
                for (r, row) in rows.iter().enumerate() {
                    if let Some(index) = matrix::key_index(c, r) {
                        raw[index] = row.is_high();
                    }
                }
                col.set_low();
            }
            {
                use hidkbd::physical_passkey;
                let was_suppressed = gate.suppresses_input();
                if let Some(signal) = physical_passkey::take() {
                    if let Some(response) = gate.signal(signal, now) {
                        send_passkey_response(response);
                    }
                }
                let suppressed = gate.suppresses_input();
                if suppressed && !was_suppressed {
                    // Reset held keys, queued tap-hold events, sticky keys and layers.
                    // Releasing a pending tap-hold could otherwise emit a delayed tap.
                    unsafe {
                        keymap::keymap_init();
                        keymap::keymap_set_ms_per_tick(5);
                    }
                    for router in &mut routers {
                        router.suppress();
                    }
                }
                debouncer.update(&raw, |index, pressed| match gate.input(index, pressed, now) {
                    physical_passkey::InputAction::Response(response) => send_passkey_response(response),
                    physical_passkey::InputAction::Suppress => {}
                    physical_passkey::InputAction::Key { index, pressed } => unsafe {
                        if pressed {
                            keymap::keymap_register_input_keypress(index);
                        } else {
                            keymap::keymap_register_input_keyrelease(index);
                        }
                    },
                });
                if let Some(response) = gate.scan(now, debouncer.all_released() && !raw.iter().any(|&pressed| pressed))
                {
                    send_passkey_response(response);
                }
                unsafe { keymap::keymap_tick(&mut report) };
                // Even the scan that finishes draining must not emit any captured input.
                if !suppressed {
                    let mut mouse = [0; 8];
                    mouse[..report.mouse.len()].copy_from_slice(&report.mouse);
                    let mut consumer = [0; 8];
                    consumer[..report.consumer.len()].copy_from_slice(&report.consumer);
                    for (router, report) in routers.iter_mut().zip([report.keyboard, mouse, consumer]) {
                        router.observe(report);
                    }
                }
            }
            // EP1 is shared by all report kinds. Rotate the first opportunity to send.
            for offset in 0..routers.len() {
                let index = (next_report + offset) % routers.len();
                let kind = hid_report::ReportKind::ALL[index];
                let paths = [
                    usb::state(),
                    route::State {
                        ready: ble_subscribed[index],
                        busy: false,
                        epoch: ble_report_epochs[index],
                    },
                ];
                match routers[index].poll(now, paths) {
                    Some(full_route::Action::Send(send)) => {
                        // Let outgoing neutral reports drain before sending to the new host.
                        let desired = if paths[0].ready {
                            Some(route::Route::Usb)
                        } else if paths[1].ready {
                            Some(route::Route::Ble)
                        } else {
                            None
                        };
                        if desired == Some(send.route)
                            && routers
                                .iter()
                                .any(|router| router.active_route().is_some_and(|route| route != send.route))
                        {
                            continue;
                        }
                        let accepted = match send.route {
                            route::Route::Usb => usb::try_send(send.epoch, kind, send.report),
                            route::Route::Ble => {
                                ble_subscribed[index]
                                    && send.epoch == ble_report_epochs[index]
                                    && connection.is_some_and(|handle| notify_report(handle, kind, send.report))
                            }
                        };
                        if accepted {
                            routers[index].accepted(send);
                        }
                    }
                    Some(full_route::Action::CancelUsb(epoch)) => {
                        usb::cancel_pending(epoch);
                        // Any report kind could have owned the shared EP1 transfer.
                        for router in &mut routers {
                            router.mark_usb_unsynced();
                        }
                    }
                    None => {}
                }
            }
            next_report = (next_report + 1) % routers.len();
        }
    }
}

fn send_passkey_response(response: hidkbd::physical_passkey::Response) {
    // Send the user-entered value to the vendor API and never log the value.
    let _ = unsafe { hal::ble::ffi::GAPBondMgr_PasscodeRsp(response.handle, response.status, response.value) };
}

fn notify_report(conn_handle: u16, kind: hid_report::ReportKind, report: [u8; 8]) -> bool {
    let report = kind.payload(&report);
    // The foreground loop is the only sender. A successful notification
    // transfers its own buffer to the BLE stack; never reuse it in the app.
    unsafe {
        let handle = hidkbdservice::report_handle(kind);
        if handle == 0 {
            return false;
        }
        let len = report.len() as u16;
        let buf = GATT_bm_alloc(conn_handle, ATT_HANDLE_VALUE_NOTI, len, ptr::null_mut(), 0).cast::<u8>();
        if buf.is_null() {
            return false;
        }
        ptr::copy_nonoverlapping(report.as_ptr(), buf, report.len());
        let mut msg = gattMsg_t {
            handleValueNoti: attHandleValueNoti_t {
                handle,
                len,
                pValue: buf,
            },
        };
        if GATT_Notification(conn_handle, &msg.handleValueNoti, 0).is_ok() {
            true
        } else {
            GATT_bm_free(&mut msg, ATT_HANDLE_VALUE_NOTI);
            false
        }
    }
}
