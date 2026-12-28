extern crate std;
// Host tests for the transport policy, and a mock backend.

use crate::transport_policy::backend::{drive, Outcome, TransportBackend};
use crate::transport_policy::intent::{Intent, OutputPreference, SuspendPolicy};
use crate::transport_policy::link::{
    BleLink, BleProfile, DongleLink, Epoch, Link, Links, Slot, Snapshot, Target, Ticks, UsbLink,
};
use crate::transport_policy::pairing::{PairingDecision, PairingRequest};
use crate::transport_policy::{Action, Policy, PolicyConfig, Report, NEUTRAL};

const PRESS: Report = [0, 0, 0x04, 0, 0, 0, 0, 0];
const OTHER: Report = [0, 0, 0x05, 0, 0, 0, 0, 0];

fn profile(index: u8) -> BleProfile {
    BleProfile::from_index(index).unwrap()
}

/// A backend that records what each host would have received.
struct Mock {
    snapshot: Snapshot,
    /// Reports accepted by each slot's current session, in order.
    delivered: [std::vec::Vec<Report>; Slot::COUNT],
    /// Every action submitted, including rejected ones.
    submitted: std::vec::Vec<Action>,
    control: std::vec::Vec<Action>,
    reject_stale: bool,
}

impl Mock {
    fn new() -> Self {
        Self {
            snapshot: Snapshot::default(),
            delivered: Default::default(),
            submitted: std::vec::Vec::new(),
            control: std::vec::Vec::new(),
            reject_stale: true,
        }
    }

    fn links(&mut self) -> &mut Links {
        &mut self.snapshot.links
    }

    fn set_now(&mut self, now: u32) {
        self.snapshot.now = Ticks(now);
    }

    fn usb(&mut self, state: UsbLink, epoch: u32) {
        let busy = self.snapshot.links.usb.busy;
        self.snapshot.links.usb = Link {
            state,
            epoch: Epoch::new(epoch),
            busy,
        };
    }

    fn ble(&mut self, state: BleLink, epoch: u32) {
        let busy = self.snapshot.links.ble.busy;
        self.snapshot.links.ble = Link {
            state,
            epoch: Epoch::new(epoch),
            busy,
        };
    }

    fn dongle(&mut self, state: DongleLink, epoch: u32) {
        self.snapshot.links.dongle = Link::new(state, Epoch::new(epoch));
    }

    fn host(&self, slot: Slot) -> &[Report] {
        &self.delivered[slot.index()]
    }
}

impl TransportBackend for Mock {
    fn snapshot(&mut self) -> Snapshot {
        self.snapshot
    }

    fn submit(&mut self, action: Action) -> Outcome {
        self.submitted.push(action);
        match action {
            Action::SendReport {
                target,
                epoch,
                report,
            } => {
                let slot = target.slot();
                if self.reject_stale && self.snapshot.links.epoch(slot) != epoch {
                    return Outcome::Stale;
                }
                if self.snapshot.links.busy(slot) {
                    return Outcome::Busy;
                }
                let ready = match target {
                    Target::Usb => self.snapshot.links.usb.state == UsbLink::Enumerated,
                    Target::Ble(profile) => {
                        self.snapshot.links.ble.state == BleLink::Authenticated { profile }
                    }
                    Target::Dongle => self.snapshot.links.dongle.state == DongleLink::Ready,
                };
                if !ready {
                    return Outcome::Busy;
                }
                self.delivered[slot.index()].push(report);
                Outcome::Done
            }
            Action::CancelUsb(epoch) => {
                self.control.push(action);
                if self.snapshot.links.usb.epoch != epoch {
                    Outcome::Stale
                } else {
                    self.snapshot.links.usb.busy = false;
                    Outcome::Done
                }
            }
            other => {
                self.control.push(other);
                Outcome::Done
            }
        }
    }
}

fn step(policy: &mut Policy, mock: &mut Mock, now: u32) -> crate::transport_policy::Actions {
    mock.set_now(now);
    drive(policy, mock)
}

fn sends(actions: &crate::transport_policy::Actions) -> std::vec::Vec<(Target, Report)> {
    actions
        .iter()
        .filter_map(|action| match action {
            Action::SendReport { target, report, .. } => Some((target, report)),
            _ => None,
        })
        .collect()
}

