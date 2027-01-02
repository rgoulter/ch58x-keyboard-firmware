// Adapted from the WCH CH583 EVT SDK:
//  EVT/EXAM/USB/Device/CompoundDev/src/Main.c
// See THIRD_PARTY_NOTICES.md.
//
// Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
// Attention: This software (modified or not) and binary are used for
// microcontroller manufactured by Nanjing Qinheng Microelectronics.

//! USBFS packet handling for the keyboard and diagnostic HID interfaces.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use ch58x_hal as hal;
use qingke_rt::highcode;

use crate::isr_cell::{DmaBuf, IsrOwned};
use crate::usb_proto::SetupPacket;
use crate::{board as board_mod, route, usb_hw as hw, usb_proto as proto};

// The host-selected configuration; zero is not ready.
static DEV_CONFIG: AtomicU8 = AtomicU8::new(0);
// The USB interrupt owns packet completion; the foreground owns the copy.
static EPOCH: AtomicU32 = AtomicU32::new(0);
static TX_BUSY: AtomicBool = AtomicBool::new(false);
// The bRequest byte of the setup packet in progress,
// which selects the dispatch path for IN and OUT handling.
static SETUP_REQ_CODE: IsrOwned<u8> = IsrOwned::new(0);
// The remaining byte count for the control transfer in progress,
// which the descriptor handlers decrement as they send each chunk.
static SETUP_REQ_LEN: IsrOwned<u16> = IsrOwned::new(0);
// The remaining descriptor bytes still to send,
// which advance as each control-IN chunk is copied out.
static DESCR_PTR: IsrOwned<&'static [u8]> = IsrOwned::new(&[]);
// Sleep status flags holding the remote-wakeup state,
// where bit zero tracks whether the host enabled wakeup.
static USB_SLEEP_STATUS: AtomicU8 = AtomicU8::new(0x00);

// HID idle and protocol values, with one entry per interface.
// Class requests on an interface read and update the matching entry.
static HID_STATE: IsrOwned<proto::HidInterfaceState> = IsrOwned::new(proto::HidInterfaceState::new());

// The endpoint-zero buffer, holding the OUT, IN, and setup sections in order
// with sixty-four bytes reserved for each section.
static EP0_DATABUF: DmaBuf<{ 64 + 64 + 64 }> = DmaBuf::new([0; 64 + 64 + 64]);
// The endpoint-one buffer, holding the OUT and IN sections in order
// with sixty-four bytes reserved for each section.
static EP1_DATABUF: DmaBuf<{ 64 + 64 }> = DmaBuf::new([0; 64 + 64]);
// The endpoint-two buffer, holding the OUT and IN sections in order
// with sixty-four bytes reserved for each section.
static EP2_DATABUF: DmaBuf<{ 64 + 64 }> = DmaBuf::new([0; 64 + 64]);
// The endpoint-three buffer, holding the OUT and IN sections in order
// with sixty-four bytes reserved for each section.
static EP3_DATABUF: DmaBuf<{ 64 + 64 }> = DmaBuf::new([0; 64 + 64]);

// The USB device registers are initialised with the endpoint buffer addresses
// through the hardware wrappers.
pub fn init() {
    let ep0_dma = EP0_DATABUF.as_ptr() as u32 as u16;
    let ep1_dma = EP1_DATABUF.as_ptr() as u32 as u16;
    let ep2_dma = EP2_DATABUF.as_ptr() as u32 as u16;
    let ep3_dma = EP3_DATABUF.as_ptr() as u32 as u16;
    hw::device_init(ep0_dma, ep1_dma, ep2_dma, ep3_dma);
    unsafe { qingke::pfic::enable_interrupt(hal::pac::Interrupt::USB as u8) };
}

