//! Communication failures the caller has to tell apart (the app translates them; `fdctl` uses the
//! text here).

use fd_proto::device::DeviceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidError {
    NotFound(DeviceKind),
    /// The command was sent and there was no valid reply.
    NoReply(u8),
    /// A reply in several packets that didn't fully arrive.
    Incomplete(u8),
}

impl std::fmt::Display for HidError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HidError::NotFound(kind) => write!(f, "no Flydigi {kind:?} found (is it connected? try `fdctl list`)"),
            HidError::NoReply(cmd) => write!(f, "no reply to command 0x{cmd:02X}"),
            HidError::Incomplete(cmd) => write!(f, "incomplete reply to command 0x{cmd:02X}"),
        }
    }
}

impl std::error::Error for HidError {}
