//! Delivering HID reports to one target at a time, and handing off between targets.

use crate::transport_policy::link::{Epoch, Links, Slot, Target, Ticks};
use crate::transport_policy::{Action, Report, NEUTRAL};

const CAPACITY: usize = 16;

/// What the policy has decided about a target for routing purposes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    /// Can be selected and can accept reports.
    Ready,
    /// Stays selected so reports do not move elsewhere, but cannot accept reports.
    Held,
    /// Cannot be selected.
    Absent,
}

/// Routes reports to the selected target and releases keys on the target being left.
///
/// This follows the full-report router in the firmware:
/// it queues report edges, sends one report at a time,
/// and waits a bounded time for the outgoing transport to accept a neutral report.
#[derive(Clone, Copy, Debug)]
pub struct Router {
    active: Option<(Target, Epoch)>,
    epochs: [Epoch; Slot::COUNT],
    sent: [Report; Slot::COUNT],
    needs_sync: [bool; Slot::COUNT],
    latest: Report,
    queue: [Report; CAPACITY],
    len: usize,
    handoff_since: Option<Ticks>,
    handoff_timeout: u32,
    relative_bytes: u8,
}

impl Router {
    pub const fn new(handoff_timeout: u32) -> Self {
        Self {
            active: None,
            epochs: [Epoch::new(0); Slot::COUNT],
            sent: [NEUTRAL; Slot::COUNT],
            needs_sync: [false; Slot::COUNT],
            latest: NEUTRAL,
            queue: [NEUTRAL; CAPACITY],
            len: 0,
            handoff_since: None,
            handoff_timeout,
            relative_bytes: 0,
        }
    }

    pub fn active(&self) -> Option<Target> {
        self.active.map(|(target, _)| target)
    }

    /// Selects payload bytes containing relative deltas rather than persistent state.
    pub fn set_relative_bytes(&mut self, mask: u8) {
        self.relative_bytes = mask;
    }

    fn persistent(&self, mut report: Report) -> Report {
        for (index, byte) in report.iter_mut().enumerate() {
            if self.relative_bytes & (1 << index) != 0 {
                *byte = 0;
            }
        }
        report
    }

    /// Records a report edge or relative movement.
    pub fn observe(&mut self, report: Report) {
        let persistent = self.persistent(report);
        if report == self.latest {
            return;
        }
        self.latest = persistent;
        if self.active.is_some() {
            // Queueing keeps a press and its release in order while a transport is busy.
            // When the queue is full, drop the older edges and keep only the latest report.
            if self.len == CAPACITY {
                self.len = 0;
            }
            self.queue[self.len] = report;
            self.len += 1;
        }
    }

    /// Discards pending keyboard edges and releases the current report.
    pub fn suppress(&mut self) {
        self.latest = NEUTRAL;
        self.keep_latest_only();
    }

    /// Makes the next send to `slot` repeat the current report,
    /// because the host's state is no longer known.
    pub fn require_sync(&mut self, slot: Slot) {
        self.needs_sync[slot.index()] = true;
        self.queue[0] = self.latest;
        self.len = 1;
    }

    /// Replaces the queued edges with the latest report.
    ///
    /// Used while the selected target cannot receive reports,
    /// so reports typed meanwhile are not replayed later.
    pub fn keep_latest_only(&mut self) {
        self.queue[0] = self.latest;
        self.len = 1;
    }

    /// Advances routing by one step and returns at most one transport action.
    ///
    /// `availability` says, for each target the policy might select, whether it is ready or held.
    /// `desired` is the target the policy wants, if any.
    pub fn poll(
        &mut self,
        now: Ticks,
        links: &Links,
        desired: Option<Target>,
        availability: impl Fn(Target) -> Availability,
    ) -> Option<Action> {
        for slot in Slot::ALL {
            let i = slot.index();
            if self.epochs[i] != links.epoch(slot) {
                self.epochs[i] = links.epoch(slot);
                self.sent[i] = NEUTRAL;
                self.needs_sync[i] = false;
            }
        }

        // The active session ended if its epoch changed.
        // Treat that as leaving, so the new session starts from the latest report.
        if let Some((target, epoch)) = self.active {
            if links.epoch(target.slot()) != epoch {
                self.active = None;
                self.handoff_since = None;
                self.restart_queue(desired);
            }
        }

        if self.active.map(|(target, _)| target) != desired {
            if let Some(action) = self.leave(now, links, desired, &availability) {
                return Some(action);
            }
        } else if self.handoff_since.take().is_some() {
            // The previous target became desired again before the handoff finished.
            self.restart_queue(self.active.map(|(target, _)| target));
        }

        let (target, epoch) = self.active?;
        let slot = target.slot();
        let i = slot.index();
        if availability(target) != Availability::Ready || links.busy(slot) {
            return None;
        }
        while self.len != 0 && self.queue[0] == self.sent[i] && !self.needs_sync[i] {
            self.pop();
        }
        if self.len == 0 {
            return None;
        }
        Some(Action::SendReport {
            target,
            epoch,
            report: self.queue[0],
        })
    }

    /// Tries to release the active target, then switches to `desired`.
    fn leave(
        &mut self,
        now: Ticks,
        links: &Links,
        desired: Option<Target>,
        availability: &impl Fn(Target) -> Availability,
    ) -> Option<Action> {
        let mut cancel = None;
        if let Some((old, epoch)) = self.active {
            let slot = old.slot();
            let i = slot.index();
            let same_session = links.epoch(slot) == epoch;
            let can_drain = same_session && availability(old) == Availability::Ready;
            let since = *self.handoff_since.get_or_insert(now);
            if can_drain && now.elapsed_since(since) < self.handoff_timeout {
                if links.busy(slot) {
                    return None;
                }
                if self.sent[i] != NEUTRAL {
                    return Some(Action::SendReport {
                        target: old,
                        epoch,
                        report: NEUTRAL,
                    });
                }
            }
            if old == Target::Usb && same_session && links.busy(slot) {
                // The pending transfer may still complete, so the host's state is unknown.
                self.needs_sync[i] = true;
                cancel = Some(epoch);
            } else if same_session && links.busy(slot) && self.sent[i] != NEUTRAL {
                // A wireless transfer that was still pending may land after the handoff.
                self.needs_sync[i] = true;
            }
        }

        self.active = desired.map(|target| (target, links.epoch(target.slot())));
        self.handoff_since = None;
        self.restart_queue(desired);
        cancel.map(Action::CancelUsb)
    }

    /// Drops queued edges from the previous target and queues the latest report for the new one.
    fn restart_queue(&mut self, desired: Option<Target>) {
        self.len = 0;
        let Some(target) = desired else {
            return;
        };
        if self.active.map(|(t, _)| t) != Some(target) {
            return;
        }
        // Do not migrate the previous host's queued strokes to the new host.
        self.queue[0] = self.latest;
        self.len = 1;
        let i = target.slot().index();
        if self.sent[i] == self.latest && !self.needs_sync[i] {
            self.len = 0;
        }
    }

    /// Records that the transport accepted `send`.
    pub fn accepted(&mut self, send: Action) {
        let Action::SendReport { target, epoch, report } = send else {
            return;
        };
        if self.active != Some((target, epoch)) {
            return;
        }
        let i = target.slot().index();
        self.sent[i] = self.persistent(report);
        self.needs_sync[i] = false;
        if self.handoff_since.is_none() && self.len != 0 && self.queue[0] == report {
            self.pop();
        }
    }

    fn pop(&mut self) {
        self.queue.copy_within(1..self.len, 0);
        self.len -= 1;
    }
}