// A pending transfer event is handled by dispatching tokens and setup packets,
// clearing the transfer flag once each stage completes.
fn handle_transfer_event() {
    let int_st = hw::read_int_status();
    if !hw::is_idle_token(int_st) {
        // Packets carrying a real token are dispatched below,
        // while idle tokens need no further handling.
        handle_token(int_st);
        hw::clear_transfer_flag();
    }
    if hw::is_setup_active(int_st) {
        handle_setup_token();
        hw::clear_transfer_flag();
    }
}

// A token is dispatched by decoding its PID and endpoint number,
// calling the matching IN or OUT handler.
fn handle_token(int_st: u8) {
    let token = hw::token_from_int_st(int_st);
    let endpoint = hw::endpoint_from_int_st(int_st);
    let tog_ok = hw::is_toggle_ok(int_st);
    match token {
        hw::Token::In => handle_in_token(endpoint),
        hw::Token::Out => handle_out_token(endpoint, tog_ok),
        _ => {}
    }
}

// An IN token is dispatched by endpoint number, with endpoint zero served directly
// and other endpoints completed through the hardware wrapper.
fn handle_in_token(endpoint: Option<hw::Endpoint>) {
    match endpoint {
        Some(hw::Endpoint::Ep0) => handle_ep0_in(),
        Some(hw::Endpoint::Ep1) if TX_BUSY.swap(false, Ordering::Relaxed) => {
            hw::finish_in(hw::Endpoint::Ep1);
        }
        _ => {}
    }
}

fn handle_out_token(endpoint: Option<hw::Endpoint>, tog_ok: bool) {
    match endpoint {
        Some(hw::Endpoint::Ep0) => handle_ep0_out(),
        Some(ep) if tog_ok => hw::toggle_rx(ep),
        _ => {}
    }
}

// An endpoint-zero IN token is dispatched by the stored setup request code.
fn handle_ep0_in() {
    let req_code = unsafe { *SETUP_REQ_CODE.get() };
    match req_code {
        x if x == proto::USB_GET_DESCRIPTOR => handle_ep0_in_descriptor(),
        x if x == proto::USB_SET_ADDRESS => handle_ep0_in_address(),
        x if x == proto::USB_SET_FEATURE => {}
        _ => handle_ep0_in_status(),
    }
}

// The next chunk of the descriptor data stage is copied out and the transmit toggle flips,
// so the host receives the remaining bytes in endpoint-sized pieces.
fn handle_ep0_in_descriptor() {
    let req_len = unsafe { *SETUP_REQ_LEN.get() };
    let len = proto::ep0_chunk_len(req_len, board_mod::EP0_SIZE);
    let descr = unsafe { *DESCR_PTR.get() };
    let chunk = &descr[..len as usize];
    unsafe { EP0_DATABUF.copy_from_slice(chunk) };
    let remaining = unsafe { SETUP_REQ_LEN.get_mut() };
    *remaining -= len as u16;
    let rest = &descr[len as usize..];
    unsafe { DESCR_PTR.set(rest) };
    hw::set_tx_len(hw::Endpoint::Ep0, len);
    hw::toggle_tx(hw::Endpoint::Ep0);
}

// Address setup completion applies the stored device address
// and arms ACK for reception with NAK for transmission.
fn handle_ep0_in_address() {
    let req_len = unsafe { *SETUP_REQ_LEN.get() };
    hw::set_device_address(req_len as u8);
    hw::ep0_set_ack_nak();
}

// The status stage is completed with a zero-length packet, which ends the control transfer.
fn handle_ep0_in_status() {
    hw::set_tx_len(hw::Endpoint::Ep0, 0);
    hw::ep0_set_ack_nak();
}

// An endpoint-zero OUT token reports the keyboard LED state,
// where the first received byte carries the Num, Caps, and Scroll Lock bits.
fn handle_ep0_out() {
    // This single-key proof does not expose an LED.
}

