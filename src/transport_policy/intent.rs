//! What the user asks the policy to do.

use crate::transport_policy::link::{BleProfile, Target};

/// Which output the user wants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputPreference {
    /// Use the first usable output in the configured priority order.
    #[default]
    Auto,
    /// Use only this output.
    /// When it cannot receive reports, nothing is sent anywhere else.
    Pinned(Target),
}

/// What Auto does while the USB bus is suspended and the host may still be supplying power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SuspendPolicy {
    /// Keep USB selected, so keystrokes typed while the host sleeps
    /// are not delivered to a wireless host.
    #[default]
    StayOnUsb,
    /// Treat a suspended USB bus as unavailable, so Auto may fall back to wireless.
    Fallback,
}

/// The order Auto tries outputs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Usb,
    Ble,
    Dongle,
}

/// A user request applied with [`crate::transport_policy::Policy::intend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    SetPreference(OutputPreference),
    SetSuspendPolicy(SuspendPolicy),
    /// Allow new bonds on `profile` until the pairing timeout or a cancel.
    OpenPairing {
        profile: BleProfile,
    },
    CancelPairing,
    ClearBond(BleProfile),
}
