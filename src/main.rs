//! WABBLE-60 USB and Bluetooth keyboard firmware.
#![no_std]
#![no_main]

use core::ptr;

use ch58x_hal as hal;
use hal::ble::ffi::{TMOS_GetSystemClock, TMOS_SystemProcess};
use hal::ble::gap::GAPRole;
use hal::ble::gatt::{
    attHandleValueNoti_t, gattMsg_t, GATT_Notification, GATT_bm_alloc, GATT_bm_free, ATT_HANDLE_VALUE_NOTI,
};
use hal::ble::gattservapp::{GATTServApp, GATT_CLIENT_CFG_NOTIFY};
use hal::ble::linkdb::{LinkDB, LINK_ENCRYPTED};
use hal::gpio::{Input, Pull};
#[cfg(feature = "dual-mode-wabble60-bench")]
use hal::gpio::{Level, Output, OutputDrive};
use hal::println;
#[cfg(not(feature = "dual-mode-wabble60-bench"))]
use hal::uart::UartTx;
use panic_halt as _;

mod board;
#[cfg(feature = "dual-mode-wabble60-fast-conn")]
mod conn_interval;
#[cfg(feature = "dual-mode-wabble60-keymap")]
mod full_route;
#[cfg(feature = "dual-mode-wabble60-keymap")]
#[allow(dead_code, unused_imports)] // Future link-control actions are intentionally not wired yet.
mod transport_policy;
mod isr_cell;
#[cfg(feature = "dual-mode-wabble60-keymap")]
mod keymap;
mod route;
mod usb;
mod usb_hw;
mod usb_proto;
#[cfg(feature = "dual-mode-wabble60-keymap")]
mod wabble;

#[path = "ble/battservice.rs"]
mod battservice;
#[path = "ble/devinfo.rs"]
mod devinfo;
#[path = "ble/hidkbd.rs"]
mod hidkbd;
#[path = "ble/hidkbdservice.rs"]
mod hidkbdservice;

#[path = "ble/common.rs"]
mod inherited_common;
mod common {
    pub use super::inherited_common::*;

    // The original bring-up example deliberately uses plain permissions.
    // This reference keeps the encrypted permissions in the existing service.
    pub const BRINGUP_PLAIN_HID_PERMS: bool = false;
}

