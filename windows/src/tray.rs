use native_windows_gui as nwg;
use std::cell::RefCell;
use winapi::um::shellapi::{Shell_NotifyIconW, NIM_MODIFY, NOTIFYICONDATAW};
use winapi::um::winuser::{CreateIcon, RegisterWindowMessageW, SetForegroundWindow};

const SIZE: usize = 32;
const NAVY: u32 = 0xff101e30;
const GREEN: u32 = 0xff45e0bc;

/// Microphone on a round background, top-down ARGB.
fn pixels() -> Vec<u32> {
    let mut image = vec![0; SIZE * SIZE];
    for (i, pixel) in image.iter_mut().enumerate() {
        let x = (i % SIZE) as f32 - 15.5;
        let y = (i / SIZE) as f32 - 15.5;
        // Distance to a vertical capsule centred on the icon.
        let capsule = x.hypot(y - y.clamp(-6., 0.));
        let holder = y >= 0. && (7. ..=9.).contains(&x.hypot(y));
        let stand = x.abs() < 1.5 && (8. ..12.).contains(&y);
        *pixel = if capsule <= 4.5 || holder || stand {
            GREEN
        } else if x.hypot(y) <= 16. {
            NAVY
        } else {
            0
        };
    }
    image
}

fn icon() -> nwg::Icon {
    let image = pixels();
    let mask: Vec<u8> = image
        .chunks(8)
        .map(|row| row.iter().fold(0, |m, p| m << 1 | u8::from(*p == 0)))
        .collect();
    let mut icon = nwg::Icon::default();
    // Lives until the process exits; both buffers are copied by the call.
    icon.handle = unsafe {
        CreateIcon(
            std::ptr::null_mut(),
            SIZE as i32,
            SIZE as i32,
            1,
            32,
            mask.as_ptr(),
            image.as_ptr().cast(),
        )
    }
    .cast();
    icon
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
            icon: icon(),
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
    fn icon_has_microphone_and_transparent_corners() {
        let image = pixels();
        for corner in [0, SIZE - 1, SIZE * (SIZE - 1), SIZE * SIZE - 1] {
            assert_eq!(image[corner], 0);
        }
        assert_eq!(image[SIZE * 12 + 16], GREEN);
        assert_eq!(image[SIZE * 12 + 2], NAVY);
        let icon = icon();
        assert!(!icon.handle.is_null());
        assert_ne!(taskbar_created(), 0);
    }
}
