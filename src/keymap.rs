//! Small C ABI from smart_keymap at cb2f834b.
#[repr(C)]
#[derive(Default)]
pub struct KeymapReport {
    pub keyboard: [u8; 8],
    pub custom: [u8; 6],
    pub consumer: [u8; 4],
    pub mouse: [u8; 5],
}

#[cfg(not(test))]
#[link(name = "smart_keymap", kind = "static")]
extern "C" {
    pub fn keymap_init();
    pub fn keymap_set_ms_per_tick(ms: u8);
    pub fn keymap_register_input_keypress(index: u16);
    pub fn keymap_register_input_keyrelease(index: u16);
    pub fn keymap_tick(report: &mut KeymapReport);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_layout_matches_c() {
        assert_eq!(core::mem::size_of::<KeymapReport>(), 23);
        assert_eq!(core::mem::offset_of!(KeymapReport, custom), 8);
        assert_eq!(core::mem::offset_of!(KeymapReport, consumer), 14);
        assert_eq!(core::mem::offset_of!(KeymapReport, mouse), 18);
    }
}
