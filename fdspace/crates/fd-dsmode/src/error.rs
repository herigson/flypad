//! Reasons for DualSense Mode not to start that the person can solve.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsError {
    /// Only the Apex 5 was tested; carries the name of the controller that was found.
    UnsupportedController(&'static str),
    UsbipMissing,
}

impl std::fmt::Display for DsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DsError::UnsupportedController(name) => write!(f, "DualSense Mode was made and tested only for the Apex 5; this is {name}"),
            DsError::UsbipMissing => f.write_str("the usbip-win2 driver is not installed (FlyPad can install it, on the DualSense Mode page)"),
        }
    }
}

impl std::error::Error for DsError {}
