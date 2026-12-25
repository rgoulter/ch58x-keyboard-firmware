//! WABBLE-60 col-to-row scan, row-major physical keymap indices.

pub const KEYS: usize = 60;
pub const ROWS: usize = 8;
pub const COLS: usize = 8;

pub const fn key_index(col: usize, row: usize) -> Option<usize> {
    let columnwise = col * ROWS + row;
    if col >= COLS || row >= ROWS || columnwise >= KEYS {
        None
    } else {
        Some(columnwise % 5 * 12 + columnwise / 5)
    }
}

pub struct Debouncer {
    stable: [bool; 60],
    prior: [bool; 60],
}

impl Default for Debouncer {
    fn default() -> Self {
        Self {
            stable: [false; KEYS],
            prior: [false; KEYS],
        }
    }
}

impl Debouncer {
    #[cfg(feature = "dual-mode-wabble60-passkey")]
    pub fn all_released(&self) -> bool {
        !self.stable.iter().any(|&pressed| pressed)
    }

    pub fn update(&mut self, raw: &[bool; KEYS], mut event: impl FnMut(u16, bool)) {
        for (i, &pressed) in raw.iter().enumerate() {
            if pressed == self.prior[i] && pressed != self.stable[i] {
                self.stable[i] = pressed;
                event(i as u16, pressed);
            }
            self.prior[i] = pressed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_matrix_bijection() {
        let mut seen = [false; KEYS];
        for col in 0..COLS {
            for row in 0..ROWS {
                if let Some(i) = key_index(col, row) {
                    assert!(!seen[i]);
                    seen[i] = true;
                }
            }
        }
        assert!(seen.iter().all(|&x| x));
        assert_eq!(key_index(0, 7), Some(25));
        assert_eq!(key_index(7, 3), Some(59));
        assert_eq!(key_index(7, 4), None);
    }

    #[test]
    fn emits_each_debounced_edge_once() {
        let mut d = Debouncer::default();
        let mut raw = [false; KEYS];
        let mut events = Vec::new();
        for pressed in [true, false, true, true, true, false, false] {
            raw[25] = pressed;
            d.update(&raw, |i, level| events.push((i, level)));
        }
        assert_eq!(events, vec![(25, true), (25, false)]);
    }
}
