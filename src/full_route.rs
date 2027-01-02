//! Adapter from the existing USB/BLE drivers to the transport policy.

use super::route::{Route, State};
use super::transport_policy::{
    self as policy, BleLink, BleProfile, Epoch, Intent, Link, Links, Policy, Snapshot, SuspendPolicy, Target, Ticks,
    UsbLink,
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
    pub fn mouse() -> Self {
        let mut router = Self::default();

        // Mouse buttons are persistent; X, Y, wheel, and pan are relative.
        router.0.set_relative_bytes(0b0001_1110);

        router
    }

    pub fn active_route(&self) -> Option<Route> {
        match self.0.active()? {
            Target::Usb => Some(Route::Usb),
            Target::Ble(_) => Some(Route::Ble),
            Target::Dongle => None,
        }
    }

    pub fn mark_usb_unsynced(&mut self) {
        self.0.mark_usb_unsynced();
    }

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
            policy::Action::SendReport { target, epoch, report } => {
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

    #[test]
    fn suppress_discards_pending_edges_and_releases_old_report() {
        // assemble: USB has received a held-key report, with another report pending.
        let mut r = Router::default();
        let path = [ready(1), State::default()];
        r.observe(PRESS);
        let event = r.poll(0, path);
        accept(&mut r, event, PRESS, Route::Usb);
        r.observe([0, 0, 6, 0, 0, 0, 0, 0]);

        // act: suppress subsequent input.
        r.suppress();

        // assert: release the held keys and discard the pending report.
        let event = r.poll(1, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
        assert_eq!(r.poll(2, path), None);
    }

    #[test]
    fn busy_usb_preserves_press_and_release() {
        // assemble: USB is selected, but cannot accept a transfer.
        let mut r = Router::default();
        let path = [ready(1), State::default()];
        let busy = [State { busy: true, ..ready(1) }, State::default()];
        assert_eq!(r.poll(0, path), None);

        // act: press and release a key while the endpoint is busy.
        r.observe(PRESS);
        assert_eq!(r.poll(1, busy), None);
        r.observe(NEUTRAL);

        // assert: USB receives both edges once it can accept reports.
        let event = r.poll(2, path);
        accept(&mut r, event, PRESS, Route::Usb);

        let event = r.poll(3, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
    }

    #[test]
    fn usb_reclaim_drains_ble_before_current_state() {
        // assemble: BLE has received a held-key report.
        let mut r = Router::default();
        r.observe(PRESS);
        let event = r.poll(1, [State::default(), ready(1)]);
        accept(&mut r, event, PRESS, Route::Ble);

        // act: USB becomes ready.
        let event = r.poll(2, [ready(1), ready(1)]);

        // assert: BLE receives the release before USB receives held keys.
        accept(&mut r, event, NEUTRAL, Route::Ble);

        let event = r.poll(3, [ready(1), ready(1)]);
        accept(&mut r, event, PRESS, Route::Usb);
    }

    #[test]
    fn canceled_usb_transfer_requires_resync_even_if_neutral() {
        // assemble: USB has received a press followed by a release.
        let mut r = Router::default();
        let path = [ready(1), ready(1)];
        r.observe(PRESS);
        let event = r.poll(0, path);
        accept(&mut r, event, PRESS, Route::Usb);

        r.observe(NEUTRAL);
        let event = r.poll(1, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);

        // act: USB becomes unavailable with a transfer pending.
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

        // assert: cancel that transfer and resynchronise USB when ready again.
        assert_eq!(event, Some(Action::CancelUsb(1)));

        let event = r.poll(3, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
    }

    #[test]
    fn session_change_resynchronises_current_state() {
        // assemble: a USB session has received the current held keys.
        let mut r = Router::default();
        r.observe(PRESS);
        let event = r.poll(1, [ready(1), State::default()]);
        accept(&mut r, event, PRESS, Route::Usb);

        // act: the USB session changes.
        let event = r.poll(2, [ready(2), State::default()]);

        // assert: the new session receives the current keys.
        accept(&mut r, event, PRESS, Route::Usb);
    }

    #[test]
    fn repeated_relative_mouse_movement_survives_backpressure() {
        // assemble: USB is selected, with a busy endpoint.
        let mut r = Router::mouse();
        let path = [ready(1), State::default()];
        let busy = [State { busy: true, ..ready(1) }, State::default()];
        let motion = [0, 2, 0, 0xff, 3, 0, 0, 0];
        assert_eq!(r.poll(0, path), None);

        // act: observe identical relative movements while USB is busy.
        r.observe(motion);
        assert_eq!(r.poll(1, busy), None);
        r.observe(motion);
        r.observe(NEUTRAL);

        // assert: deliver both movements without an unnecessary neutral report.
        let event = r.poll(2, path);
        accept(&mut r, event, motion, Route::Usb);

        let event = r.poll(3, path);
        accept(&mut r, event, motion, Route::Usb);
        assert_eq!(r.poll(4, path), None);
    }

    #[test]
    fn mouse_handoff_releases_buttons_without_replaying_relative_motion() {
        // assemble: BLE receives a held button and relative movement.
        let mut r = Router::mouse();
        let ble = [State::default(), ready(1)];
        let both = [ready(1), ready(1)];
        let motion = [1, 2, 0, 0, 0, 0, 0, 0];
        let buttons = [1, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(r.poll(0, ble), None);
        r.observe(motion);
        let event = r.poll(1, ble);
        accept(&mut r, event, motion, Route::Ble);

        // act: observe movement as USB becomes ready.
        r.observe(motion);
        let release = r.poll(2, both);

        // assert: release BLE and deliver only the held button to USB.
        accept(&mut r, release, NEUTRAL, Route::Ble);

        let handoff = r.poll(3, both);
        accept(&mut r, handoff, buttons, Route::Usb);
        assert_eq!(r.poll(4, both), None);
    }

    #[test]
    fn busy_transport_preserves_short_mouse_button_tap() {
        // assemble: BLE is selected, with a busy link.
        let mut r = Router::mouse();
        let path = [State::default(), ready(1)];
        let busy = [State::default(), State { busy: true, ..ready(1) }];
        let button = [1, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(r.poll(0, path), None);

        // act: tap a mouse button while BLE is busy.
        r.observe(button);
        assert_eq!(r.poll(1, busy), None);
        r.observe(NEUTRAL);

        // assert: deliver both button edges when BLE is ready.
        let event = r.poll(2, path);
        accept(&mut r, event, button, Route::Ble);

        let event = r.poll(3, path);
        accept(&mut r, event, NEUTRAL, Route::Ble);
    }

    #[test]
    fn busy_transport_preserves_consumer_tap_and_release() {
        // assemble: USB is selected, with a busy endpoint.
        let mut r = Router::default();
        let path = [ready(1), State::default()];
        let busy = [State { busy: true, ..ready(1) }, State::default()];
        let volume_up = [0xe9, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(r.poll(0, path), None);

        // act: tap volume up while USB is busy.
        r.observe(volume_up);
        assert_eq!(r.poll(1, busy), None);
        r.observe(NEUTRAL);

        // assert: deliver both consumer report edges when USB is ready.
        let event = r.poll(2, path);
        accept(&mut r, event, volume_up, Route::Usb);

        let event = r.poll(3, path);
        accept(&mut r, event, NEUTRAL, Route::Usb);
    }
}
