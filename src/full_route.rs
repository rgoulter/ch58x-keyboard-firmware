//! Keyboard-report routing between the existing, separately epoch-tagged transports.
use super::route::{Route, State};
pub type Report = [u8; 8];
const NEUTRAL: Report = [0; 8];
const CAPACITY: usize = 16;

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

#[derive(Default)]
pub struct Router {
    active: Option<(Route, u32)>,
    epochs: [u32; 2],
    sent: [Report; 2],
    needs_sync: [bool; 2],
    latest: Report,
    queue: [Report; CAPACITY],
    len: usize,
    handoff_since: Option<u32>,
}

fn index(route: Route) -> usize {
    match route {
        Route::Usb => 0,
        Route::Ble => 1,
    }
}

impl Router {
    #[cfg(feature = "dual-mode-wabble60-passkey")]
    pub fn suppress(&mut self) {
        self.latest = NEUTRAL;
        self.queue[0] = NEUTRAL;
        self.len = 1;
    }

    pub fn observe(&mut self, report: Report) {
        if report == self.latest {
            return;
        }
        self.latest = report;
        if self.active.is_some() {
            // A blocked transport cannot justify stalling keymap time. If the
            // finite edge queue fills, converge on the latest state.
            if self.len == CAPACITY {
                self.len = 0;
            }
            self.queue[self.len] = report;
            self.len += 1;
        }
    }

    pub fn poll(&mut self, now: u32, paths: [State; 2]) -> Option<Action> {
        for (i, path) in paths.iter().enumerate() {
            if self.epochs[i] != path.epoch {
                self.epochs[i] = path.epoch;
                self.sent[i] = NEUTRAL;
                self.needs_sync[i] = false;
            }
        }
        let target = if paths[0].ready {
            Some((Route::Usb, paths[0].epoch))
        } else if paths[1].ready {
            Some((Route::Ble, paths[1].epoch))
        } else {
            None
        };
        if target != self.active {
            let mut cancel = None;
            if let Some((old, epoch)) = self.active {
                let path = paths[index(old)];
                let since = *self.handoff_since.get_or_insert(now);
                if path.epoch == epoch && path.ready && now.wrapping_sub(since) < 80 {
                    if path.busy {
                        return None;
                    }
                    if self.sent[index(old)] != NEUTRAL {
                        return Some(Action::Send(Send {
                            route: old,
                            epoch,
                            report: NEUTRAL,
                        }));
                    }
                }
                if old == Route::Usb && path.epoch == epoch && path.busy {
                    self.needs_sync[index(old)] = true;
                    cancel = Some(epoch);
                }
            }
            self.active = target;
            self.handoff_since = None;
            self.len = 0;
            if let Some((route, _)) = target {
                // Do not migrate old host's queued strokes to new host.
                self.queue[0] = self.latest;
                self.len = 1;
                if self.sent[index(route)] == self.latest && !self.needs_sync[index(route)] {
                    self.len = 0;
                }
            }
            if let Some(epoch) = cancel {
                return Some(Action::CancelUsb(epoch));
            }
        } else if self.handoff_since.take().is_some() {
            self.queue[0] = self.latest;
            self.len = 1;
        }
        let (route, epoch) = self.active?;
        let i = index(route);
        if paths[i].busy {
            return None;
        }
        while self.len != 0 && self.queue[0] == self.sent[i] && !self.needs_sync[i] {
            self.pop();
        }
        if self.len == 0 {
            return None;
        }
        Some(Action::Send(Send {
            route,
            epoch,
            report: self.queue[0],
        }))
    }

    pub fn accepted(&mut self, sender: Send) {
        if self.active != Some((sender.route, sender.epoch)) {
            return;
        }
        self.sent[index(sender.route)] = sender.report;
        self.needs_sync[index(sender.route)] = false;
        if self.handoff_since.is_none() && self.len != 0 && self.queue[0] == sender.report {
            self.pop();
        }
    }

    fn pop(&mut self) {
        self.queue.copy_within(1..self.len, 0);
        self.len -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let busy = [State { busy: true, ..ready(1) }, State::default()];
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
