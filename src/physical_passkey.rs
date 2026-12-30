//! Physical passkey entry, independent of keymap layers and HID transport.
#[derive(Clone, Copy)]
pub struct Response {
    pub handle: u16,
    pub status: u8,
    pub value: u32,
}

pub enum InputAction {
    Key { index: u16, pressed: bool },
    Response(Response),
    Suppress,
}

#[derive(Clone, Copy)]
pub enum Signal {
    Request { handle: u16, accepts_input: bool },
    Finish(u16),
}

const TIMEOUT: u32 = 32_000; // 20 s, TMOS ticks of 625 µs.
const WAIT_COMPLETE: u32 = 48_000;
const FAILED: u8 = 1;

#[derive(Default)]
enum Mode {
    #[default]
    Normal,
    Entry {
        handle: u16,
        started: u32,
        armed: bool,
        digits: u8,
        value: u32,
    },
    Waiting {
        handle: u16,
        started: u32,
    },
    Drain,
}

#[derive(Default)]
pub struct Gate {
    mode: Mode,
}

impl Gate {
    pub fn suppresses_input(&self) -> bool {
        !matches!(self.mode, Mode::Normal)
    }

    pub fn signal(&mut self, signal: Signal, now: u32) -> Option<Response> {
        match signal {
            Signal::Request {
                handle,
                accepts_input: true,
            } => {
                self.mode = Mode::Entry {
                    handle,
                    started: now,
                    armed: false,
                    digits: 0,
                    value: 0,
                };
            }
            Signal::Request {
                handle,
                accepts_input: false,
            } => {
                self.mode = Mode::Drain;
                return Some(Response {
                    handle,
                    status: FAILED,
                    value: 0,
                });
            }
            Signal::Finish(handle) => {
                if matches!(self.mode, Mode::Entry { handle: h, .. } | Mode::Waiting { handle: h, .. } if h == handle) {
                    self.mode = Mode::Drain;
                }
            }
        }
        None
    }

    pub fn scan(&mut self, now: u32, all_released: bool) -> Option<Response> {
        match &mut self.mode {
            Mode::Entry {
                handle, started, armed, ..
            } => {
                if now.wrapping_sub(*started) >= TIMEOUT {
                    let handle = *handle;
                    self.mode = Mode::Drain;
                    return Some(Response {
                        handle,
                        status: FAILED,
                        value: 0,
                    });
                }
                *armed |= all_released;
            }
            Mode::Waiting { started, .. } if now.wrapping_sub(*started) >= WAIT_COMPLETE => self.mode = Mode::Drain,
            Mode::Drain if all_released => self.mode = Mode::Normal,
            _ => {}
        }
        None
    }

    pub fn input(&mut self, index: u16, pressed: bool, now: u32) -> InputAction {
        if !self.suppresses_input() {
            return InputAction::Key { index, pressed };
        }
        if pressed {
            if let Some(response) = self.press(index, now) {
                return InputAction::Response(response);
            }
        }
        InputAction::Suppress
    }

    pub fn press(&mut self, index: u16, now: u32) -> Option<Response> {
        let Mode::Entry {
            handle,
            armed: true,
            digits,
            value,
            ..
        } = &mut self.mode
        else {
            return None;
        };
        use crate::matrix::{BACKSPACE, DIGITS, ENTER, ESCAPE};
        let digit = DIGITS.iter().position(|&key| key == index);
        let action = match digit {
            Some(digit) if *digits < 6 => {
                *value = *value * 10 + digit as u32;
                *digits += 1;
                None
            }
            _ if BACKSPACE == Some(index) && *digits != 0 => {
                *digits -= 1;
                *value /= 10;
                None
            }
            _ if ESCAPE == Some(index) => Some((FAILED, 0)),
            _ if index == ENTER && *digits == 6 => Some((0, *value)),
            _ => None,
        };
        let (status, value) = action?;
        let handle = *handle;
        self.mode = if status == 0 {
            Mode::Waiting { handle, started: now }
        } else {
            Mode::Drain
        };
        Some(Response { handle, status, value })
    }
}

// Only callbacks write this mailbox; only the foreground reads it.
#[cfg(not(test))]
mod callback {
    use core::cell::Cell;

