//! Readiness and session state reported by the USB and BLE drivers.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Usb,
    Ble,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub ready: bool,
    pub epoch: u32,
    pub busy: bool,
}
