//! The policy that combines user intent, link states, pairing, and report handoff.

use crate::transport_policy::handoff::{Availability, Router};
use crate::transport_policy::intent::{Intent, OutputPreference, Priority, SuspendPolicy};
use crate::transport_policy::link::{BleLink, BleProfile, Epoch, Links, Snapshot, Target, Ticks, UsbLink};
use crate::transport_policy::pairing::{PairingDecision, PairingGate, PairingRequest};
use crate::transport_policy::{Action, Actions, Report};

/// Timeouts and ordering for a [`Policy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolicyConfig {
    /// How long a handoff waits for the outgoing transport to accept a neutral report.
    pub handoff_timeout: u32,
    /// How long pairing mode stays open.
    pub pairing_timeout: u32,
    /// How long an unauthenticated BLE connection may take to encrypt
    /// before it is dropped while pairing is closed.
    /// A bonded host needs this time to reconnect and encrypt.
    pub auth_timeout: u32,
    pub priority: [Priority; 3],
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            // 80 TMOS ticks of 625 µs, matching the firmware's 50 ms handoff.
            handoff_timeout: 80,
            // 30 s, in TMOS ticks.
            pairing_timeout: 48_000,
            // 5 s, in TMOS ticks.
            auth_timeout: 8_000,
            priority: [Priority::Usb, Priority::Dongle, Priority::Ble],
        }
    }
}

/// Chooses the output target from user intent and link states,
/// gates BLE pairing, and routes reports through handoffs.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    config: PolicyConfig,
    preference: OutputPreference,
    suspend_policy: SuspendPolicy,
    /// The BLE profile the user last chose, used when Auto selects BLE.
    ble_profile: BleProfile,
    gate: PairingGate,
    router: Router,
    clear_pending: [bool; BleProfile::COUNT],
    /// A BLE disconnect to emit once the handoff away from that link has finished.
    disconnect_ble: Option<Epoch>,
    reconnect: Option<BleProfile>,
    /// The profile a reconnect was already requested for while the link stayed idle.
    reconnect_requested: Option<BleProfile>,
    /// The BLE session and time at which the current unauthenticated connection was first seen.
    unauth_since: Option<(Epoch, Ticks)>,
    /// The target that was selected but unable to receive reports on the previous poll.
    held: Option<Target>,
}

impl Policy {
    pub fn new(config: PolicyConfig) -> Self {
        Self {
            preference: OutputPreference::Auto,
            suspend_policy: SuspendPolicy::StayOnUsb,
            ble_profile: BleProfile::from_index(0).expect("profile 0 exists"),
            gate: PairingGate::new(config.pairing_timeout),
            router: Router::new(config.handoff_timeout),
            clear_pending: [false; BleProfile::COUNT],
            disconnect_ble: None,
            reconnect: None,
            reconnect_requested: None,
            unauth_since: None,
            held: None,
            config,
        }
    }

    pub fn active(&self) -> Option<Target> {
        self.router.active()
    }

    pub fn pairing_open(&self) -> bool {
        self.gate.is_open()
    }

    pub fn preference(&self) -> OutputPreference {
        self.preference
    }

    /// Applies a user request.
    pub fn intend(&mut self, intent: Intent, now: Ticks) {
        match intent {
            Intent::SetPreference(preference) => {
                self.preference = preference;
                if let OutputPreference::Pinned(Target::Ble(profile)) = preference {
                    self.ble_profile = profile;
                }
            }
            Intent::SetSuspendPolicy(policy) => self.suspend_policy = policy,
            Intent::OpenPairing { profile } => {
                self.ble_profile = profile;
                self.gate.open(profile, now);
            }
            Intent::CancelPairing => self.gate.cancel(),
            Intent::ClearBond(profile) => self.clear_pending[profile.index()] = true,
        }
    }

    /// Answers a pairing request from the BLE stack.
    pub fn pairing_request(&mut self, request: PairingRequest) -> PairingDecision {
        self.gate.request(request)
    }