#[test]
fn usb_unplug_and_replug_while_holding_a_key_releases_ble_then_resyncs_usb() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);
    assert_eq!(mock.host(Slot::Usb), &[PRESS]);

    // Act: unplug USB while the key is still held.
    mock.usb(UsbLink::Disconnected, 2);
    step(&mut policy, &mut mock, 1);
    let ble_after_unplug = mock.host(Slot::Ble).to_vec();

    // Plug USB back in while the key is still held.
    mock.usb(UsbLink::Enumerated, 3);
    step(&mut policy, &mut mock, 2);
    step(&mut policy, &mut mock, 3);
    step(&mut policy, &mut mock, 4);

    // Assert:
    assert_eq!(ble_after_unplug, &[PRESS]);
    assert_eq!(mock.host(Slot::Ble), &[PRESS, NEUTRAL]);
    assert_eq!(mock.host(Slot::Usb), &[PRESS, PRESS]);
    assert_eq!(policy.active(), Some(Target::Usb));
}

#[test]
fn usb_suspend_with_vbus_stays_on_usb_and_does_not_leak_to_ble() {
    // Assemble:
    let mut policy = Policy::default();
    policy.intend(Intent::SetSuspendPolicy(SuspendPolicy::StayOnUsb), Ticks(0));
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act: the host sleeps, VBUS is still present, and the user types another key.
    mock.usb(
        UsbLink::Suspended {
            vbus_present: Some(true),
        },
        1,
    );
    policy.observe(OTHER);
    step(&mut policy, &mut mock, 1);
    policy.observe(NEUTRAL);
    step(&mut policy, &mut mock, 2);
    let ble_while_suspended = mock.host(Slot::Ble).to_vec();
    let active_while_suspended = policy.active();

    // The host wakes with nothing held.
    mock.usb(UsbLink::Enumerated, 1);
    step(&mut policy, &mut mock, 3);

    // Assert:
    assert!(ble_while_suspended.is_empty());
    assert_eq!(active_while_suspended, Some(Target::Usb));
    assert!(mock.host(Slot::Ble).is_empty());
    assert_eq!(mock.host(Slot::Usb), &[PRESS, NEUTRAL]);
}

#[test]
fn usb_suspend_without_vbus_falls_back_to_ble() {
    // Assemble:
    let mut policy = Policy::default();
    policy.intend(Intent::SetSuspendPolicy(SuspendPolicy::StayOnUsb), Ticks(0));
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act: suspend is reported, but VBUS sensing says the host is gone.
    mock.usb(
        UsbLink::Suspended {
            vbus_present: Some(false),
        },
        2,
    );
    step(&mut policy, &mut mock, 1);

    // Assert:
    assert_eq!(policy.active(), Some(Target::Ble(profile(0))));
    assert_eq!(mock.host(Slot::Ble), &[PRESS]);
}

#[test]
fn fallback_suspend_policy_moves_to_ble_even_when_vbus_is_present() {
    // Assemble:
    let mut policy = Policy::default();
    policy.intend(Intent::SetSuspendPolicy(SuspendPolicy::Fallback), Ticks(0));
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act:
    mock.usb(
        UsbLink::Suspended {
            vbus_present: Some(true),
        },
        1,
    );
    let actions = step(&mut policy, &mut mock, 1);
    // USB is still in the same session and not busy, so the held key is released there first.
    let first = sends(&actions);
    step(&mut policy, &mut mock, 2);

    // Assert:
    // A suspended bus does not complete IN transfers, so the neutral report cannot be sent to USB.
    assert_eq!(first, &[(Target::Ble(profile(0)), PRESS)]);
    assert_eq!(mock.host(Slot::Usb), &[PRESS]);
    assert_eq!(mock.host(Slot::Ble), &[PRESS]);
}

