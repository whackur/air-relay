//! Right-click menu of the tray icon. Menu items cannot be renamed, so a language change rebuilds it.
use super::{form::Built, text::Text};
use native_windows_gui as nwg;

pub struct TrayMenu {
    pub open: nwg::MenuItem,
    pub quit: nwg::MenuItem,
    menu: nwg::Menu,
}
impl TrayMenu {
    pub fn build(window: &nwg::Window, t: &Text) -> Built<Self> {
        let mut menu = nwg::Menu::default();
        nwg::Menu::builder()
            .popup(true)
            .parent(window)
            .build(&mut menu)?;
        Ok(Self {
            open: item(&menu, t.open)?,
            quit: item(&menu, t.quit)?,
            menu,
        })
    }
    pub fn popup(&self) {
        let (x, y) = nwg::GlobalCursor::position();
        self.menu.popup(x, y);
    }
}
fn item(menu: &nwg::Menu, text: &str) -> Built<nwg::MenuItem> {
    let mut v = nwg::MenuItem::default();
    nwg::MenuItem::builder()
        .text(text)
        .parent(menu)
        .build(&mut v)?;
    Ok(v)
}
