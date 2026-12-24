//! Everything about the virtual DualSense.
//!
//! ```text
//!   Apex 5 (RawInput) ──input::to_ds5──▶ virtual DS5 ──▶ game
//!   game ──output report──▶ effect::parse_output ──translate::translate──▶ TriggerMode (Apex 5)
//!   calibration: encode::usb_output_report ──▶ real DualSense (compared by hand with the Apex)
//!   complete DS5 (usbip): Ds5Input ──report::usb_input_report──▶ 64 bytes with battery
//! ```

pub mod effect;
pub mod encode;
pub mod input;
pub mod report;
pub mod translate;

pub use effect::{decode_effect, parse_output, Ds5Output, TriggerEffect};
pub use encode::{encode_effect, usb_output_report};
pub use input::{to_ds5, Ds5Input, ExtraMapping, ExtraTarget};
pub use report::{usb_input_report, Battery, USB_INPUT_REPORT_LEN};
pub use translate::{translate, Calibration};