#[test]
fn switching_ble_profiles_while_holding_a_key_releases_the_old_profile() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.links().bonded = [true; 3];
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);
    assert_eq!(mock.host(Slot::Ble), &[PRESS]);

    // Act: pin the second profile while the key is held.
    policy.intend(
        Intent::SetPreference(OutputPreference::Pinned(Target::Ble(profile(1)))),
        Ticks(1),
    );
    let release = step(&mut policy, &mut mock, 1);
    let disconnect = step(&mut policy, &mut mock, 2);

    // The old host drops, and the second profile connects.
    mock.ble(BleLink::Idle, 2);
    let reconnect = step(&mut policy, &mut mock, 3);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(1),
        },
        3,
    );
    step(&mut policy, &mut mock, 4);

    // Assert:
    assert_eq!(sends(&release), &[(Target::Ble(profile(0)), NEUTRAL)]);
    assert!(disconnect.contains(Action::DisconnectBle {
        epoch: Epoch::new(1)
    }));
    assert!(reconnect.contains(Action::Reconnect {
        profile: profile(1)
    }));
    assert_eq!(mock.host(Slot::Ble), &[PRESS, NEUTRAL, PRESS]);
    assert_eq!(policy.active(), Some(Target::Ble(profile(1))));
}

#[test]
fn weak_ble_link_does_not_block_the_handoff_past_the_timeout() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);
    assert_eq!(mock.host(Slot::Ble), &[PRESS]);

    // Act: USB enumerates, but BLE stays busy and cannot accept the neutral report.
    mock.usb(UsbLink::Enumerated, 1);
    mock.links().ble.busy = true;
    let during = step(&mut policy, &mut mock, 1);
    let before_timeout = step(&mut policy, &mut mock, 80);
    let after_timeout = step(&mut policy, &mut mock, 81);
    step(&mut policy, &mut mock, 82);

    // Assert:
    assert!(sends(&during).is_empty());
    assert!(sends(&before_timeout).is_empty());
    assert_eq!(sends(&after_timeout), &[(Target::Usb, PRESS)]);
    assert_eq!(mock.host(Slot::Usb), &[PRESS]);
}

#[test]
fn pairing_request_is_rejected_while_the_gate_is_closed_and_usb_typing_continues() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act: a central connects and asks to pair while pairing mode is closed.
    mock.ble(BleLink::ConnectedUnauthenticated, 2);
    let decision = policy.pairing_request(PairingRequest {
        epoch: Epoch::new(2),
    });
    let actions = step(&mut policy, &mut mock, 1);
    policy.observe(OTHER);
    let typing = step(&mut policy, &mut mock, 2);

    // Assert:
    assert_eq!(decision, PairingDecision::Reject);
    assert!(actions.contains(Action::DisconnectUnauthenticated));
    assert_eq!(sends(&typing), &[(Target::Usb, OTHER)]);
    assert_eq!(mock.host(Slot::Usb), &[PRESS, OTHER]);
    assert!(mock.host(Slot::Ble).is_empty());
}

#[test]
fn pairing_is_accepted_only_while_open_and_the_gate_expires() {
    // Assemble:
    let mut policy = Policy::new(PolicyConfig {
        pairing_timeout: 100,
        ..PolicyConfig::default()
    });
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);

    // Act:
    policy.intend(
        Intent::OpenPairing {
            profile: profile(1),
        },
        Ticks(0),
    );
    let opened = step(&mut policy, &mut mock, 0);
    let accepted = policy.pairing_request(PairingRequest {
        epoch: Epoch::new(1),
    });
    let expired = step(&mut policy, &mut mock, 100);
    let after = policy.pairing_request(PairingRequest {
        epoch: Epoch::new(2),
    });

    // Assert:
    assert!(opened.contains(Action::StartPairing {
        profile: profile(1)
    }));
    assert_eq!(
        accepted,
        PairingDecision::Accept {
            profile: profile(1)
        }
    );
    assert!(expired.contains(Action::StopPairing));
    assert!(!policy.pairing_open());
    assert_eq!(after, PairingDecision::Reject);
}

#[test]
fn unauthenticated_ble_is_dropped_after_the_authentication_timeout() {
    // Assemble:
    let mut policy = Policy::new(PolicyConfig {
        auth_timeout: 50,
        ..PolicyConfig::default()
    });
    let mut mock = Mock::new();
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act: the link drops to unauthenticated, as a stranger or a reconnecting bond would.
    mock.ble(BleLink::ConnectedUnauthenticated, 2);
    let early = step(&mut policy, &mut mock, 10);
    policy.observe(OTHER);
    let during = step(&mut policy, &mut mock, 20);
    let late = step(&mut policy, &mut mock, 60);

    // Assert:
    assert!(!early.contains(Action::DisconnectUnauthenticated));
    assert!(sends(&during).is_empty());
    assert_eq!(mock.host(Slot::Ble), &[PRESS]);
    assert!(late.contains(Action::DisconnectUnauthenticated));
    assert!(policy.active().is_none());
}