// A setup packet is parsed and then dispatched to class or standard handling,
// with the data direction decided from the request-type bit.
fn handle_setup_token() {
    hw::ep0_setup_entry();
    // The setup packet is parsed from the endpoint buffer,
    // which holds the eight raw setup bytes.
    let ep0 = unsafe { EP0_DATABUF.as_slice() };
    let setup = SetupPacket::from_bytes(ep0);
    unsafe { SETUP_REQ_LEN.set(setup.length) };
    unsafe { SETUP_REQ_CODE.set(setup.request) };
    let chtype = setup.request_type;
    let mut len: u8 = 0;
    let mut errflag: u8 = 0;
    if !setup.is_standard() {
        // Non-standard requests cover class and vendor types,
        // so they take the class and vendor path below.
        handle_nonstandard_setup(&setup, &mut len, &mut errflag);
    } else {
        handle_standard_setup(&setup, &mut len, &mut errflag);
    }
    // Unsupported or failed requests stall endpoint zero,
    // while supported requests answer with the pending data length or an empty packet.
    if errflag == 0xFF {
        // The endpoint is stalled to report the failed request.
        hw::ep0_stall();
    } else if (chtype & 0x80) > 0 {
        // Uploads return the next data chunk of the pending length.
        let req_len = unsafe { *SETUP_REQ_LEN.get() };
        len = proto::ep0_chunk_len(req_len, board_mod::EP0_SIZE);
        let remaining = unsafe { SETUP_REQ_LEN.get_mut() };
        *remaining -= len as u16;
        hw::ep0_data_ack(len);
    } else {
        // Downloads complete with an empty data stage.
        len = 0;
        hw::ep0_data_ack(len);
    }
}

// A non-standard setup request is dispatched by type, covering vendor requests
// on one path and HID class requests on the other.
fn handle_nonstandard_setup(setup: &SetupPacket, len: &mut u8, errflag: &mut u8) {
    if (setup.request_type & proto::USB_REQ_TYP_VENDOR) != 0 {
        // Vendor requests are not implemented.
    } else if (setup.request_type & proto::USB_REQ_TYP_CLASS) != 0 {
        handle_hid_class_request(setup, len, errflag);
    }
}

// A HID class request sets or returns the idle, protocol, or report value,
// stalling when the interface number is out of range.
fn handle_hid_class_request(setup: &SetupPacket, len: &mut u8, errflag: &mut u8) {
    let req_code = unsafe { *SETUP_REQ_CODE.get() };
    if setup.is_status_report_request() {
        let report = crate::status_report::encode(crate::diagnostics::DIAGNOSTICS.snapshot());
        let len = proto::clamp_to_descriptor(setup.length, report.len() as u16);
        unsafe {
            EP0_DATABUF.copy_from_slice(&report[..len as usize]);
            SETUP_REQ_LEN.set(len);
        }
        return;
    }
    match req_code {
        x if x == proto::DEF_USB_SET_IDLE => {
            // The idle duration for HID input reports is stored per interface.
            if setup.index > board_mod::INTERFACE_MAX_INDEX as u16 {
                *errflag = 0xFF;
            } else {
                unsafe { HID_STATE.get_mut() }.set_idle(setup.index as usize, (setup.value >> 8) as u8);
            }
        }
        x if x == proto::DEF_USB_SET_REPORT => {
            if setup.index == u16::from(board_mod::STATUS_INTERFACE) {
                *errflag = 0xff;
            }
            // Reports from the host need no action on the keyboard interface.
        }
        x if x == proto::DEF_USB_SET_PROTOCOL => {
            // The HID protocol selected by the host is stored per interface.
            if setup.index > board_mod::INTERFACE_MAX_INDEX as u16 || setup.value > 1 {
                *errflag = 0xFF;
            } else {
                let state = unsafe { HID_STATE.get_mut() };
                if setup.index == 0 && state.get_protocol(0) != setup.value as u8 {
                    invalidate_tx();
                    EPOCH.fetch_add(1, Ordering::Relaxed);
                }
                state.set_protocol(setup.index as usize, setup.value as u8);
            }
        }
        x if x == proto::DEF_USB_GET_IDLE => {
            // The stored idle value for the interface is returned to the host.
            if setup.index > board_mod::INTERFACE_MAX_INDEX as u16 {
                *errflag = 0xFF;
            } else {
                let idle = unsafe { HID_STATE.get() }.get_idle(setup.index as usize);
                let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
                ep0[0] = idle;
                *len = 1;
            }
        }
        x if x == proto::DEF_USB_GET_PROTOCOL => {
            // The stored protocol value for the interface is returned to the host.
            if setup.index > board_mod::INTERFACE_MAX_INDEX as u16 {
                *errflag = 0xFF;
            } else {
                let protocol = unsafe { HID_STATE.get() }.get_protocol(setup.index as usize);
                let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
                ep0[0] = protocol;
                *len = 1;
            }
        }
        _ => {
            *errflag = 0xFF;
        }
    }
}

