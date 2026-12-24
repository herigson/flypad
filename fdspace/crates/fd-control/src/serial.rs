//! Windows serial port, the minimum needed for uploading the screen's picture.

use crate::screen::Line;
use anyhow::{ensure, Context, Result};
use std::io;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Devices::Communication::{SetCommState, SetCommTimeouts, COMMTIMEOUTS, DCB};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CR_SUCCESS,
};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, WriteFile, OPEN_EXISTING};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The name (`COM7`) of the port of a USB device connected right now.
pub fn find((vendor, product): (u16, u16)) -> Option<String> {
    let id = format!("VID_{vendor:04X}&PID_{product:04X}");
    present_usb().into_iter().filter(|device| device.to_uppercase().contains(&id)).find_map(|device| port_name(&device))
}

/// Identifiers of the connected USB devices.
fn present_usb() -> Vec<String> {
    const FILTER: u32 = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let usb = wide("USB");
    let mut size = 0;
    // SAFETY: the filter ends in zero and the function only writes to `size`.
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut size, usb.as_ptr(), FILTER) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut list = vec![0u16; size as usize];
    // SAFETY: `list` has the `size` places announced.
    if unsafe { CM_Get_Device_ID_ListW(usb.as_ptr(), list.as_mut_ptr(), size, FILTER) } != CR_SUCCESS {
        return Vec::new();
    }
    list.split(|&c| c == 0).filter(|id| !id.is_empty()).map(String::from_utf16_lossy).collect()
}

fn port_name(device: &str) -> Option<String> {
    let key = wide(&format!("SYSTEM\\CurrentControlSet\\Enum\\{device}\\Device Parameters"));
    let mut text = [0u16; 32];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: `size` has the size of `text` in bytes, and the function doesn't write past it.
    let status = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), wide("PortName").as_ptr(), RRF_RT_REG_SZ, null_mut(), text.as_mut_ptr().cast(), &mut size)
    };
    let end = text.iter().position(|&c| c == 0)?;
    (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..end]))
}

pub struct Serial(HANDLE);

// SAFETY: the handle belongs to the process, and only the owner of the `Serial` uses it.
unsafe impl Send for Serial {}

impl Serial {
    /// 8 bits, no parity, 1 stop bit, with DTR and RTS on.
    pub fn open(port: &str, baud: u32) -> Result<Serial> {
        /// `fBinary`, `fDtrControl = ENABLE` and `fRtsControl = ENABLE`.
        const FLAGS: u32 = 1 | 1 << 4 | 1 << 12;
        let path = wide(&format!("\\\\.\\{port}"));
        // SAFETY: the path ends in zero; the other pointers may be null.
        let handle = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, null(), OPEN_EXISTING, 0, null_mut()) };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error()).with_context(|| format!("could not open port {port}"));
        }
        let serial = Serial(handle);
        let state = DCB { DCBlength: size_of::<DCB>() as u32, BaudRate: baud, _bitfield: FLAGS, ByteSize: 8, ..Default::default() };
        // SAFETY: `state` is complete and lives until the end of the call.
        check(unsafe { SetCommState(handle, &state) }).context("setting up the serial port")?;
        Ok(serial)
    }

    /// With these three values, a read returns as soon as something arrives, or empty after `wait`.
    fn set_wait(&self, wait: Duration) -> io::Result<()> {
        let times = COMMTIMEOUTS {
            ReadIntervalTimeout: u32::MAX,
            ReadTotalTimeoutMultiplier: u32::MAX,
            ReadTotalTimeoutConstant: (wait.as_millis() as u32).max(1),
            WriteTotalTimeoutMultiplier: 0,
            WriteTotalTimeoutConstant: 2000,
        };
        // SAFETY: `times` lives until the end of the call.
        check(unsafe { SetCommTimeouts(self.0, &times) })
    }
}

impl Line for Serial {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        let mut sent = 0;
        // SAFETY: the size is that of `data`; `sent` lives until the end of the call.
        check(unsafe { WriteFile(self.0, data.as_ptr(), data.len() as u32, &mut sent, null_mut()) }).context("sending through the serial port")?;
        ensure!(sent as usize == data.len(), "the serial port didn't take the data in time");
        Ok(())
    }

    fn receive(&mut self, wait: Duration) -> Result<Vec<u8>> {
        self.set_wait(wait)?;
        let mut data = vec![0u8; 512];
        let mut got = 0;
        // SAFETY: the size is that of `data`; `got` lives until the end of the call.
        check(unsafe { ReadFile(self.0, data.as_mut_ptr(), data.len() as u32, &mut got, null_mut()) }).context("reading the serial port")?;
        data.truncate(got as usize);
        Ok(data)
    }
}

impl Drop for Serial {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is only closed here.
        unsafe { CloseHandle(self.0) };
    }
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}