#[test]
fn epoch_bump_mid_handoff_drops_stale_send_and_resets_sent_state() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Start a handoff from BLE... USB is active, so leave USB by making it unavailable but busy,
    // with the same epoch, so the router waits and may later cancel.
    mock.usb(UsbLink::Disconnected, 1);
    mock.links().usb.busy = true;
    let waiting = step(&mut policy, &mut mock, 1);

    // Act: the USB session ends before the handoff finishes.
    mock.usb(UsbLink::Disconnected, 2);
    mock.links().usb.busy = false;
    let after = step(&mut policy, &mut mock, 2);

    // A stale cancel or send from the old session is ignored by the backend.
    let stale_cancel = mock.submit(Action::CancelUsb(Epoch::new(1)));
    let stale_send = mock.submit(Action::SendReport {
        target: Target::Usb,
        epoch: Epoch::new(1),
        report: NEUTRAL,
    });

    // USB returns in the new session with the key still held.
    mock.usb(UsbLink::Enumerated, 3);
    step(&mut policy, &mut mock, 3);
    step(&mut policy, &mut mock, 4);
    step(&mut policy, &mut mock, 5);

    // Assert:
    assert!(sends(&waiting).is_empty());
    assert!(!after.contains(Action::CancelUsb(Epoch::new(1))));
    assert_eq!(stale_cancel, Outcome::Stale);
    assert_eq!(stale_send, Outcome::Stale);
    assert_eq!(policy.active(), Some(Target::Usb));
    assert_eq!(mock.host(Slot::Usb).last(), Some(&PRESS));
}

#[test]
fn dongle_takes_part_in_the_same_handoff_as_usb_and_ble() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.dongle(DongleLink::Ready, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);
    assert_eq!(mock.host(Slot::Dongle), &[PRESS]);
    assert_eq!(policy.active(), Some(Target::Dongle));

    // Act: the dongle becomes unreachable while the key is held.
    mock.dongle(DongleLink::Unreachable, 2);
    step(&mut policy, &mut mock, 1);

    // USB then enumerates and takes priority over BLE.
    mock.usb(UsbLink::Enumerated, 1);
    step(&mut policy, &mut mock, 2);
    step(&mut policy, &mut mock, 3);
    step(&mut policy, &mut mock, 4);

    // Assert:
    assert_eq!(mock.host(Slot::Ble), &[PRESS, NEUTRAL]);
    assert_eq!(mock.host(Slot::Usb), &[PRESS]);
}

#[test]
fn pinned_output_does_not_fall_back_when_that_output_is_gone() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.intend(
        Intent::SetPreference(OutputPreference::Pinned(Target::Usb)),
        Ticks(0),
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act:
    mock.usb(UsbLink::Disconnected, 2);
    step(&mut policy, &mut mock, 1);
    policy.observe(OTHER);
    step(&mut policy, &mut mock, 2);

    // Assert:
    assert_eq!(policy.active(), None);
    assert!(mock.host(Slot::Ble).is_empty());
}

#[test]
fn clear_bond_is_emitted_once() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();

    // Act:
    policy.intend(Intent::ClearBond(profile(2)), Ticks(0));
    let first = step(&mut policy, &mut mock, 0);
    let second = step(&mut policy, &mut mock, 1);

    // Assert:
    assert!(first.contains(Action::ClearBond(profile(2))));
    assert!(!second.contains(Action::ClearBond(profile(2))));
}

#[test]
fn cancel_pairing_closes_the_gate() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    policy.intend(
        Intent::OpenPairing {
            profile: profile(0),
        },
        Ticks(0),
    );
    step(&mut policy, &mut mock, 0);

    // Act:
    policy.intend(Intent::CancelPairing, Ticks(1));
    let actions = step(&mut policy, &mut mock, 1);

    // Assert:
    assert!(actions.contains(Action::StopPairing));
    assert_eq!(
        policy.pairing_request(PairingRequest {
            epoch: Epoch::new(1)
        }),
        PairingDecision::Reject
    );
}