// A standard setup request is dispatched by its request code
// to the matching control handler.
fn handle_standard_setup(setup: &SetupPacket, len: &mut u8, errflag: &mut u8) {
    let req_code = unsafe { *SETUP_REQ_CODE.get() };
    match req_code {
        x if x == proto::USB_GET_DESCRIPTOR => handle_get_descriptor(setup, len, errflag),
        x if x == proto::USB_SET_ADDRESS => handle_set_address(setup),
        x if x == proto::USB_GET_CONFIGURATION => handle_get_configuration(),
        x if x == proto::USB_SET_CONFIGURATION => handle_set_configuration(setup),
        x if x == proto::USB_CLEAR_FEATURE => handle_clear_feature(setup, errflag),
        x if x == proto::USB_SET_FEATURE => handle_set_feature(setup, errflag),
        x if x == proto::USB_GET_INTERFACE => handle_get_interface(),
        x if x == proto::USB_SET_INTERFACE => handle_set_interface(),
        x if x == proto::USB_GET_STATUS => handle_get_status(setup),
        _ => {
            *errflag = 0xFF;
        }
    }
}

// A GET_DESCRIPTOR request resolves the descriptor and streams its first chunk,
// flagging the device ready once the mouse report descriptor is served.
fn handle_get_descriptor(setup: &SetupPacket, len: &mut u8, errflag: &mut u8) {
    match proto::resolve_descriptor(setup.descriptor_type(), setup.descriptor_index(), setup.index) {
        Some(resolved) => {
            unsafe { DESCR_PTR.set(resolved.data) };
            *len = resolved.len;
        }
        None => {
            // Unsupported descriptor types are rejected with an error flag.
            *errflag = 0xFF;
        }
    }
    if *errflag != 0xFF {
        let req_len = unsafe { *SETUP_REQ_LEN.get() };
        let clamped = proto::clamp_to_descriptor(req_len, *len as u16);
        unsafe { SETUP_REQ_LEN.set(clamped) };
        *len = proto::ep0_chunk_len(clamped, board_mod::EP0_SIZE);
        let descr = unsafe { *DESCR_PTR.get() };
        let chunk = &descr[..*len as usize];
        unsafe { EP0_DATABUF.copy_from_slice(chunk) };
        let rest = &descr[*len as usize..];
        unsafe { DESCR_PTR.set(rest) };
    }
}

// A SET_ADDRESS request stores the new address for the following IN stage,
// which applies it once the status stage completes.
fn handle_set_address(setup: &SetupPacket) {
    unsafe { SETUP_REQ_LEN.set(setup.value & 0xFF) };
}

// A GET_CONFIGURATION request returns the active configuration value,
// clamping the reply to one byte when the host asked for more.
fn handle_get_configuration() {
    let config = DEV_CONFIG.load(Ordering::Relaxed);
    let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
    ep0[0] = config;
    let req_len = unsafe { *SETUP_REQ_LEN.get() };
    if req_len > 1 {
        unsafe { SETUP_REQ_LEN.set(1) };
    }
}

