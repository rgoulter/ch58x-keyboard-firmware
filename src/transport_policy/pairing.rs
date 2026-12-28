//! The gate that decides whether a new BLE bond may be created.

use crate::transport_policy::link::{BleLink, BleProfile, Epoch, Ticks};
use crate::transport_policy::{Action, Actions};

/// A pairing attempt reported by the BLE stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairingRequest {
    pub epoch: Epoch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    Closed,
    Open { profile: BleProfile, opened: Ticks },
}

/// Controls when BLE accepts a new bond.
///
/// While the gate is closed, an unauthenticated connection is dropped,
/// so a stranger cannot pair, lock out bonded hosts, or receive keystrokes.
/// While it is open, an unauthenticated connection may finish pairing.
/// The gate closes itself after `timeout` ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairingGate {
    gate: Gate,
    timeout: u32,
    start_pending: Option<BleProfile>,
    stop_pending: bool,
    /// The BLE session whose unauthenticated connection has already been dropped.
    rejected: Option<Epoch>,
    /// The BLE session whose pairing request was refused while the gate was closed.
    refused: Option<Epoch>,
}

/// Whether a pairing request may proceed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairingDecision {
    Accept { profile: BleProfile },
    Reject,
}

impl PairingGate {
    pub const fn new(timeout: u32) -> Self {
        Self {
            gate: Gate::Closed,
            timeout,
            start_pending: None,
            stop_pending: false,
            rejected: None,
            refused: None,
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.gate, Gate::Open { .. })
    }

    pub fn open_profile(&self) -> Option<BleProfile> {
        match self.gate {
            Gate::Open { profile, .. } => Some(profile),
            Gate::Closed => None,
        }
    }

    pub fn open(&mut self, profile: BleProfile, now: Ticks) {
        self.gate = Gate::Open {
            profile,
            opened: now,
        };
        self.start_pending = Some(profile);
        self.stop_pending = false;
    }

    pub fn cancel(&mut self) {
        if self.is_open() {
            self.close();
        }
    }

    fn close(&mut self) {
        self.gate = Gate::Closed;
        self.start_pending = None;
        self.stop_pending = true;
    }

    /// Decides a pairing request from the BLE stack.
    ///
    /// A request is accepted only while the gate is open.
    pub fn request(&mut self, request: PairingRequest) -> PairingDecision {
        match self.gate {
            Gate::Open { profile, .. } => PairingDecision::Accept { profile },
            Gate::Closed => {
                // A refused request shows the central is not a bonded host encrypting,
                // so the connection is dropped without waiting for the authentication timeout.
                self.refused = Some(request.epoch);
                PairingDecision::Reject
            }
        }
    }

    /// Closes an expired gate and drops an unauthenticated connection that is not allowed.
    ///
    /// `may_be_encrypting` is true while an unauthenticated connection is still
    /// within the authentication timeout, so a bonded host can finish encrypting.
    pub fn poll(
        &mut self,
        now: Ticks,
        ble: BleLink,
        ble_epoch: Epoch,
        may_be_encrypting: bool,
        actions: &mut Actions,
    ) {
        if let Gate::Open { opened, .. } = self.gate {
            if now.elapsed_since(opened) >= self.timeout {
                self.close();
            }
        }
        if let Some(profile) = self.start_pending.take() {
            actions.push(Action::StartPairing { profile });
        }

        let unauthenticated = ble == BleLink::ConnectedUnauthenticated;
        let waited_long_enough = !may_be_encrypting || self.refused == Some(ble_epoch);
        if unauthenticated
            && !self.is_open()
            && waited_long_enough
            && self.rejected != Some(ble_epoch)
        {
            self.rejected = Some(ble_epoch);
            actions.push(Action::DisconnectUnauthenticated);
        }
        if !unauthenticated {
            // A later unauthenticated connection is judged afresh.
            self.rejected = None;
            self.refused = None;
        }

        if matches!(ble, BleLink::Authenticated { .. }) && self.is_open() {
            // Pairing finished, so stop accepting new bonds.
            self.close();
        }

        if self.stop_pending {
            self.stop_pending = false;
            actions.push(Action::StopPairing);
        }
    }
}