#[test]
fn reconnect_for_a_pinned_idle_profile_is_requested_once() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.links().bonded = [true; 3];
    mock.ble(BleLink::Idle, 1);
    policy.intend(
        Intent::SetPreference(OutputPreference::Pinned(Target::Ble(profile(1)))),
        Ticks(0),
    );

    // Act:
    let polls: std::vec::Vec<_> = (0..4)
        .map(|now| step(&mut policy, &mut mock, now))
        .collect();

    // Assert:
    assert!(polls[0].contains(Action::Reconnect {
        profile: profile(1)
    }));
    for later in &polls[1..] {
        assert!(!later.contains(Action::Reconnect {
            profile: profile(1)
        }));
    }
}

#[test]
fn waking_from_suspend_repeats_a_key_that_is_still_held() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);

    // Act: the host suspends and wakes again without a new session, with the key still held.
    mock.usb(
        UsbLink::Suspended {
            vbus_present: Some(true),
        },
        1,
    );
    step(&mut policy, &mut mock, 1);
    mock.usb(UsbLink::Enumerated, 1);
    step(&mut policy, &mut mock, 2);
    step(&mut policy, &mut mock, 3);

    // Assert:
    assert_eq!(mock.host(Slot::Usb), &[PRESS, PRESS]);
}

#[test]
fn a_late_acceptance_from_an_old_session_does_not_mark_the_new_session_as_sent() {
    // Assemble:
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.usb(UsbLink::Enumerated, 1);
    policy.observe(PRESS);
    mock.set_now(0);
    let planned = policy.poll(&mock.snapshot()).send().unwrap();

    // Act: the USB session changes before the transport reports that it accepted the send.
    mock.usb(UsbLink::Enumerated, 2);
    mock.set_now(1);
    policy.poll(&mock.snapshot());
    policy.accepted(planned);
    mock.set_now(2);
    let next = policy.poll(&mock.snapshot());

    // Assert:
    assert_eq!(
        next.send(),
        Some(Action::SendReport {
            target: Target::Usb,
            epoch: Epoch::new(2),
            report: PRESS,
        })
    );
}

#[test]
fn bonded_reconnect_can_encrypt_within_the_authentication_timeout() {
    // Assemble:
    let mut policy = Policy::new(PolicyConfig {
        auth_timeout: 50,
        ..PolicyConfig::default()
    });
    let mut mock = Mock::new();
    mock.ble(BleLink::ConnectedUnauthenticated, 1);

    // Act: a bonded host connects and encrypts before the timeout.
    let early = step(&mut policy, &mut mock, 0);
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    let ready = step(&mut policy, &mut mock, 20);

    // Assert:
    assert!(!early.contains(Action::DisconnectUnauthenticated));
    assert_eq!(sends(&ready), &[(Target::Ble(profile(0)), PRESS)]);
}

#[test]
fn batched_intents_do_not_overflow_actions_during_handoff() {
    // Assemble: begin leaving a busy BLE host for another profile.
    let mut policy = Policy::default();
    let mut mock = Mock::new();
    mock.ble(
        BleLink::Authenticated {
            profile: profile(0),
        },
        1,
    );
    policy.observe(PRESS);
    step(&mut policy, &mut mock, 0);
    mock.links().ble.busy = true;
    policy.intend(
        Intent::SetPreference(OutputPreference::Pinned(Target::Ble(profile(1)))),
        Ticks(1),
    );
    step(&mut policy, &mut mock, 1);

    // Act: USB returns at the handoff timeout, with queued control requests.
    mock.usb(UsbLink::Enumerated, 1);
    policy.intend(Intent::SetPreference(OutputPreference::Auto), Ticks(81));
    for i in 0..BleProfile::COUNT {
        policy.intend(Intent::ClearBond(profile(i as u8)), Ticks(81));
    }
    policy.intend(
        Intent::OpenPairing {
            profile: profile(1),
        },
        Ticks(81),
    );
    let actions = step(&mut policy, &mut mock, 81);

    // Assert: all queued bond clears and the report survive the poll.
    for i in 0..BleProfile::COUNT {
        assert!(actions.contains(Action::ClearBond(profile(i as u8))));
    }
    assert_eq!(sends(&actions), &[(Target::Usb, PRESS)]);
}