// A SET_CONFIGURATION request stores the configuration value selected by the host.
fn handle_set_configuration(setup: &SetupPacket) {
    let config = setup.value as u8;
    if DEV_CONFIG.swap(config, Ordering::Relaxed) != config {
        invalidate_tx();
        EPOCH.fetch_add(1, Ordering::Relaxed);
    }
}

// A CLEAR_FEATURE request clears the endpoint halt or the device wakeup state,
// matching endpoint recipients by address and the device recipient by value.
fn handle_clear_feature(setup: &SetupPacket, errflag: &mut u8) {
    if (setup.request_type & proto::USB_REQ_RECIP_MASK) == proto::USB_REQ_RECIP_ENDP {
        // Endpoint recipients clear the halt on the decoded direction,
        // rejecting addresses that match no endpoint.
        match hw::decode_clear_feature(setup.index) {
            Some((ep, dir)) => hw::clear_halt(ep, dir),
            None => {
                // Unsupported endpoint addresses are rejected with an error flag.
                *errflag = 0xFF;
            }
        }
    } else if (setup.request_type & proto::USB_REQ_RECIP_MASK) == proto::USB_REQ_RECIP_DEVICE {
        if setup.value == 1 {
            USB_SLEEP_STATUS.fetch_and(!0x01, Ordering::Relaxed);
        }
    } else {
        *errflag = 0xFF;
    }
}

// A SET_FEATURE request sets the endpoint halt or the device wakeup state,
// matching endpoint recipients by full address and the device recipient by value.
fn handle_set_feature(setup: &SetupPacket, errflag: &mut u8) {
    if (setup.request_type & proto::USB_REQ_RECIP_MASK) == proto::USB_REQ_RECIP_ENDP {
        // Endpoint recipients halt the decoded direction,
        // rejecting addresses that match no endpoint.
        match hw::decode_strict_endpoint(setup.index) {
            Some((ep, dir)) => hw::set_halt(ep, dir),
            None => {
                // Unsupported endpoint addresses are rejected with an error flag.
                *errflag = 0xFF;
            }
        }
    } else if (setup.request_type & proto::USB_REQ_RECIP_MASK) == proto::USB_REQ_RECIP_DEVICE {
        if setup.value == 1 {
            // Device wakeup is recorded in the sleep status flags.
            USB_SLEEP_STATUS.fetch_or(0x01, Ordering::Relaxed);
        }
    } else {
        *errflag = 0xFF;
    }
}

// A GET_INTERFACE request returns the zero interface value,
// clamping the reply to one byte when the host asked for more.
fn handle_get_interface() {
    let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
    ep0[0] = 0x00;
    let req_len = unsafe { *SETUP_REQ_LEN.get() };
    if req_len > 1 {
        unsafe { SETUP_REQ_LEN.set(1) };
    }
}

// A SET_INTERFACE request accepts any value without action,
// since the interfaces have no alternate settings.
fn handle_set_interface() {}

// A GET_STATUS request reports the endpoint halt or device wakeup state,
// reading the halt from the control register for endpoints and the sleep flags for the device.
fn handle_get_status(setup: &SetupPacket) {
    if (setup.request_type & proto::USB_REQ_RECIP_MASK) == proto::USB_REQ_RECIP_ENDP {
        // Endpoint recipients report one when that direction is halted
        // and zero otherwise.
        let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
        ep0[0] = 0x00;
        if let Some((ep, dir)) = hw::decode_strict_endpoint(setup.index) {
            if hw::is_halted(ep, dir) {
                ep0[0] = 0x01;
            }
        }
    } else if (setup.request_type & proto::USB_REQ_RECIP_MASK) == proto::USB_REQ_RECIP_DEVICE {
        let sleep = USB_SLEEP_STATUS.load(Ordering::Relaxed);
        let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
        ep0[0] = 0x00;
        if sleep > 0 {
            ep0[0] = 0x02;
        } else {
            ep0[0] = 0x00;
        }
    }
    let ep0 = unsafe { EP0_DATABUF.as_mut_slice() };
    ep0[1] = 0;
    let req_len = unsafe { *SETUP_REQ_LEN.get() };
    if req_len >= 2 {
        unsafe { SETUP_REQ_LEN.set(2) };
    }
}

