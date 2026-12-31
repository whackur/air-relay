//! Controls and their fixed positions. Behavior lives in `app`.
use super::{
    text::{fill, Text},
    wave,
};
use native_windows_gui as nwg;
use std::time::Duration;
use winapi::shared::{
    minwindef::{BOOL, LPARAM},
    windef::HWND,
};
use winapi::um::winuser::{EnumChildWindows, SendMessageW, WM_SETFONT};

/// Settings gear in the icon font that ships with Windows 10 and 11.
const GEAR: &str = "\u{E713}";
const ICON_FONT: &str = "Segoe MDL2 Assets";
const HEADLINE_SIZE: u32 = 28;
const GEAR_SIZE: u32 = 20;
pub const CLOCK_IDLE: &str = "00:00:00";
pub const VOLUME_DEFAULT: usize = 100;
const TICK: Duration = Duration::from_millis(40);

pub type Built<T> = Result<T, nwg::NwgError>;

pub struct Form {
    pub headline: nwg::Label,
    pub settings: nwg::Button,
    settings_tip: nwg::Tooltip,
    pub detail: nwg::Label,
    pub refresh: nwg::Button,
    pub phones: nwg::ComboBox<String>,
    pub address: nwg::TextInput,
    pub edit: nwg::Button,
    pub code: nwg::TextInput,
    pub code_hint: nwg::Label,
    pub no_code: nwg::Label,
    pub register: nwg::Button,
    pub forget: nwg::Button,
    pub connect: nwg::Button,
    pub status: nwg::Label,
    pub clock: nwg::Label,
    pub peak: nwg::Label,
    pub canvas: nwg::ExternCanvas,
    pub volume: nwg::Label,
    pub slider: nwg::TrackBar,
    pub reset: nwg::Button,
    pub mute: nwg::Button,
    pub noise: nwg::CheckBox,
    noise_hint: nwg::Label,
    pub timer: nwg::AnimationTimer,
    phone_caption: nwg::Label,
    code_caption: nwg::Label,
    wave_caption: nwg::Label,
    volume_hint: nwg::Label,
    // Last: controls must be destroyed before their window.
    pub window: nwg::Window,
}

impl Form {
    pub fn build() -> Built<Self> {
        let window = window()?;
        let win = &window;
        let settings = button(win, (588, 14), (36, 36), GEAR)?;
        let mut settings_tip = nwg::Tooltip::default();
        nwg::Tooltip::builder()
            .register(&settings, "")
            .build(&mut settings_tip)?;
        Ok(Self {
            headline: label(win, (24, 16), (440, 34), "")?,
            settings,
            settings_tip,
            refresh: button(win, (472, 14), (108, 36), "")?,
            detail: label(win, (24, 54), (600, 26), "")?,

            phones: phones(win)?,
            address: address(win)?,
            edit: button(win, (402, 94), (222, 36), "")?,

            no_code: label(win, (130, 149), (262, 26), "")?,
            code: code(win)?,
            code_hint: label(win, (250, 149), (146, 26), "")?,
            register: button(win, (402, 142), (108, 36), "")?,
            forget: button(win, (516, 142), (108, 36), "")?,

            connect: button(win, (24, 192), (600, 44), "")?,
            status: label(win, (24, 248), (486, 48), "")?,
            clock: label(win, (524, 248), (100, 24), CLOCK_IDLE)?,
            peak: label(win, (345, 300), (279, 24), "")?,
            canvas: canvas(win)?,

            volume: label(win, (24, 466), (160, 26), "")?,
            slider: slider(win)?,
            reset: button(win, (368, 496), (119, 36), "")?,
            mute: button(win, (499, 496), (125, 36), "")?,

            noise: check_box(win, (24, 546), (160, 28))?,
            noise_hint: label(win, (190, 550), (434, 26), "")?,

            timer: timer(win)?,
            phone_caption: label(win, (24, 101), (100, 26), "")?,
            code_caption: label(win, (24, 149), (100, 26), "")?,
            wave_caption: label(win, (24, 300), (300, 24), "")?,
            volume_hint: label(win, (190, 466), (434, 26), "")?,
            window,
        })
    }

    /// Applies the language to everything that does not depend on the connection state.
    pub fn translate(&self, t: &Text) -> Built<()> {
        set_font(&self.window, t.font, 0, 400)?;
        self.headline
            .set_font(Some(&font(t.font, HEADLINE_SIZE, 700)?));
        self.settings
            .set_font(Some(&font(ICON_FONT, GEAR_SIZE, 400)?));
        self.window.set_text(t.title);
        self.settings_tip
            .set_text(&self.settings.handle, t.settings);
        self.address.set_placeholder_text(Some(t.address_example));
        for (label, text) in [
            (&self.phone_caption, t.address),
            (&self.code_caption, t.code),
            (&self.code_hint, t.code_hint),
            (&self.no_code, t.code_unneeded),
            (&self.wave_caption, t.wave),
            (&self.volume_hint, t.volume_hint),
            (&self.noise_hint, t.noise_hint),
        ] {
            label.set_text(text);
        }
        for (button, text) in [
            (&self.refresh, t.refresh),
            (&self.forget, t.unregister),
            (&self.reset, t.volume_reset),
        ] {
            button.set_text(text);
        }
        self.noise.set_text(t.noise);
        Ok(())
    }
    pub fn show_volume(&self, t: &Text, percent: usize) {
        self.volume.set_text(&fill(t.volume, percent));
    }
}