    pub fn set_relative_bytes(&mut self, mask: u8) {
        self.router.set_relative_bytes(mask);
    }

    pub fn mark_usb_unsynced(&mut self) {
        self.router.require_sync(crate::transport_policy::link::Slot::Usb);
    }

    /// Records the latest HID report.
    pub fn observe(&mut self, report: Report) {
        self.router.observe(report);
    }

    /// Suppresses captured passkey input from the keyboard report stream.
    pub fn suppress(&mut self) {
        self.router.suppress();
    }

    /// Records that the transport accepted a `SendReport` action.
    pub fn accepted(&mut self, send: Action) {
        self.router.accepted(send);
    }

    /// Whether `target` can be selected, and whether it can receive reports.
    fn availability(&self, target: Target, links: &Links) -> Availability {
        availability(self.suspend_policy, target, links)
    }
}

/// Whether `target` can be selected, and whether it can receive reports.
fn availability(suspend_policy: SuspendPolicy, target: Target, links: &Links) -> Availability {
    match target {
        Target::Usb => match links.usb.state {
            UsbLink::Enumerated => Availability::Ready,
            UsbLink::Suspended { vbus_present } => {
                // Without VBUS the host is gone, whatever the suspend policy says.
                let host_may_be_asleep = vbus_present != Some(false);
                if host_may_be_asleep && suspend_policy == SuspendPolicy::StayOnUsb {
                    Availability::Held
                } else {
                    Availability::Absent
                }
            }
            UsbLink::Disconnected | UsbLink::VbusOnly => Availability::Absent,
        },
        Target::Ble(profile) => match links.ble.state {
            BleLink::Authenticated { profile: connected } if connected == profile => Availability::Ready,
            _ => Availability::Absent,
        },
        Target::Dongle => match links.dongle.state {
            crate::transport_policy::link::DongleLink::Ready => Availability::Ready,
            crate::transport_policy::link::DongleLink::Unreachable => Availability::Absent,
        },
    }
}

impl Policy {
    fn selectable(&self, target: Target, links: &Links) -> bool {
        self.availability(target, links) != Availability::Absent
    }

    /// The BLE profile Auto would use.
    ///
    /// If a host is authenticated, that is the connected profile.
    /// Otherwise it is the profile the user last chose.
    fn auto_ble_profile(&self, links: &Links) -> BleProfile {
        match links.ble.state {
            BleLink::Authenticated { profile } => profile,
            _ => self.ble_profile,
        }
    }

    fn desired(&self, links: &Links) -> Option<Target> {
        match self.preference {
            OutputPreference::Pinned(target) => self.selectable(target, links).then_some(target),
            OutputPreference::Auto => self.config.priority.iter().find_map(|kind| {
                let target = match kind {
                    Priority::Usb => Target::Usb,
                    Priority::Dongle => Target::Dongle,
                    Priority::Ble => Target::Ble(self.auto_ble_profile(links)),
                };
                self.selectable(target, links).then_some(target)
            }),
        }
    }

    /// Advances the policy by one step.
    pub fn poll(&mut self, snapshot: &Snapshot) -> Actions {
        let mut actions = Actions::new();
        let links = &snapshot.links;

        for profile in 0..BleProfile::COUNT {
            if self.clear_pending[profile] {
                self.clear_pending[profile] = false;
                actions.push(Action::ClearBond(BleProfile::from_index(profile as u8).unwrap()));
            }
        }

        let may_be_encrypting = self.unauth_within_grace(snapshot);
        self.gate.poll(
            snapshot.now,
            links.ble.state,
            links.ble.epoch,
            may_be_encrypting,
            &mut actions,
        );

        self.plan_ble_link(links);

        let before = self.router.active();
        if let Some(action) = self.poll_reports(snapshot) {
            actions.push(action);
        }

        // Disconnect the old BLE host only after its neutral report has been handed off.
        if let Some(epoch) = self.disconnect_ble {
            let still_leaving = matches!(self.router.active(), Some(Target::Ble(_)))
                && before == self.router.active()
                && self.leaving_ble(links);
            if !still_leaving && links.ble.epoch == epoch {
                self.disconnect_ble = None;
                actions.push(Action::DisconnectBle { epoch });
            } else if links.ble.epoch != epoch {
                self.disconnect_ble = None;
            }
        }
        if links.ble.state != BleLink::Idle {
            self.reconnect_requested = None;
        }
        if let Some(profile) = self.reconnect {
            if links.ble.state == BleLink::Idle && !self.gate.is_open() {
                self.reconnect = None;
                if self.reconnect_requested != Some(profile) {
                    self.reconnect_requested = Some(profile);
                    actions.push(Action::Reconnect { profile });
                }
            }
        }

        actions
    }