// A bus reset returns the device to its addressed-zero state,
// resetting the address and endpoints before clearing the flag.
fn handle_bus_reset() {
    unsafe { HID_STATE.set(proto::HidInterfaceState::new()) };
    DEV_CONFIG.store(0, Ordering::Relaxed);
    EPOCH.fetch_add(1, Ordering::Relaxed);
    TX_BUSY.store(false, Ordering::Relaxed);
    hw::reset_device();
    hw::clear_transfer_flag();
    hw::clear_reset_flag();
}

// A bus suspend or wake event is acknowledged after checking the suspend state,
// then the suspend flag is cleared.
fn handle_bus_suspend() {
    if hw::bus_suspended() {
        // Acknowledge suspension without additional action.
    } else {
        // Acknowledge resumption without additional action.
    }
    hw::clear_suspend_flag();
}

// Pending USB device transfers are processed by event type,
// dispatching transfer, reset, and suspend events to their handlers.
fn usb_dev_trans_process() {
    match hw::read_int_flags() {
        hw::IntEvent::Transfer => handle_transfer_event(),
        hw::IntEvent::Reset => handle_bus_reset(),
        hw::IntEvent::Suspend => handle_bus_suspend(),
        hw::IntEvent::Other(flags) => hw::clear_other_flags(flags),
    }
}

fn invalidate_tx() {
    // Stop accepting IN tokens without touching the DMA bytes.
    hw::nak_keyboard_in();
    TX_BUSY.store(false, Ordering::Relaxed);
}

pub fn cancel_pending(epoch: u32) {
    critical_section::with(|_| {
        if EPOCH.load(Ordering::Relaxed) == epoch {
            invalidate_tx();
        }
    });
}

pub fn state() -> route::State {
    critical_section::with(|_| route::State {
        ready: DEV_CONFIG.load(Ordering::Relaxed) == 1
            && !hw::bus_suspended()
            && !hw::reset_pending()
            && !hw::is_halted(hw::Endpoint::Ep1, hw::EpDir::In),
        epoch: EPOCH.load(Ordering::Relaxed),
        busy: TX_BUSY.load(Ordering::Relaxed),
    })
}

pub fn try_send(epoch: u32, kind: crate::hid_report::ReportKind, report: [u8; 8]) -> bool {
    critical_section::with(|_| {
        if EPOCH.load(Ordering::Relaxed) != epoch
            || DEV_CONFIG.load(Ordering::Relaxed) != 1
            || TX_BUSY.load(Ordering::Relaxed)
            || hw::bus_suspended()
            || !hw::keyboard_dma_idle()
            || hw::is_halted(hw::Endpoint::Ep1, hw::EpDir::In)
        {
            return false;
        }
        let boot = unsafe { HID_STATE.get() }.get_protocol(0) == 0;
        let mut packet = [0; 9];
        let Some(len) = kind.usb_packet(&report, boot, &mut packet) else {
            // Boot hosts cannot consume other report kinds. Do not route them to BLE.
            return true;
        };

        // The SIE is idle, EP1 is NAK and no transfer IRQ is pending.
        // Copy only the EP1 IN region, not the adjacent OUT DMA region.
        unsafe {
            core::ptr::copy_nonoverlapping(packet.as_ptr(), EP1_DATABUF.as_ptr().cast_mut().add(64), len);
        }
        TX_BUSY.store(true, Ordering::Relaxed);
        // Publish the report bytes before enabling the hardware transaction.
        unsafe { core::arch::asm!("fence iorw, iorw", options(nostack)) };
        hw::start_in(hw::Endpoint::Ep1, len as u8);
        true
    })
}

#[qingke_rt::interrupt]
#[highcode]
fn USB() {
    if hw::reset_pending() {
        handle_bus_reset();
    } else {
        usb_dev_trans_process();
    }
}
