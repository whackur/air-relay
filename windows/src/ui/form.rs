//! Controls and their fixed positions. Behavior lives in `app`.
use super::wave;
use native_windows_gui as nwg;
use std::time::Duration;

const TITLE: &str = "Air Relay  ·  Wi-Fi 마이크";
pub const FONT: &str = "Malgun Gothic";
pub const CLOCK_IDLE: &str = "00:00:00";
pub const PEAK_IDLE: &str = "피크  — dBFS";
pub const VOLUME_DEFAULT: usize = 100;
const TICK: Duration = Duration::from_millis(40);

type Built<T> = Result<T, nwg::NwgError>;

pub struct Form {
    pub headline: nwg::Label,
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
    pub autostart: nwg::CheckBox,
    pub close_to_tray: nwg::CheckBox,
    pub timer: nwg::AnimationTimer,
    pub menu: nwg::Menu,
    pub open: nwg::MenuItem,
    pub quit: nwg::MenuItem,
    /// Dropping a label destroys it, so the fixed ones are kept here.
    _captions: [nwg::Label; 5],
    // Last: controls must be destroyed before their window.
    pub window: nwg::Window,
}

impl Form {
    pub fn build() -> Built<Self> {
        let window = window()?;
        let win = &window;
        let mut large = nwg::Font::default();
        nwg::Font::builder()
            .family(FONT)
            .size(28)
            .weight(700)
            .build(&mut large)?;
        let headline = label(win, (24, 16), (480, 34), "")?;
        headline.set_font(Some(&large));
        let menu = menu(win)?;
        Ok(Self {
            headline,
            refresh: button(win, (516, 14), (108, 36), "다시 찾기")?,
            detail: label(win, (24, 54), (600, 26), "")?,

            phones: phones(win)?,
            address: address(win)?,
            edit: button(win, (402, 94), (222, 36), "")?,

            no_code: label(win, (130, 149), (262, 26), "필요 없음  ·  등록된 휴대폰")?,
            code: code(win)?,
            code_hint: label(win, (250, 149), (146, 26), "휴대폰의 6자리")?,
            register: button(win, (402, 142), (108, 36), "")?,
            forget: button(win, (516, 142), (108, 36), "등록 해제")?,

            connect: button(win, (24, 192), (600, 44), "마이크 연결")?,
            status: label(win, (24, 248), (486, 48), "")?,
            clock: label(win, (524, 248), (100, 24), CLOCK_IDLE)?,
            peak: label(win, (345, 300), (279, 24), PEAK_IDLE)?,
            canvas: canvas(win)?,

            volume: label(win, (24, 466), (160, 26), &volume_text(VOLUME_DEFAULT))?,
            slider: slider(win)?,
            reset: button(win, (368, 496), (119, 36), "100% 복원")?,
            mute: button(win, (499, 496), (125, 36), "음소거")?,

            autostart: check_box(win, (90, 548), (250, 28), "Windows 시작 시 자동 실행")?,
            close_to_tray: check_box(win, (350, 548), (274, 28), "창을 닫으면 트레이로 숨기기")?,

            timer: timer(win)?,
            open: menu_item(&menu, "열기")?,
            quit: menu_item(&menu, "종료")?,
            menu,
            _captions: [
                label(win, (24, 101), (100, 26), "휴대폰 주소")?,
                label(win, (24, 149), (100, 26), "연결 코드")?,
                label(win, (24, 550), (60, 26), "설정")?,
                label(win, (24, 300), (300, 24), "출력 파형  ·  최근 3초")?,
                label(
                    win,
                    (190, 466),
                    (434, 26),
                    "빨간 파형이 보이면 음량을 낮추세요.",
                )?,
            ],
            window,
        })
    }
}

pub fn volume_text(percent: usize) -> String {
    format!("출력 음량  {percent}%")
}

/// Built hidden so that the caller decides between the window and the tray.
fn window() -> Built<nwg::Window> {
    let mut v = nwg::Window::default();
    nwg::Window::builder()
        .title(TITLE)
        .size((648, 596))
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX)
        .build(&mut v)?;
    Ok(v)
}
fn check_box(
    win: &nwg::Window,
    at: (i32, i32),
    size: (i32, i32),
    text: &str,
) -> Built<nwg::CheckBox> {
    let mut v = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .parent(win)
        .position(at)
        .size(size)
        .text(text)
        .build(&mut v)?;
    Ok(v)
}
fn label(win: &nwg::Window, at: (i32, i32), size: (i32, i32), text: &str) -> Built<nwg::Label> {
    let mut v = nwg::Label::default();
    nwg::Label::builder()
        .parent(win)
        .position(at)
        .size(size)
        .text(text)
        .build(&mut v)?;
    Ok(v)
}
fn button(win: &nwg::Window, at: (i32, i32), size: (i32, i32), text: &str) -> Built<nwg::Button> {
    let mut v = nwg::Button::default();
    nwg::Button::builder()
        .parent(win)
        .position(at)
        .size(size)
        .text(text)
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
        .placeholder_text(Some("예: 192.168.0.12"))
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
fn menu(win: &nwg::Window) -> Built<nwg::Menu> {
    let mut v = nwg::Menu::default();
    nwg::Menu::builder().popup(true).parent(win).build(&mut v)?;
    Ok(v)
}
fn menu_item(menu: &nwg::Menu, text: &str) -> Built<nwg::MenuItem> {
    let mut v = nwg::MenuItem::default();
    nwg::MenuItem::builder()
        .text(text)
        .parent(menu)
        .build(&mut v)?;
    Ok(v)
}