    use super::Signal;
    static SIGNAL: critical_section::Mutex<Cell<Option<Signal>>> = critical_section::Mutex::new(Cell::new(None));
    pub fn put(signal: Signal) {
        critical_section::with(|cs| SIGNAL.borrow(cs).set(Some(signal)));
    }
    pub fn take() -> Option<Signal> {
        critical_section::with(|cs| SIGNAL.borrow(cs).take())
    }
}
#[cfg(not(test))]
pub use callback::{put, take};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{BACKSPACE, DIGITS, ENTER, ESCAPE};
    fn entry(g: &mut Gate) {
        assert!(g
            .signal(
                Signal::Request {
                    handle: 7,
                    accepts_input: true
                },
                0
            )
            .is_none());
        assert!(g.suppresses_input());
        assert!(g.press(DIGITS[1], 1).is_none(), "held keys at entry must be ignored");
        g.scan(2, true);
    }
    #[test]
    fn input_filter_suppresses_every_pairing_edge_then_resumes() {
        let mut g = Gate::default();
        assert!(matches!(
            g.input(DIGITS[0], true, 0),
            InputAction::Key {
                index,
                pressed: true
            } if index == DIGITS[0]
        ));
        entry(&mut g);
        for index in DIGITS[..6].iter().copied() {
            assert!(matches!(g.input(index, true, 3), InputAction::Suppress));
            assert!(matches!(g.input(index, false, 4), InputAction::Suppress));
        }
        assert!(matches!(
            g.input(ENTER, true, 5),
            InputAction::Response(Response {
                handle: 7,
                status: 0,
                value: 12_345
            })
        ));
        g.signal(Signal::Finish(7), 6);
        assert!(matches!(g.input(ENTER, false, 7), InputAction::Suppress));
        g.scan(8, false);
        assert!(matches!(g.input(DIGITS[0], true, 9), InputAction::Suppress));
        g.scan(10, true);
        assert!(matches!(
            g.input(DIGITS[0], true, 11),
            InputAction::Key {
                index,
                pressed: true
            } if index == DIGITS[0]
        ));
        assert!(matches!(
            g.input(DIGITS[0], false, 12),
            InputAction::Key {
                index,
                pressed: false
            } if index == DIGITS[0]
        ));
    }

    #[test]
    fn synthetic_leading_zero_correction_and_single_response() {
        let mut g = Gate::default();
        entry(&mut g);
        for i in DIGITS[..5].iter().copied() {
            assert!(g.press(i, 3).is_none());
        }
        if let Some(backspace) = BACKSPACE {
            assert!(g.press(DIGITS[6], 3).is_none());
            assert!(g.press(backspace, 3).is_none());
        }
        assert!(g.press(DIGITS[5], 3).is_none());
        let r = g.press(ENTER, 4).unwrap();
        assert_eq!((r.handle, r.status, r.value), (7, 0, 12_345));
        assert!(g.press(ENTER, 5).is_none());
        assert!(g.suppresses_input());
        g.signal(Signal::Finish(8), 6);
        assert!(g.suppresses_input());
        g.signal(Signal::Finish(7), 7);
        g.scan(8, false);
        assert!(g.suppresses_input());
        g.scan(9, true);
        assert!(!g.suppresses_input());
    }
    #[test]
    fn cancel_and_timeout_never_repeat_or_leak_held_keys() {
        let mut g = Gate::default();
        entry(&mut g);
        if let Some(escape) = ESCAPE {
            let r = g.press(escape, 3).unwrap();
            assert_eq!((r.handle, r.status), (7, FAILED));
            assert!(g.press(escape, 4).is_none());
            g.scan(5, false);
            assert!(g.suppresses_input());
            g.scan(6, true);
            assert!(!g.suppresses_input());
            entry(&mut g);
        }
        assert_eq!(g.scan(TIMEOUT, false).unwrap().status, FAILED);
        assert!(g.scan(TIMEOUT + 1, false).is_none());
    }
    #[test]
    fn enter_requires_six_digits_and_completion_timeout_drains() {
        let mut g = Gate::default();
        entry(&mut g);
        assert!(g.press(ENTER, 3).is_none());
        for _ in 0..6 {
            g.press(DIGITS[1], 3);
        }
        assert!(g.press(ENTER, 4).is_some());
        assert!(g.scan(4 + WAIT_COMPLETE, false).is_none());
        assert!(g.suppresses_input());
        g.scan(5 + WAIT_COMPLETE, true);
        assert!(!g.suppresses_input());
    }
}
