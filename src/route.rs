//! Pure one-key transport arbiter. Transport readiness is not endpoint capacity.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Usb,
    Ble,
}

impl Route {
    fn index(self) -> usize {
        if self == Self::Usb {
            0
        } else {
            1
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub ready: bool,
    pub epoch: u32,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Report {
    Press,
    Release,
}

impl Report {
    pub fn bytes(self) -> [u8; 8] {
        let mut data = [0; 8];
        if self == Self::Press {
            data[2] = 0x04;
        }
        data
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Send {
    pub route: Route,
    pub epoch: u32,
    pub report: Report,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Send(Send),
    CancelUsb { epoch: u32 },
}

#[derive(Default)]
pub struct Router {
    active: Option<(Route, u32)>,
    epochs: [u32; 2],
    down: [bool; 2],
    handoff_since: Option<u32>,
    draining: bool,
    pressed: bool,
    pending_press: bool,
    pending_release: bool,
}

impl Router {
    // TMOS ticks are 625 µs: 80 ticks = 50 ms.
    const HANDOFF_TICKS: u32 = 80;

    fn switch_to(&mut self, target: Option<(Route, u32)>, pressed: bool) {
        self.active = target;
        self.pending_press = pressed;
        self.pending_release = false;
        self.handoff_since = None;
        self.draining = false;
    }

    pub fn poll(&mut self, now: u32, pressed: bool, paths: [State; 2]) -> Option<Action> {
        for (i, path) in paths.iter().enumerate() {
            if self.epochs[i] != path.epoch {
                self.epochs[i] = path.epoch;
                self.down[i] = false;
            }
        }
        if pressed != self.pressed {
            self.pressed = pressed;
            if pressed {
                self.pending_press = true;
            } else if self.active.is_some_and(|(r, _)| self.down[r.index()]) {
                self.pending_release = true;
            }
        }
        let target = if paths[0].ready {
            Some((Route::Usb, paths[0].epoch))
        } else if paths[1].ready {
            Some((Route::Ble, paths[1].epoch))
        } else {
            None
        };

        if self.active != target {
            if let Some((old, old_epoch)) = self.active {
                let i = old.index();
                let path = paths[i];
                let same_session = path.epoch == old_epoch;
                let since = *self.handoff_since.get_or_insert(now);
                if same_session && path.ready && now.wrapping_sub(since) < Self::HANDOFF_TICKS {
                    if self.down[i] && !self.draining {
                        return if path.busy {
                            None
                        } else {
                            Some(Action::Send(Send {
                                route: old,
                                epoch: old_epoch,
                                report: Report::Release,
                            }))
                        };
                    }
                    if self.draining && path.busy {
                        return None;
                    }
                }
                let cancel_usb = old == Route::Usb && same_session && path.busy;
                if cancel_usb && self.draining {
                    // A USB neutral report only counts once its IN transaction finished.
                    self.down[i] = true;
                }
                self.switch_to(target, pressed);
                if cancel_usb {
                    return Some(Action::CancelUsb { epoch: old_epoch });
                }
            } else {
                self.switch_to(target, pressed);
            }
        } else if self.handoff_since.take().is_some() {
            // Target recovered mid-handoff. Reconcile the last accepted release.
            self.draining = false;
            self.pending_press |= pressed && self.active.is_some_and(|(r, _)| !self.down[r.index()]);
        }

        let (route, epoch) = self.active?;
        let i = route.index();
        if paths[i].busy {
            return None;
        }
        let report = if self.down[i] && (self.pending_release || self.pending_press || !pressed) {
            Report::Release
        } else if self.pending_press && !self.down[i] {
            Report::Press
        } else {
            return None;
        };
        Some(Action::Send(Send { route, epoch, report }))
    }

    pub fn accepted(&mut self, send: Send) {
        if self.active != Some((send.route, send.epoch)) {
            return;
        }
        let i = send.route.index();
        if send.report == Report::Press {
            self.down[i] = true;
            self.pending_press = false;
            self.pending_release = !self.pressed;
        } else {
            self.down[i] = false;
            self.pending_release = false;
            self.draining = self.handoff_since.is_some() && send.route == Route::Usb;
        }
    }
}

#[derive(Default)]
pub struct Debounce {
    level: bool,
    raw: bool,
    since: u32,
}
impl Debounce {
    pub fn sample(&mut self, now: u32, raw: bool) -> bool {
        if raw != self.raw {
            self.raw = raw;
            self.since = now;
        } else if now.wrapping_sub(self.since) >= 16 {
            self.level = raw;
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(epoch: u32) -> State {
        State {
            ready: true,
            epoch,
            busy: false,
        }
    }
    fn send(a: Option<Action>, route: Route, report: Report) -> Send {
        let Some(Action::Send(s)) = a else {
            panic!("expected report, got {a:?}")
        };
        assert_eq!((s.route, s.report), (route, report));
        s
    }

    #[test]
    fn usb_wins_and_busy_press_release_do_not_mirror() {
        let mut r = Router::default();
        let mut p = [ready(1), ready(1)];
        r.poll(0, false, p);
        p[0].busy = true;
        assert_eq!(r.poll(1, true, p), None);
        assert_eq!(r.poll(2, false, p), None);
        p[0].busy = false;
        let pressed = send(r.poll(3, false, p), Route::Usb, Report::Press);
        assert_eq!(r.poll(4, false, p), Some(Action::Send(pressed)));
        r.accepted(pressed);
        let released = send(r.poll(5, false, p), Route::Usb, Report::Release);
        r.accepted(released);
        assert_eq!(r.poll(6, false, p), None);
    }

    #[test]
    fn debounced_taps_follow_usb_ble_usb_without_mirroring() {
        let mut router = Router::default();
        let mut input = Debounce::default();
        let ble = ready(1);
        for (base, usb, route) in [
            (0, ready(1), Route::Usb),
            (100, State::default(), Route::Ble),
            (200, ready(2), Route::Usb),
        ] {
            let paths = [usb, ble];
            assert_eq!(router.poll(base, input.sample(base, false), paths), None);
            assert_eq!(router.poll(base + 2, input.sample(base + 2, true), paths), None);
            let press = send(
                router.poll(base + 18, input.sample(base + 18, true), paths),
                route,
                Report::Press,
            );
            router.accepted(press);
            assert_eq!(router.poll(base + 20, input.sample(base + 20, false), paths), None);
            let release = send(
                router.poll(base + 36, input.sample(base + 36, false), paths),
                route,
                Report::Release,
            );
            router.accepted(release);
            assert_eq!(router.poll(base + 38, input.sample(base + 38, false), paths), None);
        }
    }

    #[test]
    fn handoff_releases_ble_before_resyncing_held_key_on_usb() {
        let mut r = Router::default();
        let off = State::default();
        let down = send(r.poll(0, true, [off, ready(1)]), Route::Ble, Report::Press);
        r.accepted(down);
        let neutral = send(r.poll(1, true, [ready(1), ready(1)]), Route::Ble, Report::Release);
        assert_eq!(r.poll(2, true, [ready(1), ready(1)]), Some(Action::Send(neutral)));
        r.accepted(neutral);
        let wired = send(r.poll(3, true, [ready(1), ready(1)]), Route::Usb, Report::Press);
        r.accepted(wired);
        assert_eq!(r.poll(4, true, [ready(1), ready(1)]), None);
    }

    #[test]
    fn suspended_usb_is_cancelled_then_released_before_reuse_and_stale_ignored() {
        let mut r = Router::default();
        let wired = send(r.poll(0, true, [ready(1), ready(1)]), Route::Usb, Report::Press);
        r.accepted(wired);
        let suspended = State {
            ready: false,
            epoch: 1,
            busy: true,
        };
        assert_eq!(
            r.poll(1, true, [suspended, ready(1)]),
            Some(Action::CancelUsb { epoch: 1 })
        );
        let rf = send(
            r.poll(
                2,
                true,
                [
                    State {
                        busy: false,
                        ..suspended
                    },
                    ready(1),
                ],
            ),
            Route::Ble,
            Report::Press,
        );
        r.accepted(rf);
        r.accepted(wired);
        let rf_up = send(r.poll(3, true, [ready(1), ready(1)]), Route::Ble, Report::Release);
        r.accepted(rf_up);
        let usb_up = send(r.poll(4, true, [ready(1), ready(1)]), Route::Usb, Report::Release);
        r.accepted(usb_up);
        let usb_down = send(r.poll(5, true, [ready(1), ready(1)]), Route::Usb, Report::Press);
        r.accepted(usb_down);
        assert_eq!(r.poll(6, true, [ready(1), ready(1)]), None);
    }

    #[test]
    fn no_wait_forever_for_an_old_busy_ble_route() {
        let mut r = Router::default();
        let rf = send(r.poll(0, true, [State::default(), ready(1)]), Route::Ble, Report::Press);
        r.accepted(rf);
        let p = [ready(1), State { busy: true, ..ready(1) }];
        assert_eq!(r.poll(1, true, p), None);
        assert_eq!(r.poll(80, true, p), None);
        send(r.poll(81, true, p), Route::Usb, Report::Press);
    }

    #[test]
    fn usb_reset_drops_old_session_state_and_late_ack() {
        let mut r = Router::default();
        let pending = send(r.poll(0, true, [ready(1), ready(1)]), Route::Usb, Report::Press);
        let p = [
            State {
                ready: false,
                epoch: 2,
                busy: false,
            },
            ready(1),
        ];
        let fallback = send(r.poll(1, true, p), Route::Ble, Report::Press);
        r.accepted(pending);
        r.accepted(fallback);
        let p = [ready(2), ready(1)];
        let neutral = send(r.poll(2, true, p), Route::Ble, Report::Release);
        r.accepted(neutral);
        send(r.poll(3, true, p), Route::Usb, Report::Press);
    }
}
