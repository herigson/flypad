//! Recognizing the HID interfaces.

pub const VID_FLYDIGI: u16 = 0x37D7;
/// Usage page of the private configuration channel.
pub const USAGE_PAGE_PRIVATE: u16 = 0xFFA0;

pub const VID_SONY: u16 = 0x054C;
/// DualSense and DualSense Edge.
pub const PIDS_DUALSENSE: [u16; 2] = [0x0CE6, 0x0DF2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Controller,
    Dock,
    /// A real DualSense (only used for calibration). Careful: `fdd`'s virtual DS5
    /// has the same VID/PID, so don't run both at the same time.
    DualSense,
}

/// How each device shows up on USB:
/// - controller: VID 0x37D7, PID 0x2xxx, except 0x28xx, 0x2503 and 0x2F05; usage page 0xFFA0
/// - dock: VID 0x37D7, PID 0x6xxx
pub fn classify(vid: u16, pid: u16, usage_page: u16) -> Option<DeviceKind> {
    if vid == VID_SONY && PIDS_DUALSENSE.contains(&pid) {
        return Some(DeviceKind::DualSense);
    }
    if vid != VID_FLYDIGI {
        return None;
    }
    match pid >> 12 {
        2 if pid != 0x2503 && pid != 0x2F05 && (pid & 0xFF00) != 0x2800 && usage_page == USAGE_PAGE_PRIVATE => {
            Some(DeviceKind::Controller)
        }
        6 => Some(DeviceKind::Dock),
        _ => None,
    }
}

/// Report IDs declared in the report descriptor (short tag `0x85`), in the order they appear.
/// The first one is used as "in report" and the last one as "out report".
pub fn report_ids(descriptor: &[u8]) -> Vec<u8> {
    let mut ids = Vec::new();
    let mut i = 0;
    while i < descriptor.len() {
        let prefix = descriptor[i];
        if prefix == 0xFE {
            // long item: FE, size, tag, data...
            let size = *descriptor.get(i + 1).unwrap_or(&0) as usize;
            i += 3 + size;
            continue;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        if prefix & 0xFC == 0x84 && size >= 1 {
            if let Some(&id) = descriptor.get(i + 1) {
                ids.push(id);
            }
        }
        i += 1 + size;
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_rules() {
        assert_eq!(classify(0x37D7, 0x2501, 0xFFA0), Some(DeviceKind::Controller));
        assert_eq!(classify(0x37D7, 0x2501, 0x0001), None);
        assert_eq!(classify(0x37D7, 0x2503, 0xFFA0), None);
        assert_eq!(classify(0x37D7, 0x6001, 0x0001), Some(DeviceKind::Dock));
        assert_eq!(classify(0x045E, 0x028E, 0xFFA0), None);
    }

    #[test]
    fn descriptor_ids() {
        // Usage Page (FFA0), Usage(1), Collection, Report ID 5, ..., Report ID 6, End
        let d = [0x06, 0xA0, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x05, 0x95, 0x3F, 0x85, 0x06, 0xC0];
        assert_eq!(report_ids(&d), vec![5, 6]);
    }
}
