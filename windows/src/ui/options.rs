//! The settings window opened by the gear button.
use super::{
    form::{button, label, set_font, Built},
    text::{Language, Text},
};
use native_windows_gui as nwg;

/// Outer size: nwg adds the frame only to windows without an owner.
const SIZE: (i32, i32) = (416, 252);

pub struct Options {
    caption: nwg::Label,
    pub language: nwg::ComboBox<&'static str>,
    pub autostart: nwg::CheckBox,
    pub close_to_tray: nwg::CheckBox,
    pub close: nwg::Button,
    // Last: controls must be destroyed before their window.
    pub window: nwg::Window,
}
impl Options {
    /// Owned by `parent`, so it stays in front of it and has no taskbar button.
    pub fn build(parent: &nwg::Window) -> Built<Self> {
        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .parent(Some(parent))
            .size(SIZE)
            .flags(nwg::WindowFlags::WINDOW)
            .build(&mut window)?;
        let win = &window;
        let mut language = nwg::ComboBox::default();
        nwg::ComboBox::builder()
            .parent(win)
            .position((130, 20))
            .size((246, 200))
            .build(&mut language)?;
        Ok(Self {
            caption: label(win, (24, 24), (100, 26), "")?,
            language,
            autostart: check_box(win, 66)?,
            close_to_tray: check_box(win, 102)?,
            close: button(win, (268, 154), (108, 36), "")?,
            window,
        })
    }
    pub fn translate(&self, t: &Text, selected: Language) -> Built<()> {
        set_font(&self.window, t.font, 0, 400)?;
        self.window
            .set_text(&format!("Air Relay  ·  {}", t.settings));
        self.caption.set_text(t.language);
        self.language
            .set_collection(Language::ALL.map(|v| v.name(t)).to_vec());
        self.language
            .set_selection(Language::ALL.iter().position(|v| *v == selected));
        self.autostart.set_text(t.autostart);
        self.close_to_tray.set_text(t.close_to_tray);
        self.close.set_text(t.close);
        Ok(())
    }
    pub fn selected_language(&self) -> Option<Language> {
        Language::ALL.get(self.language.selection()?).copied()
    }
    pub fn open(&self, parent: &nwg::Window) {
        if !self.window.visible() {
            let ((x, y), (width, _)) = (parent.position(), parent.size());
            self.window
                .set_position(x + (width as i32 - SIZE.0) / 2, y + 90);
        }
        self.window.set_visible(true);
        self.language.set_focus();
    }
}

fn check_box(win: &nwg::Window, y: i32) -> Built<nwg::CheckBox> {
    let mut v = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .parent(win)
        .position((24, y))
        .size((352, 28))
        .text("")
        .build(&mut v)?;
    Ok(v)
}