fn font(family: &str, size: u32, weight: u32) -> Built<nwg::Font> {
    let mut v = nwg::Font::default();
    let builder = nwg::Font::builder().family(family).weight(weight);
    if size == 0 {
        builder
    } else {
        builder.size(size)
    }
    .build(&mut v)?;
    Ok(v)
}
/// Gives every control of `window` the same font.
pub fn set_font(window: &nwg::Window, family: &str, size: u32, weight: u32) -> Built<()> {
    unsafe extern "system" fn apply(child: HWND, font: LPARAM) -> BOOL {
        SendMessageW(child, WM_SETFONT, font as usize, 1);
        1
    }
    let font = font(family, size, weight)?;
    if let Some(hwnd) = window.handle.hwnd() {
        unsafe { EnumChildWindows(hwnd, Some(apply), font.handle as LPARAM) };
    }
    Ok(())
}

/// Built hidden so that the caller decides between the window and the tray.
fn window() -> Built<nwg::Window> {
    let mut v = nwg::Window::default();
    nwg::Window::builder()
        .size((648, 592))
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX)
        .build(&mut v)?;
    Ok(v)
}
pub fn label(win: &nwg::Window, at: (i32, i32), size: (i32, i32), text: &str) -> Built<nwg::Label> {
    let mut v = nwg::Label::default();
    nwg::Label::builder()
        .parent(win)
        .position(at)
        .size(size)
        .text(text)
        .build(&mut v)?;
    Ok(v)
}
pub fn button(
    win: &nwg::Window,
    at: (i32, i32),
    size: (i32, i32),
    text: &str,
) -> Built<nwg::Button> {
    let mut v = nwg::Button::default();
    nwg::Button::builder()
        .parent(win)
        .position(at)
        .size(size)
        .text(text)
        .build(&mut v)?;
    Ok(v)
}
pub fn check_box(win: &nwg::Window, at: (i32, i32), size: (i32, i32)) -> Built<nwg::CheckBox> {
    let mut v = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .parent(win)
        .position(at)
        .size(size)
        .text("")
        .build(&mut v)?;
    Ok(v)
}
fn phones(win: &nwg::Window) -> Built<nwg::ComboBox<String>> {
    let mut v = nwg::ComboBox::default();
    nwg::ComboBox::builder()
        .parent(win)
        .position((130, 97))
        .size((258, 180))
        .build(&mut v)?;
    Ok(v)
}
fn address(win: &nwg::Window) -> Built<nwg::TextInput> {
    let mut v = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(win)
        .position((130, 97))
        .size((258, 30))
        .build(&mut v)?;
    Ok(v)
}
fn code(win: &nwg::Window) -> Built<nwg::TextInput> {
    let mut v = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(win)
        .position((130, 145))
        .size((110, 30))
        .limit(air_relay::CODE_DIGITS)
        .password(Some('●'))
        .build(&mut v)?;
    Ok(v)
}
fn canvas(win: &nwg::Window) -> Built<nwg::ExternCanvas> {
    let mut v = nwg::ExternCanvas::default();
    nwg::ExternCanvas::builder()
        .parent(Some(win))
        .position((24, 328))
        .size((wave::W as i32, wave::H as i32))
        .build(&mut v)?;
    Ok(v)
}
fn slider(win: &nwg::Window) -> Built<nwg::TrackBar> {
    let mut v = nwg::TrackBar::default();
    nwg::TrackBar::builder()
        .parent(win)
        .position((19, 500))
        .size((338, 34))
        .flags(
            nwg::TrackBarFlags::VISIBLE
                | nwg::TrackBarFlags::TAB_STOP
                | nwg::TrackBarFlags::NO_TICK,
        )
        .range(Some(0..air_relay::audio::MAX_VOLUME_PERCENT))
        .pos(Some(VOLUME_DEFAULT))
        .build(&mut v)?;
    Ok(v)
}
fn timer(win: &nwg::Window) -> Built<nwg::AnimationTimer> {
    let mut v = nwg::AnimationTimer::default();
    nwg::AnimationTimer::builder()
        .parent(win)
        .interval(TICK)
        .active(false)
        .build(&mut v)?;
    Ok(v)
}