    /// Advances report selection and handoff without performing pairing or link control.
    ///
    /// Used by firmware whose existing BLE stack still owns bonding and advertising.
    pub fn poll_reports(&mut self, snapshot: &Snapshot) -> Option<Action> {
        let links = &snapshot.links;
        let desired = self.desired(links);
        // Copy the one setting that availability depends on,
        // so the closure does not borrow `self` alongside the router.
        let suspend_policy = self.suspend_policy;
        let routed = self.router.poll(snapshot.now, links, desired, |target| {
            availability(suspend_policy, target, links)
        });

        // While the selected target is held, such as a suspended USB host that may be asleep,
        // forget intermediate reports so they are not replayed when it wakes.
        let holding = self
            .router
            .active()
            .is_some_and(|target| availability(suspend_policy, target, links) == Availability::Held);
        let active = self.router.active();
        if holding {
            self.router.keep_latest_only();
        } else if let Some(held) = self.held {
            if active == Some(held) && availability(suspend_policy, held, links) == Availability::Ready {
                // The host may have dropped its key state while it was suspended,
                // so repeat the current report once it can receive again.
                self.router.require_sync(held.slot());
            }
        }
        self.held = if holding { active } else { None };

        routed
    }

    fn leaving_ble(&self, links: &Links) -> bool {
        match (self.router.active(), self.desired(links)) {
            (Some(Target::Ble(active)), desired) => desired != Some(Target::Ble(active)),
            _ => false,
        }
    }

    /// Decides whether the BLE link should move to another profile.
    fn plan_ble_link(&mut self, links: &Links) {
        let wanted = match self.preference {
            OutputPreference::Pinned(Target::Ble(profile)) => Some(profile),
            OutputPreference::Pinned(_) => None,
            OutputPreference::Auto => self.gate.open_profile(),
        };
        let Some(wanted) = wanted else {
            return;
        };
        if let BleLink::Authenticated { profile } = links.ble.state {
            if profile != wanted {
                self.disconnect_ble = Some(links.ble.epoch);
                if links.bonded[wanted.index()] {
                    self.reconnect = Some(wanted);
                }
            }
        } else if links.ble.state == BleLink::Idle
            && links.bonded[wanted.index()]
            && self.preference == OutputPreference::Pinned(Target::Ble(wanted))
        {
            self.reconnect = Some(wanted);
        }
    }

    /// True while an unauthenticated connection may still be a bonded host encrypting.
    fn unauth_within_grace(&mut self, snapshot: &Snapshot) -> bool {
        if snapshot.links.ble.state != BleLink::ConnectedUnauthenticated {
            self.unauth_since = None;
            return false;
        }
        let epoch = snapshot.links.ble.epoch;
        let (_, since) = match self.unauth_since {
            Some((seen, since)) if seen == epoch => (seen, since),
            _ => {
                self.unauth_since = Some((epoch, snapshot.now));
                (epoch, snapshot.now)
            }
        };
        snapshot.now.elapsed_since(since) < self.config.auth_timeout
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self::new(PolicyConfig::default())
    }
}
