//! The tray icon and its menu. A hidden window, on the interface's thread, gets the clicks:
//! gpui's message loop serves any window of the thread.
//!
//! Nobody here knows `AppView`: the app sends what to show ([`update`]) and gets the requests.

use super::wide;
use crate::i18n::tr;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NINF_KEY, NIN_SELECT,
    NOTIFYICONDATAW, NOTIFYICONDATAW_0, NOTIFYICON_VERSION_4, NOTIFY_ICON_MESSAGE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Class of the hidden window, by which another copy of the app finds it.
pub const CLASS: &str = "FlyPad.tray";
/// Another copy of the app asks this one to show itself.
pub const SHOW: u32 = WM_APP + 2;
const FROM_ICON: u32 = WM_APP + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Open,
    ToggleDualSense,
    Quit,
}

/// What the icon and the menu show.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    /// Controller and active profile, or that it is disconnected.
    pub controller: String,
    pub dualsense: bool,
    pub can_toggle: bool,
}

struct Tray {
    window: HWND,
    /// `TaskbarCreated`: the taskbar started again, and the icons were lost.
    taskbar_created: u32,
    icons: [HICON; 2],
    status: Status,
    on_request: Rc<dyn Fn(Request)>,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// Puts the icon in the tray. `on_request` is called from inside the message loop.
pub fn install(on_request: impl Fn(Request) + 'static) {
    let class = wide(CLASS);
    // SAFETY: the texts live until the end of the calls; `on_message` has the signature Windows expects
    // and lives as long as the program.
    let (window, taskbar_created) = unsafe {
        let module = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module, lpszClassName: class.as_ptr(), ..Default::default() });
        let window = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), module, null());
        (window, RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()))
    };
    let icons = [load_icon(false), load_icon(true)];
    let tray = Tray { window, taskbar_created, icons, status: Status::default(), on_request: Rc::new(on_request) };
    tray.add();
    TRAY.set(Some(tray));
}

/// Shows the new state, if it changed.
pub fn update(status: Status) {
    TRAY.with_borrow_mut(|tray| {
        if let Some(tray) = tray.as_mut().filter(|t| t.status != status) {
            tray.status = status;
            tray.notify(NIM_MODIFY);
        }
    });
}

/// Removes the icon; without this it would stay until the mouse passed over it.
pub fn remove() {
    if let Some(tray) = TRAY.take() {
        tray.notify(NIM_DELETE);
    }
}

impl Tray {
    fn add(&self) {
        self.notify(NIM_ADD);
        self.notify(NIM_SETVERSION);
    }

    fn notify(&self, what: NOTIFY_ICON_MESSAGE) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: FROM_ICON,
            hIcon: self.icons[self.status.dualsense as usize],
            Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
            ..Default::default()
        };
        let tip = self.tip();
        // The last place stays zero.
        let room = data.szTip.len() - 1;
        for (to, from) in data.szTip[..room].iter_mut().zip(tip.encode_utf16()) {
            *to = from;
        }
        // SAFETY: `data` is complete and lives until the end of the call.
        unsafe { Shell_NotifyIconW(what, &data) };
    }

    fn tip(&self) -> String {
        let mode = if self.status.dualsense { format!("\n{}: {}", tr().ds_mode, tr().on) } else { String::new() };
        format!("{}\n{}{mode}", crate::NAME, self.status.controller)
    }
}

/// The PNG with the size closest to what the tray uses at this screen scale.
fn load_icon(dualsense: bool) -> HICON {
    macro_rules! set {
        ($name:literal) => {
            [
                (16, include_bytes!(concat!("../../assets/tray/", $name, "-16.png")).as_slice()),
                (20, include_bytes!(concat!("../../assets/tray/", $name, "-20.png")).as_slice()),
                (24, include_bytes!(concat!("../../assets/tray/", $name, "-24.png")).as_slice()),
                (32, include_bytes!(concat!("../../assets/tray/", $name, "-32.png")).as_slice()),
            ]
        };
    }
    /// Version of the icon format, the only one Windows accepts.
    const FORMAT: u32 = 0x0003_0000;
    let images = if dualsense { set!("on") } else { set!("off") };
    // SAFETY: only asks for a measure.
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let png = images.iter().find(|(size, _)| *size >= side).unwrap_or(&images[3]).1;
    // SAFETY: the size is the image's; Windows copies the data.
    unsafe { CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, FORMAT, side, side, LR_DEFAULTCOLOR) }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    /// Enter or space with the icon chosen by keyboard.
    const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
    // `TRAY` can't be held during the replies: the menu runs a message loop of its own.
    let tray = TRAY.with_borrow(|tray| tray.as_ref().map(|t| (t.on_request.clone(), t.status.clone(), t.taskbar_created)));
    let Some((on_request, status, taskbar_created)) = tray else {
        // SAFETY: passes the message on as it came.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    match message {
        FROM_ICON => match lparam as u32 & 0xFFFF {
            NIN_SELECT | KEY_SELECT => on_request(Request::Open),
            WM_CONTEXTMENU => {
                let at = (wparam as i16 as i32, (wparam >> 16) as i16 as i32);
                if let Some(request) = choose(window, &status, at) {
                    on_request(request);
                }
            }
            _ => {}
        },
        SHOW => on_request(Request::Open),
        // Whoever closes the program from outside (`taskkill`, for instance) wants it to end.
        WM_CLOSE => on_request(Request::Quit),
        m if m == taskbar_created => TRAY.with_borrow(|tray| {
            if let Some(tray) = tray {
                tray.add();
            }
        }),
        // SAFETY: passes the message on as it came.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

/// Shows the menu at `at` and waits for the choice.
fn choose(window: HWND, status: &Status, at: (i32, i32)) -> Option<Request> {
    const ITEMS: [Request; 3] = [Request::ToggleDualSense, Request::Open, Request::Quit];
    // An item's number is its place in `ITEMS` plus 1; 0 = nothing chosen.
    let id = |request: Request| ITEMS.iter().position(|&r| r == request).map_or(0, |i| i + 1);
    let mode = MF_STRING | if status.dualsense { MF_CHECKED } else { 0 } | if status.can_toggle { 0 } else { MF_GRAYED };
    // SAFETY: the menu is created and destroyed here, and the texts live until the end of each call.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&status.controller).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, mode, id(Request::ToggleDualSense), wide(tr().ds_mode).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, id(Request::Open), wide(tr().tray_open).as_ptr());
        AppendMenuW(menu, MF_STRING, id(Request::Quit), wide(tr().tray_quit).as_ptr());
        SetMenuDefaultItem(menu, id(Request::Open) as u32, 0);
        // Without these two, the menu wouldn't close when clicking outside it.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.0, at.1, 0, window, null());
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen
    };
    ITEMS.get((chosen as usize).checked_sub(1)?).copied()
}
