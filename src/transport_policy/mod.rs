//! Transport policy for a keyboard that can send reports over USB, BLE, and a 2.4 GHz dongle.
//!
//! The policy is plain data.
//! Callers feed it a [`Snapshot`] of the links and the latest keyboard report,
//! and read back a small list of [`Action`]s to carry out.
//! Nothing here touches hardware, allocates, or uses `unsafe`.

pub mod backend;
mod handoff;
pub mod intent;
pub mod link;
pub mod pairing;
pub mod router;

pub use backend::{drive, Outcome, TransportBackend};
pub use handoff::Router;
pub use intent::{Intent, OutputPreference, Priority, SuspendPolicy};
pub use link::{
    BleLink, BleProfile, DongleLink, Epoch, Link, Links, Slot, Snapshot, Target, Ticks, UsbLink,
};
pub use pairing::{PairingGate, PairingRequest};
pub use router::{Policy, PolicyConfig};

/// An 8-byte boot-keyboard report.
pub type Report = [u8; 8];

/// The report with no keys and no modifiers held.
pub const NEUTRAL: Report = [0; 8];

/// A request for the policy to do something on a transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Send `report` to `target`, provided that target is still in session `epoch`.
    SendReport {
        target: Target,
        epoch: Epoch,
        report: Report,
    },
    /// Drop the pending USB IN transfer from session `epoch`, if that session is still current.
    CancelUsb(Epoch),
    /// Advertise `profile` and accept new bonds until pairing stops.
    StartPairing { profile: BleProfile },
    /// Stop accepting new bonds.
    StopPairing,
    /// Drop the current BLE connection because it never authenticated.
    DisconnectUnauthenticated,
    /// Drop the current BLE connection so another profile can connect.
    DisconnectBle { epoch: Epoch },
    /// Advertise `profile` for bonded reconnects only.
    Reconnect { profile: BleProfile },
    /// Erase the stored bond for `profile`.
    ClearBond(BleProfile),
}

/// The most actions one [`Policy::poll`] can return.
/// Six covers the worst poll: a bond clear, a pairing stop, an unauthenticated disconnect,
/// a report send, a BLE disconnect, and a reconnect.
pub const MAX_ACTIONS: usize = 6;

/// The actions from one poll, in the order they should be carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Actions {
    items: [Option<Action>; MAX_ACTIONS],
    len: usize,
}

impl Actions {
    pub const fn new() -> Self {
        Self {
            items: [None; MAX_ACTIONS],
            len: 0,
        }
    }

    /// Appends `action`.
    ///
    /// The policy emits at most one action per concern in a poll,
    /// so overflowing [`MAX_ACTIONS`] is a bug in the policy rather than a runtime condition.
    pub fn push(&mut self, action: Action) {
        assert!(self.len < MAX_ACTIONS, "too many actions in one poll");
        self.items[self.len] = Some(action);
        self.len += 1;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, index: usize) -> Option<Action> {
        if index < self.len {
            self.items[index]
        } else {
            None
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Action> + '_ {
        self.items[..self.len].iter().copied().flatten()
    }

    /// The report send in this batch, if there is one.
    pub fn send(&self) -> Option<Action> {
        self.iter()
            .find(|action| matches!(action, Action::SendReport { .. }))
    }

    pub fn contains(&self, action: Action) -> bool {
        self.iter().any(|a| a == action)
    }
}

impl Default for Actions {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
