//! Link states, targets, and the session counter that tags each transport.

/// A monotonic session counter owned by one transport.
///
/// The transport bumps it whenever a link resets, disconnects, or starts a new session.
/// The newtype keeps an epoch apart from the `u32` tick counts and profile indexes
/// that travel through the same call sites,
/// and it keeps the counter opaque so only the transport decides when a session ends.
/// Epochs are compared for equality only, so wrapping is harmless.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Epoch(u32);

impl Epoch {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    /// The epoch after one session change.
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// A monotonic tick count, such as the TMOS clock.
///
/// Durations use wrapping subtraction, so they stay correct across the counter wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticks(pub u32);

impl Ticks {
    pub const fn elapsed_since(self, earlier: Ticks) -> u32 {
        self.0.wrapping_sub(earlier.0)
    }
}

/// A stored BLE bond slot.
///
/// The field is private, so a profile index outside `0..COUNT` cannot be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BleProfile(u8);

impl BleProfile {
    pub const COUNT: usize = 3;

    pub const fn from_index(index: u8) -> Option<Self> {
        if (index as usize) < Self::COUNT {
            Some(Self(index))
        } else {
            None
        }
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Where keyboard reports can go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Usb,
    Ble(BleProfile),
    Dongle,
}

/// A transport that owns an epoch, a busy flag, and a record of what it last delivered.
///
/// BLE profiles share the one radio link, so they share one slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Usb,
    Ble,
    Dongle,
}

impl Slot {
    pub const COUNT: usize = 3;
    pub const ALL: [Slot; Slot::COUNT] = [Slot::Usb, Slot::Ble, Slot::Dongle];

    pub const fn index(self) -> usize {
        match self {
            Slot::Usb => 0,
            Slot::Ble => 1,
            Slot::Dongle => 2,
        }
    }
}

impl Target {
    pub const fn slot(self) -> Slot {
        match self {
            Target::Usb => Slot::Usb,
            Target::Ble(_) => Slot::Ble,
            Target::Dongle => Slot::Dongle,
        }
    }
}

/// The USB device link, as the firmware observes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsbLink {
    /// No host is present.
    #[default]
    Disconnected,
    /// VBUS is present, but the host has not configured the device.
    /// Only boards with VBUS sensing can report this.
    VbusOnly,
    /// The host has configured the device, and the bus is not suspended.
    Enumerated,
    /// The bus is suspended.
    /// `vbus_present` is `Some(true)` when sensing says the host still supplies power,
    /// `Some(false)` when sensing says power is gone,
    /// and `None` on boards that cannot sense VBUS.
    Suspended { vbus_present: Option<bool> },
}

/// The BLE radio link.
///
/// The profile is part of the authenticated state,
/// so "authenticated, but to no profile" cannot be represented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BleLink {
    /// Not advertising and not connected.
    #[default]
    Idle,
    /// Advertising.
    /// `pairing` is true when the advertisement accepts new bonds.
    Advertising { pairing: bool },
    /// A central is connected, but the link is not encrypted with a bond.
    ConnectedUnauthenticated,
    /// A central is connected, encrypted, and subscribed to keyboard reports.
    Authenticated { profile: BleProfile },
}

/// The 2.4 GHz dongle link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DongleLink {
    #[default]
    Unreachable,
    Ready,
}

/// One transport's link state together with its session and capacity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link<S> {
    pub state: S,
    pub epoch: Epoch,
    /// True while the transport cannot accept another report yet.
    pub busy: bool,
}

impl<S> Link<S> {
    pub const fn new(state: S, epoch: Epoch) -> Self {
        Self {
            state,
            epoch,
            busy: false,
        }
    }
}

/// Every transport's link, as sampled for one poll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub usb: Link<UsbLink>,
    pub ble: Link<BleLink>,
    pub dongle: Link<DongleLink>,
    /// Which BLE profiles have a stored bond.
    pub bonded: [bool; BleProfile::COUNT],
}

impl Links {
    pub fn epoch(&self, slot: Slot) -> Epoch {
        match slot {
            Slot::Usb => self.usb.epoch,
            Slot::Ble => self.ble.epoch,
            Slot::Dongle => self.dongle.epoch,
        }
    }

    pub fn busy(&self, slot: Slot) -> bool {
        match slot {
            Slot::Usb => self.usb.busy,
            Slot::Ble => self.ble.busy,
            Slot::Dongle => self.dongle.busy,
        }
    }
}

/// Everything the policy reads in one poll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub now: Ticks,
    pub links: Links,
}
