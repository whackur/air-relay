use native_windows_gui as nwg;
use std::cell::RefCell;
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::shellapi::{Shell_NotifyIconW, NIM_MODIFY, NOTIFYICONDATAW};
use winapi::um::winuser::{
    GetSystemMetrics, LoadImageW, RegisterWindowMessageW, SendMessageW, SetForegroundWindow,
    ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, MAKEINTRESOURCEW, SM_CXICON, SM_CXSMICON,
    SM_CYICON, SM_CYSMICON, WM_SETICON,
};

/// Loads the icon embedded by build.rs at the size Windows asks for.
fn icon(width: i32, height: i32) -> nwg::Icon {
    let mut icon = nwg::Icon::default();
    // Shared icons are owned by the system and live as long as the process.
    icon.handle = unsafe {
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            MAKEINTRESOURCEW(1),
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
        let icon = icon(width, height);
        unsafe { SendMessageW(hwnd, WM_SETICON, kind as usize, icon.handle as isize) };
    }
}

/// Broadcast by Explorer when it restarts and has lost every tray icon.
pub fn taskbar_created() -> u32 {
    let name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

pub struct Tray {
    window: nwg::ControlHandle,
    icon: nwg::Icon,
    tip: RefCell<String>,
    item: RefCell<Option<nwg::TrayNotification>>,
}
impl Tray {
    pub fn new(window: nwg::ControlHandle) -> Self {
        let tray = Self {
            window,
            icon: icon(SM_CXSMICON, SM_CYSMICON),
            tip: RefCell::new("Air Relay  ·  대기 중".into()),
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
            .icon(Some(&self.icon))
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
    pub fn set_tip(&self, status: &str) {
        self.tip.replace(format!("Air Relay  ·  {status}"));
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
        assert!(!icon(SM_CXSMICON, SM_CYSMICON).handle.is_null());
        assert!(!icon(SM_CXICON, SM_CYICON).handle.is_null());
        assert_ne!(taskbar_created(), 0);
    }
}