#[qingke_rt::entry]
fn main() -> ! {
    let mut config = hal::Config::default();
    config.clock.use_pll_60mhz();
    #[cfg(not(feature = "ble-internal-32k-bench"))]
    config.clock.enable_lse();
    let p = hal::init(config);
    // PA9 is a matrix row on the WABBLE-60, not a diagnostic UART pin.
    #[cfg(not(feature = "dual-mode-wabble60-bench"))]
    {
        let uart = UartTx::new(p.UART1, p.PA9, Default::default()).unwrap();
        unsafe { hal::set_default_serial(uart) };
    }
    println!("synchronous HOGP startup milestone; BLE {}", hal::ble::lib_version());

    let mut config = hal::ble::Config::default();
    config.use_factory_mac_address().enable_snv(true);
    #[cfg(not(feature = "ble-internal-32k-bench"))]
    let (task_id, mut subscriber) = hal::ble::init(config).unwrap();
    #[cfg(feature = "ble-internal-32k-bench")]
    let (task_id, mut subscriber) = hal::ble::init_with_internal_32k(config).unwrap();
    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    hidkbd::diagnostics::reached(hidkbd::diagnostics::BLE_INIT);
    GAPRole::peripheral_init().unwrap();
    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    hidkbd::diagnostics::reached(hidkbd::diagnostics::GAP_INIT);
    unsafe {
        hidkbd::common_init();
        devinfo::devinfo_init();
        hidkbdservice::hid_init();
        battservice::batt_init();
    }
    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    hidkbd::diagnostics::reached(hidkbd::diagnostics::SERVICES);
    // PB22 is the CoreBoard BOOT switch: input pull-up, pressed at ground.
    #[cfg(not(feature = "dual-mode-wabble60-bench"))]
    let sample_key = {
        let boot = Input::new(p.PB22, Pull::Up);
        move || boot.is_low()
    };
    #[cfg(all(feature = "dual-mode-wabble60-bench", not(feature = "dual-mode-wabble60-keymap")))]
    let mut sample_key = {
        // Physical row 2, column 1 (zero-based) is the Dvorak A/Alt key.
        // Column-major index 7 is electrical column 0, row 7.
        let mut column = Output::new(p.PA4, Level::Low, OutputDrive::_5mA);
        let row = Input::new(p.PB4, Pull::Down);
        move || {
            column.set_high();
            hal::delay_us(5);
            let pressed = row.is_high();
            column.set_low();
            pressed
        }
    };
    #[cfg(feature = "dual-mode-wabble60-keymap")]
    let mut cols = [
        Output::new(p.PA4, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA5, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA15, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA14, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA13, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA12, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA11, Level::Low, OutputDrive::_5mA).degrade(),
        Output::new(p.PA10, Level::Low, OutputDrive::_5mA).degrade(),
    ];
    #[cfg(feature = "dual-mode-wabble60-keymap")]
    let rows = [
        Input::new(p.PA8, Pull::Down).degrade(),
        Input::new(p.PA9, Pull::Down).degrade(),
        Input::new(p.PB15, Pull::Down).degrade(),
        Input::new(p.PB14, Pull::Down).degrade(),
        Input::new(p.PB13, Pull::Down).degrade(),
        Input::new(p.PB12, Pull::Down).degrade(),
        Input::new(p.PB7, Pull::Down).degrade(),
        Input::new(p.PB4, Pull::Down).degrade(),
    ];
    #[cfg(feature = "dual-mode-wabble60-keymap")]
    unsafe {
        keymap::keymap_init();
        keymap::keymap_set_ms_per_tick(5);
    }

    hidkbd::peripheral_start(task_id);

    usb::init();

    let mut connection = None;
    let mut ble_epoch: u32 = 0;
    #[cfg(feature = "dual-mode-wabble60-fast-conn")]
    let mut interval_update = conn_interval::IntervalUpdate::default();
    let mut last_poll = 0;
    #[cfg(not(feature = "dual-mode-wabble60-keymap"))]
    let mut button = route::Debounce::default();
    #[cfg(not(feature = "dual-mode-wabble60-keymap"))]
    let mut router = route::Router::default();
    #[cfg(feature = "dual-mode-wabble60-keymap")]
    let mut router = full_route::Router::default();
    #[cfg(feature = "dual-mode-wabble60-keymap")]
    let mut debouncer = wabble::Debouncer::default();
    #[cfg(feature = "dual-mode-wabble60-keymap")]
    let mut report = keymap::KeymapReport::default();
    #[cfg(feature = "dual-mode-wabble60-passkey")]
    let mut gate = hidkbd::physical_passkey::Gate::default();

    #[cfg(feature = "dual-mode-wabble60-passkey-status")]
    let mut pumps = 0u32;
    loop {
        unsafe { TMOS_SystemProcess() };
        #[cfg(feature = "dual-mode-wabble60-passkey-status")]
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
                        clear_keyboard_subscription(handle);
                    }
                }
                _ => {}
            }
        }

        let now = unsafe { TMOS_GetSystemClock() };
        // One bounded input/transport step per two ticks (1.25 ms).
        #[cfg(feature = "dual-mode-wabble60-keymap")]
        const POLL_TICKS: u32 = 8; // 5 ms at 625 µs per TMOS tick
        #[cfg(not(feature = "dual-mode-wabble60-keymap"))]
        const POLL_TICKS: u32 = 2;
        if now.wrapping_sub(last_poll) < POLL_TICKS {
            continue;
        }
        last_poll = now;
        #[cfg(feature = "dual-mode-wabble60-passkey-status")]
        hidkbd::diagnostics::pumps(pumps);
        if let Some(handle) = connection {
            if !LinkDB::is_connected(handle) {
                clear_keyboard_subscription(handle);
                connection = None;
                ble_epoch = ble_epoch.wrapping_add(1);
            }
        }

        #[cfg(not(feature = "dual-mode-wabble60-keymap"))]
        let pressed = button.sample(now, sample_key());
        let encrypted = connection.is_some_and(|handle| LinkDB::state(handle, LINK_ENCRYPTED) != 0);
        #[cfg(feature = "dual-mode-wabble60-fast-conn")]
        if interval_update.poll(now, connection.map(|_| ble_epoch), encrypted) {
            if let Some(handle) = connection {
                hidkbd::request_keyboard_interval(handle);
            }
        }
        let ble_ready = connection.is_some_and(|handle| {
            encrypted
                && GATTServApp::read_char_cfg(handle, ptr::addr_of!(hidkbdservice::HID_REPORT_CLIENT_CHARCFG).cast())
                    & GATT_CLIENT_CFG_NOTIFY
                    != 0
        });
        let paths = [
            usb::state(),
            route::State {
                ready: ble_ready,
                busy: false,
                epoch: ble_epoch,
            },
        ];
        #[cfg(feature = "dual-mode-wabble60-keymap")]
        {
            let mut raw = [false; wabble::KEYS];
            for (c, col) in cols.iter_mut().enumerate() {
                col.set_high();
                hal::delay_us(5);
                for (r, row) in rows.iter().enumerate() {
                    if let Some(index) = wabble::key_index(c, r) {
                        raw[index] = row.is_high();
                    }
                }
                col.set_low();
            }
            #[cfg(feature = "dual-mode-wabble60-passkey")]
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
                    router.suppress();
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
                    router.observe(report.keyboard);
                }
            }
            #[cfg(not(feature = "dual-mode-wabble60-passkey"))]
            {
                debouncer.update(&raw, |index, pressed| unsafe {
                    if pressed {
                        keymap::keymap_register_input_keypress(index);
                    } else {
                        keymap::keymap_register_input_keyrelease(index);
                    }
                });
                unsafe { keymap::keymap_tick(&mut report) };
                router.observe(report.keyboard);
            }
            match router.poll(now, paths) {
                Some(full_route::Action::Send(send)) => {
                    let accepted = match send.route {
                        route::Route::Usb => usb::try_send(send.epoch, send.report),
                        route::Route::Ble => {
                            ble_ready
                                && send.epoch == ble_epoch
                                && connection.is_some_and(|handle| notify_keyboard(handle, send.report))
                        }
                    };
                    if accepted {
                        router.accepted(send);
                    }
                }
                Some(full_route::Action::CancelUsb(epoch)) => usb::cancel_pending(epoch),
                None => {}
            }
        }
        #[cfg(not(feature = "dual-mode-wabble60-keymap"))]
        match router.poll(now, pressed, paths) {
            Some(route::Action::Send(send)) => {
                let data = send.report.bytes();
                let accepted = match send.route {
                    route::Route::Usb => usb::try_send(send.epoch, data),
                    route::Route::Ble => {
                        ble_ready
                            && send.epoch == ble_epoch
                            && connection.is_some_and(|handle| notify_keyboard(handle, data))
                    }
                };
                if accepted {
                    router.accepted(send);
                }
            }
            Some(route::Action::CancelUsb { epoch }) => usb::cancel_pending(epoch),
            None => {}
        }
    }
}

#[cfg(feature = "dual-mode-wabble60-passkey")]
fn send_passkey_response(response: hidkbd::physical_passkey::Response) {
    // Send the user-entered value to the vendor API and never log the value.
    let _ = unsafe { hal::ble::ffi::GAPBondMgr_PasscodeRsp(response.handle, response.status, response.value) };
}

fn clear_keyboard_subscription(conn_handle: u16) {
    // As in the C cleanup, never carry a stale CCCD entry into a reused handle.
    GATTServApp::init_char_cfg(
        conn_handle,
        ptr::addr_of_mut!(hidkbdservice::HID_REPORT_CLIENT_CHARCFG).cast(),
    );
}

fn notify_keyboard(conn_handle: u16, report: [u8; 8]) -> bool {
    // The foreground loop is the only sender. A successful notification
    // transfers its own buffer to the BLE stack; never reuse it in the app.
    unsafe {
        let handle = hidkbdservice::HID_REPORT_VALUE_HANDLE;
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
