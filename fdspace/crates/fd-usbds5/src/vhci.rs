//! Talks to the usbip-win2 driver (the "virtual USB host controller", VHCI).
//!
//! Only two operations: plugging in (asks the driver to connect to our USB/IP server on
//! `127.0.0.1:<port>` and import the device `busid`) and unplugging. All of the crate's
//! `unsafe` for this driver is in this file.
//!
//! Struct layouts checked against `include/usbip/vhci.h` from version 0.9.8.1
//! (github.com/vadimgrn/usbip-win2). Design based on DSZ (`virt/usbip/mod.rs`, MIT).

use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};

/// `GUID_DEVINTERFACE_USBIP_VHCI`.
const GUID_VHCI: GUID = GUID::from_u128(0xB4030C06_DC5F_4FCC_87EB_E5515A0935C0);

const fn ctl_code(function: u32) -> u32 {
    // CTL_CODE(FILE_DEVICE_UNKNOWN, function, METHOD_BUFFERED, FILE_READ_DATA | FILE_WRITE_DATA)
    (0x22 << 16) | (3 << 14) | (function << 2)
}
const IOCTL_PLUGOUT_HARDWARE: u32 = ctl_code(0x801);
const IOCTL_PLUGIN_HARDWARE_ONCE: u32 = ctl_code(0x806);

/// 0.9.8.1's `struct plugin_hardware`: `base { size }`, then `imported_device_location
/// { port, location_hash, busid[32], service[32], host[1025] }` (aligned to 1100 bytes),
/// then `serial[16]` and `wsk_events`. 1124 in total; strings from byte 12 on.
const PLUGIN_SIZE: usize = 1124;
const PLUGIN_BUSID_AT: usize = 12;

/// Longest time for the driver to connect to our server and import the device.
const ATTACH_TIMEOUT: Duration = Duration::from_secs(15);

/// Is the driver installed (is the VHCI interface there)?
pub fn available() -> bool {
    !interface_paths(&GUID_VHCI).is_empty()
}

/// Asks the driver to import `busid` from the server on `127.0.0.1:port`.
/// Blocks until the handshake ends (the server has to be accepting connections already).
/// Returns the port of the virtual hub, used for unplugging.
pub fn plug_in(busid: &str, port: u16) -> io::Result<i32> {
    let mut req = vec![0u8; PLUGIN_SIZE];
    req[..4].copy_from_slice(&(PLUGIN_SIZE as u32).to_le_bytes());
    put_cstr(&mut req, PLUGIN_BUSID_AT, 32, busid);
    put_cstr(&mut req, PLUGIN_BUSID_AT + 32, 32, &port.to_string());
    put_cstr(&mut req, PLUGIN_BUSID_AT + 64, 1025, "127.0.0.1");

    let out = device_io_control(IOCTL_PLUGIN_HARDWARE_ONCE, &req, PLUGIN_SIZE, ATTACH_TIMEOUT)?;
    let hub_port = i32::from_le_bytes([out[4], out[5], out[6], out[7]]);
    if hub_port <= 0 {
        return Err(io::Error::other("usbip-win2 returned no port when plugging in"));
    }
    Ok(hub_port)
}

/// Disconnects the device from port `hub_port`.
pub fn plug_out(hub_port: i32) -> io::Result<()> {
    let mut req = [0u8; 8]; // base { size } + port
    req[..4].copy_from_slice(&8u32.to_le_bytes());
    req[4..].copy_from_slice(&hub_port.to_le_bytes());
    device_io_control(IOCTL_PLUGOUT_HARDWARE, &req, 0, Duration::from_secs(5))?;
    Ok(())
}

fn put_cstr(buf: &mut [u8], at: usize, len: usize, s: &str) {
    let b = s.as_bytes();
    let n = b.len().min(len - 1);
    buf[at..at + n].copy_from_slice(&b[..n]);
}

/// A Windows handle, closed automatically.
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a valid handle, created by us and closed only once.
        unsafe { CloseHandle(self.0) };
    }
}

/// `DeviceIoControl` with a timeout, on a new connection with the driver.
fn device_io_control(code: u32, input: &[u8], output_len: usize, timeout: Duration) -> io::Result<Vec<u8>> {
    let path = interface_paths(&GUID_VHCI)
        .into_iter()
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "usbip-win2 is not installed"))?;
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();

    // SAFETY: Win32 calls with pointers valid during the call; handles are checked.
    unsafe {
        let h = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let device = Handle(h);
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let event = Handle(event);

        // The buffers are on the heap: if the driver doesn't accept the cancellation, they are
        // leaked on purpose, because the kernel may still write to them.
        let mut ov: Box<OVERLAPPED> = Box::new(std::mem::zeroed());
        ov.hEvent = event.0;
        let mut out = vec![0u8; output_len.max(1)].into_boxed_slice();
        let input = input.to_vec().into_boxed_slice();
        let mut got = 0u32;

        let ok = DeviceIoControl(
            device.0,
            code,
            input.as_ptr() as *const c_void,
            input.len() as u32,
            if output_len == 0 { null_mut() } else { out.as_mut_ptr() as *mut c_void },
            output_len as u32,
            &mut got,
            &mut *ov,
        );
        if ok == 0 && GetLastError() != ERROR_IO_PENDING {
            return Err(io::Error::last_os_error());
        }
        if ok == 0 && WaitForSingleObject(event.0, timeout.as_millis() as u32) != WAIT_OBJECT_0 {
            CancelIoEx(device.0, &*ov);
            if WaitForSingleObject(event.0, 5_000) != WAIT_OBJECT_0 {
                // The driver kept the request: nothing it points to can be freed.
                Box::leak(ov);
                Box::leak(out);
                Box::leak(input);
                std::mem::forget(event);
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the usbip-win2 driver got stuck on the request"));
            }
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the usbip-win2 driver didn't answer in time"));
        }
        if GetOverlappedResult(device.0, &*ov, &mut got, 0) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(out[..output_len].to_vec())
    }
}

/// Paths of the device interfaces present with the given GUID.
fn interface_paths(guid: &GUID) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: the usual way to call SetupAPI; the detail buffer has the size the API itself asked for
    // and the 8-byte alignment the struct needs.
    unsafe {
        let set = SetupDiGetClassDevsW(guid, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set as isize == -1 || set as isize == 0 {
            return out;
        }
        for index in 0.. {
            let mut ifd: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            ifd.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, null(), guid, index, &mut ifd) == 0 {
                break;
            }
            let mut required = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &ifd, null_mut(), 0, &mut required, null_mut());
            if required == 0 {
                continue;
            }
            let mut buf = vec![0u64; (required as usize).div_ceil(8) + 1];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &ifd, detail, required, null_mut(), null_mut()) == 0 {
                continue;
            }
            let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let max = (required as usize).saturating_sub(4) / 2;
            let s = std::slice::from_raw_parts(p, max);
            let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
            out.push(String::from_utf16_lossy(&s[..end]));
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_codes_match_the_driver() {
        // the values DSZ uses: CTL_CODE(0x22, 0x801/0x806, 0, 3)
        assert_eq!(IOCTL_PLUGOUT_HARDWARE, 0x22_E004);
        assert_eq!(IOCTL_PLUGIN_HARDWARE_ONCE, 0x22_E018);
    }
}
