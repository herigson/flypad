//! What went wrong, in no language: the app's state keeps this, and the page turns it into a sentence.

use crate::i18n::tr;
use crate::system::driver::Refused;
use fd_control::screen::UploadError;
use fd_control::{HidError, SaveCause};
use fd_dsmode::DsError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NotFound,
    /// It left Windows' list with the app open.
    OutOfRange,
    /// Another profile is active on the controller (0-3).
    OtherProfileActive(u8),
    ChangedOutside,
    NotApplied,
    Backup(String),
    /// The file chosen for the screen didn't open.
    Image(String),
    /// Uploading to the screen needs the cable.
    NotWired,
    /// The upload to the screen stopped halfway; the controller has to be turned off and on.
    SendStopped(String),
    DsStopped,
    DsUnsupported(&'static str),
    DsUsbipMissing,
    /// The person didn't let Windows install the driver.
    DriverRefused,
    Driver(String),
    /// Windows couldn't be restarted.
    Restart(String),
    /// No reply or another technical error; the detail goes as it came.
    NoReply(String),
}

impl Problem {
    pub fn from_error(e: &anyhow::Error) -> Problem {
        if let Some(e) = e.downcast_ref::<DsError>() {
            return match e {
                DsError::UnsupportedController(name) => Problem::DsUnsupported(name),
                DsError::UsbipMissing => Problem::DsUsbipMissing,
            };
        }
        match e.downcast_ref::<HidError>() {
            Some(HidError::NotFound(_)) => Problem::NotFound,
            Some(HidError::NoReply(cmd) | HidError::Incomplete(cmd)) => Problem::NoReply(format!("0x{cmd:02X}")),
            // ERROR_DEVICE_NOT_CONNECTED: it turned off or fell asleep between being found and being talked to.
            None if format!("{e:#}").contains("os error 1167") => Problem::NotFound,
            None => Problem::NoReply(format!("{e:#}")),
        }
    }

    pub fn from_save(cause: &SaveCause) -> Problem {
        match cause {
            SaveCause::OtherProfileActive(slot) => Problem::OtherProfileActive(*slot),
            SaveCause::ChangedOutside => Problem::ChangedOutside,
            SaveCause::NotApplied => Problem::NotApplied,
            SaveCause::Backup(e) => Problem::Backup(format!("{e:#}")),
            SaveCause::Other(e) => Problem::from_error(e),
        }
    }

    /// Why the driver wasn't installed.
    pub fn from_driver(e: &anyhow::Error) -> Problem {
        if e.is::<Refused>() { Problem::DriverRefused } else { Problem::Driver(format!("{e:#}")) }
    }

    /// What stopped a picture upload.
    pub fn from_upload(e: &anyhow::Error) -> Problem {
        let code = match e.downcast_ref::<UploadError>() {
            Some(UploadError::NotWired) => return Problem::NotWired,
            Some(UploadError::NoPort) => "FFAA:5555".into(),
            Some(UploadError::StrangeAddress(at)) => format!("{at:#X}"),
            Some(UploadError::Refused(command)) => format!("{command:#04X}, error"),
            Some(UploadError::Silent(command)) => format!("{command:#04X}"),
            // Before starting: the controller wasn't found or didn't answer.
            None if e.downcast_ref::<HidError>().is_some() => return Problem::from_error(e),
            None => format!("{e:#}"),
        };
        Problem::SendStopped(code)
    }

    /// The same, when the device is the dock.
    pub fn text_for_dock(&self) -> String {
        let s = tr();
        match self {
            Problem::NotFound | Problem::OutOfRange => s.problem_dock_gone.into(),
            Problem::NotApplied => s.problem_dock_not_applied.into(),
            Problem::NoReply(detail) => (s.problem_dock_no_reply)(detail),
            other => other.text(),
        }
    }

    pub fn text(&self) -> String {
        let s = tr();
        match self {
            Problem::NotFound => s.problem_not_found.into(),
            Problem::OutOfRange => s.problem_out_of_range.into(),
            Problem::OtherProfileActive(slot) => (s.problem_other_profile)(slot + 1),
            Problem::ChangedOutside => s.problem_changed_outside.into(),
            Problem::NotApplied => s.problem_not_applied.into(),
            Problem::Backup(detail) => (s.problem_backup)(detail),
            Problem::Image(detail) => (s.problem_image)(detail),
            Problem::NotWired => s.problem_not_wired.into(),
            Problem::SendStopped(detail) => (s.problem_send_stopped)(detail),
            Problem::DsStopped => s.problem_ds_stopped.into(),
            Problem::DsUnsupported(name) => (s.problem_ds_unsupported)(name),
            Problem::DsUsbipMissing => s.problem_ds_usbip.into(),
            Problem::DriverRefused => s.problem_driver_refused.into(),
            Problem::Driver(detail) => (s.problem_driver)(detail),
            Problem::Restart(detail) => (s.problem_restart)(detail),
            Problem::NoReply(detail) => (s.problem_no_reply)(detail),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn errors_are_recognized_under_context() {
        let wrapped = Err::<(), _>(HidError::NoReply(0xA5)).context("saving").context("again").unwrap_err();
        assert_eq!(Problem::from_error(&wrapped), Problem::NoReply("0xA5".into()));
        let missing = Err::<(), _>(DsError::UsbipMissing).context("ligando").unwrap_err();
        assert_eq!(Problem::from_error(&missing), Problem::DsUsbipMissing);
        let asleep = anyhow::Error::from(std::io::Error::from_raw_os_error(1167)).context("hid_write");
        assert_eq!(Problem::from_error(&asleep), Problem::NotFound);
        assert_eq!(Problem::from_upload(&anyhow::Error::from(UploadError::Refused(3))), Problem::SendStopped("0x03, error".into()));
        assert_eq!(Problem::from_upload(&anyhow::Error::from(HidError::NoReply(1))), Problem::NoReply("0x01".into()));
    }
}
