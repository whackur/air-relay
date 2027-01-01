use super::settings::NAME;
use native_windows_gui as nwg;
use std::cell::{Cell, RefCell};
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::shellapi::{Shell_NotifyIconW, NIM_MODIFY, NOTIFYICONDATAW};
use winapi::um::winuser::{
    GetForegroundWindow, GetSystemMetrics, LoadImageW, SendMessageW, SetForegroundWindow,
    ShowWindow, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, MAKEINTRESOURCEW, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SW_SHOWDEFAULT, WM_SETICON,
};

/// Resource IDs assigned by build.rs.
const NORMAL: u16 = 1;
const MUTED: u16 = 2;

/// Loads an embedded icon at the size Windows asks for.
fn icon(id: u16, width: i32, height: i32) -> nwg::Icon {
    let mut icon = nwg::Icon::default();
    // Shared icons are owned by the system and live as long as the process.
    icon.handle = unsafe {
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            MAKEINTRESOURCEW(id),
            IMAGE_ICON,
            GetSystemMetrics(width),
            GetSystemMetrics(height),
            LR_SHARED,
        )
    }
    .cast();
    icon
}

/// Title bar, taskbar and Alt+Tab icons.
pub fn decorate(window: &nwg::Window) {
    let Some(hwnd) = window.handle.hwnd() else {
        return;
    };
    for (kind, width, height) in [
        (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
        (ICON_BIG, SM_CXICON, SM_CYICON),
    ] {
        let icon = icon(NORMAL, width, height);
        unsafe { SendMessageW(hwnd, WM_SETICON, kind as usize, icon.handle as isize) };
    }
}

pub struct Tray {
    window: nwg::ControlHandle,
    icons: [nwg::Icon; 2],
    muted: Cell<bool>,
    tip: RefCell<String>,
    item: RefCell<Option<nwg::TrayNotification>>,
}
impl Tray {
    pub fn new(window: nwg::ControlHandle) -> Self {
        let tray = Self {
            window,
            icons: [NORMAL, MUTED].map(|id| icon(id, SM_CXSMICON, SM_CYSMICON)),
            muted: Cell::new(false),
            tip: RefCell::new(NAME.into()),
            item: RefCell::new(None),
        };
        tray.add();
        tray
    }
    pub fn add(&self) {
        // Dropping the old item deletes its icon, so it must go before the new one is added.
        self.remove();
        let mut item = nwg::TrayNotification::default();
        if nwg::TrayNotification::builder()
            .parent(self.window)
            .icon(Some(self.icon()))
            .tip(Some(&self.tip.borrow()))
            .build(&mut item)
            .is_ok()
        {
            self.item.replace(Some(item));
        }
    }
    pub fn remove(&self) {
        self.item.take();
    }
    fn icon(&self) -> &nwg::Icon {
        &self.icons[usize::from(self.muted.get())]
    }
    pub fn set_muted(&self, muted: bool) {
        self.muted.set(muted);
        if let Some(item) = self.item.borrow().as_ref() {
            item.set_icon(self.icon());
        }
    }
    /// Shows a Windows notification, which stays quiet while the user asked not to be disturbed.
    pub fn announce(&self, text: &str) {
        let flags = nwg::TrayNotificationFlags::QUIET;
        if let Some(item) = self.item.borrow().as_ref() {
            item.show(text, Some(NAME), Some(flags), None);
        }
    }
    pub fn set_tip(&self, status: &str) {
        self.tip.replace(format!("{NAME}  ·  {status}"));
        if let Some(item) = self.item.borrow().as_ref() {
            item.set_tip(&self.tip.borrow());
        }
    }
    fn exists(&self) -> bool {
        let Some(hwnd) = self.window.hwnd() else {
            return false;
        };
        unsafe {
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            Shell_NotifyIconW(NIM_MODIFY, &mut data) != 0
        }
    }
    /// Without a working icon a hidden window could never be reopened, so callers must check.
    pub fn ensure(&self) -> bool {
        self.exists() || {
            self.add();
            self.exists()
        }
    }
}

/// First appearance, in the state the launcher asked for.
pub fn open(window: &nwg::Window) {
    if let Some(hwnd) = window.handle.hwnd() {
        unsafe { ShowWindow(hwnd, SW_SHOWDEFAULT) };
    }
}

pub fn in_front(window: &nwg::Window) -> bool {
    window.handle.hwnd() == Some(unsafe { GetForegroundWindow() })
}

pub fn reopen(window: &nwg::Window) {
    window.restore();
    if let Some(hwnd) = window.handle.hwnd() {
        unsafe { SetForegroundWindow(hwnd as _) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_icon_loads() {
        for id in [NORMAL, MUTED] {
            assert!(!icon(id, SM_CXSMICON, SM_CYSMICON).handle.is_null());
        }
        assert!(!icon(NORMAL, SM_CXICON, SM_CYICON).handle.is_null());
    }
}
