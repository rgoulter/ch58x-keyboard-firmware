//! Adapter from the existing USB/BLE drivers to the transport policy.
use super::route::{Route, State};
use super::transport_policy::{
    self as policy, BleLink, BleProfile, Epoch, Intent, Link, Links, Policy, Snapshot,
    SuspendPolicy, Target, Ticks, UsbLink,
};

pub type Report = [u8; 8];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Send {
    pub route: Route,
    pub epoch: u32,
    pub report: Report,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Send(Send),
    CancelUsb(u32),
}

pub struct Router(Policy);

impl Default for Router {
    fn default() -> Self {
        let mut policy = Policy::default();
        // WABBLE-60 has no VBUS observation in this driver. Preserve the
        // tested fallback on USB suspension/unplug. Do not claim sleep and
        // unplug can be distinguished until a board-specific signal exists.
        policy.intend(Intent::SetSuspendPolicy(SuspendPolicy::Fallback), Ticks(0));
        Self(policy)
    }
}

fn profile() -> BleProfile {
    BleProfile::from_index(0).unwrap()
}

impl Router {
    #[cfg(feature = "dual-mode-wabble60-passkey")]
    pub fn suppress(&mut self) {
        self.0.suppress();
    }

    pub fn observe(&mut self, report: Report) {
        self.0.observe(report);
    }

    pub fn poll(&mut self, now: u32, paths: [State; 2]) -> Option<Action> {
        let [usb, ble] = paths;
        let snapshot = Snapshot {
            now: Ticks(now),
            links: Links {
                usb: Link {
                    state: if usb.ready {
                        UsbLink::Enumerated
                    } else {
                        UsbLink::Disconnected
                    },
                    epoch: Epoch::new(usb.epoch),
                    busy: usb.busy,
                },
                ble: Link {
                    state: if ble.ready {
                        BleLink::Authenticated { profile: profile() }
                    } else {
                        BleLink::Idle
                    },
                    epoch: Epoch::new(ble.epoch),
                    busy: ble.busy,
                },
                ..Links::default()
            },
        };
        // Single existing BLE profile; dongle and explicit pairing/control
        // actions are not wired on this board. Keep the established passkey,
        // advertising and reconnect paths in the BLE driver.
        match self.0.poll_reports(&snapshot)? {
            policy::Action::SendReport {
                target,
                epoch,
                report,
            } => {
                let route = match target {
                    Target::Usb => Route::Usb,
                    Target::Ble(_) => Route::Ble,
                    Target::Dongle => unreachable!("no dongle link"),
                };
                Some(Action::Send(Send {
                    route,
                    epoch: epoch.get(),
                    report,
                }))
            }
            policy::Action::CancelUsb(epoch) => Some(Action::CancelUsb(epoch.get())),
            _ => unreachable!("report routing cannot emit control actions"),
        }
    }

    pub fn accepted(&mut self, send: Send) {
        self.0.accepted(policy::Action::SendReport {
            target: match send.route {
                Route::Usb => Target::Usb,
                Route::Ble => Target::Ble(profile()),
            },
            epoch: Epoch::new(send.epoch),
            report: send.report,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NEUTRAL: Report = [0; 8];
    const PRESS: Report = [2, 0, 4, 5, 0, 0, 0, 0];
    fn ready(epoch: u32) -> State {
        State {
            ready: true,
            busy: false,
            epoch,
        }
    }
    fn accept(r: &mut Router, event: Option<Action>, expected: Report, route: Route) {
        let Some(Action::Send(s)) = event else {
            panic!("expected send")
        };
        assert_eq!(s.route, route);
        assert_eq!(s.report, expected);
        r.accepted(s);
    }
    #[cfg(feature = "dual-mode-wabble60-passkey")]
    #[test]
    fn suppress_discards_pending_edges_and_releases_old_report() {
        let mut r = Router::default();
        let path = [ready(1), State::default()];
        r.observe(PRESS);
        let event = r.poll(0, path);
        accept(&mut r, event, PRESS, Route::Usb);
        r.observe([0, 0, 6, 0, 0, 0, 0, 0]);
        r.suppress();
        let event = r.poll(1, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
        assert_eq!(r.poll(2, path), None);
    }
    #[test]
    fn busy_usb_preserves_press_and_release() {
        let mut r = Router::default();
        let path = [ready(1), State::default()];
        assert_eq!(r.poll(0, path), None);
        r.observe(PRESS);
        let busy = [
            State {
                busy: true,
                ..ready(1)
            },
            State::default(),
        ];
        assert_eq!(r.poll(1, busy), None);
        r.observe(NEUTRAL);
        let event = r.poll(2, path);
        accept(&mut r, event, PRESS, Route::Usb);
        let event = r.poll(3, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
    }
    #[test]
    fn usb_reclaim_drains_ble_before_current_state() {
        let mut r = Router::default();
        r.observe(PRESS);
        let event = r.poll(1, [State::default(), ready(1)]);
        accept(&mut r, event, PRESS, Route::Ble);
        let event = r.poll(2, [ready(1), ready(1)]);
        accept(&mut r, event, NEUTRAL, Route::Ble);
        let event = r.poll(3, [ready(1), ready(1)]);
        accept(&mut r, event, PRESS, Route::Usb);
    }
    #[test]
    fn canceled_usb_transfer_requires_resync_even_if_neutral() {
        let mut r = Router::default();
        let path = [ready(1), ready(1)];
        r.observe(PRESS);
        let event = r.poll(0, path);
        accept(&mut r, event, PRESS, Route::Usb);
        r.observe(NEUTRAL);
        let event = r.poll(1, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
        let event = r.poll(
            2,
            [
                State {
                    busy: true,
                    ready: false,
                    epoch: 1,
                },
                ready(1),
            ],
        );
        assert_eq!(event, Some(Action::CancelUsb(1)));
        let event = r.poll(3, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
    }

    #[test]
    fn session_change_resynchronises_current_state() {
        let mut r = Router::default();
        r.observe(PRESS);
        let event = r.poll(1, [ready(1), State::default()]);
        accept(&mut r, event, PRESS, Route::Usb);
        let event = r.poll(2, [ready(2), State::default()]);
        accept(&mut r, event, PRESS, Route::Usb);
    }
}
