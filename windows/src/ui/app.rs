//! Window state and the reaction to every event.
use super::{
    form::{self, Form},
    guide::{guide, Found, Link},
    session::{Ended, Search, Session},
    settings::Settings,
    tray::{self, Tray},
    wave::Wave,
};
use air_relay::{audio::Controls, discovery, Memory};
use native_windows_gui::{self as nwg, Event::*};
use std::{
    cell::{Cell, RefCell},
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, Instant},
};

const SEARCH_INTERVAL: Duration = Duration::from_secs(4);

pub struct App {
    // Before `form`: its icon belongs to the window.
    tray: Tray,
    form: Form,
    memory: Option<Memory>,
    settings: Option<Settings>,
    controls: Arc<Controls>,
    muted: Cell<bool>,
    /// The user chose to type an address instead of using discovery.
    manual: Cell<bool>,
    /// The user, or a rejected connection, asked for the code although a phone is registered.
    asking: Cell<bool>,
    list_open: Cell<bool>,
    found: Cell<Found>,
    phones: RefCell<Vec<Ipv4Addr>>,
    wave: RefCell<Wave>,
    session: RefCell<Option<Session>>,
    search: RefCell<Option<Search>>,
    next_search: Cell<Instant>,
}

impl App {
    pub fn new(memory: Option<Memory>, settings: Option<Settings>) -> Result<Self, nwg::NwgError> {
        let form = Form::build()?;
        tray::decorate(&form.window);
        let app = Self {
            tray: Tray::new(form.window.handle),
            form,
            memory,
            settings,
            controls: Arc::default(),
            muted: Cell::new(false),
            manual: Cell::new(false),
            asking: Cell::new(false),
            list_open: Cell::new(false),
            found: Cell::new(Found::Searching),
            phones: RefCell::default(),
            wave: RefCell::default(),
            session: RefCell::new(None),
            search: RefCell::new(None),
            next_search: Cell::new(Instant::now()),
        };
        app.show_settings();
        Ok(app)
    }
    pub fn start(&self, in_tray: bool) {
        self.form.timer.start();
        if !in_tray || !self.tray.ensure() {
            tray::open(&self.form.window);
        }
    }
    pub fn reopen(&self) {
        // Task Manager may have changed the startup option meanwhile.
        self.show_settings();
        tray::reopen(&self.form.window);
    }
    pub fn window(&self) -> nwg::ControlHandle {
        self.form.window.handle
    }
    pub fn restore_tray_icon(&self) {
        self.tray.add();
    }

    pub fn on_event(&self, event: nwg::Event, data: &nwg::EventData, handle: nwg::ControlHandle) {
        let f = &self.form;
        if matches!(handle, nwg::ControlHandle::SystemTray(_)) {
            return self.on_tray(event);
        }
        match event {
            OnInit if handle == f.window.handle => self.show(Link::Idle),
            OnWindowClose => self.on_close(data),
            OnWindowMinimize if handle == f.window.handle => {
                if self.tray.ensure() {
                    f.window.set_visible(false);
                }
            }
            OnMenuItemSelected if handle == f.open.handle => self.reopen(),
            OnMenuItemSelected if handle == f.quit.handle => self.quit(),
            OnPaint if handle == f.canvas.handle => {
                let paint = data.on_paint();
                let ps = paint.begin_paint();
                self.wave.borrow().draw(ps.hdc);
                paint.end_paint(&ps);
            }
            OnButtonClick if handle == f.connect.handle => self.toggle(),
            OnButtonClick if handle == f.autostart.handle || handle == f.close_to_tray.handle => {
                self.save_settings();
            }
            OnButtonClick if handle == f.mute.handle => self.toggle_mute(),
            OnButtonClick if handle == f.reset.handle => {
                f.slider.set_pos(form::VOLUME_DEFAULT);
                self.apply_volume();
            }
            OnHorizontalScroll if handle == f.slider.handle => self.apply_volume(),
            OnTimerTick if handle == f.timer.handle => self.tick(),
            OnComboBoxDropdown if handle == f.phones.handle => self.list_open.set(true),
            OnComboBoxClosed if handle == f.phones.handle => self.list_open.set(false),
            OnComboxBoxSelection if handle == f.phones.handle => self.show(Link::Idle),
            _ if self.session.borrow().is_none() => self.on_idle_event(event, handle),
            _ => {}
        }
    }
    fn on_tray(&self, event: nwg::Event) {
        match event {
            OnMousePress(nwg::MousePressEvent::MousePressLeftUp) => {
                self.reopen();
            }
            OnContextMenu => {
                let (x, y) = nwg::GlobalCursor::position();
                self.form.menu.popup(x, y);
            }
            _ => {}
        }
    }
    /// Inputs that choose the next connection.
    fn on_idle_event(&self, event: nwg::Event, handle: nwg::ControlHandle) {
        let f = &self.form;
        match event {
            OnTextInput if handle == f.address.handle || handle == f.code.handle => {
                self.show(Link::Idle);
            }
            OnKeyEnter if f.address.focus() || f.code.focus() => self.toggle(),
            OnButtonClick if handle == f.edit.handle => self.toggle_manual(),
            OnButtonClick if handle == f.register.handle => self.toggle_code(),
            OnButtonClick if handle == f.forget.handle => self.forget(),
            OnButtonClick if handle == f.refresh.handle => self.search_again(),
            _ => {}
        }
    }

    fn registered(&self) -> bool {
        self.memory.as_ref().is_some_and(Memory::paired)
    }
    fn needs_code(&self) -> bool {
        self.asking.get() || !self.registered()
    }
    fn target(&self) -> Option<Ipv4Addr> {
        if self.manual.get() {
            air_relay::parse_address(&self.form.address.text())
        } else {
            let selected = self.form.phones.selection()?;
            self.phones.borrow().get(selected).copied()
        }
    }
    fn ready(&self) -> bool {
        self.target().is_some()
            && (!self.needs_code() || air_relay::valid_code(&self.form.code.text()))
    }

    fn show(&self, link: Link) {
        let f = &self.form;
        let idle = link == Link::Idle;
        let (manual, needs_code) = (self.manual.get(), self.needs_code());
        let registered = self.registered();
        let (title, text) = guide(
            link,
            manual,
            self.found.get(),
            self.phones.borrow().len(),
            self.target(),
            needs_code,
        );
        for (label, text) in [(&f.headline, title.as_str()), (&f.detail, text)] {
            if label.text() != text {
                label.set_text(text);
            }
        }
        f.phones.set_visible(!manual);
        f.address.set_visible(manual);
        f.refresh.set_visible(!manual);
        f.edit.set_text(if manual {
            "자동으로 찾기"
        } else {
            "직접 입력"
        });
        f.code.set_visible(needs_code);
        f.code_hint.set_visible(needs_code);
        f.no_code.set_visible(!needs_code);
        f.register.set_visible(registered);
        f.forget.set_visible(registered);
        f.register.set_text(if needs_code {
            "코드 없이"
        } else {
            "코드 입력"
        });
        for control in [&f.refresh, &f.edit, &f.register, &f.forget] {
            control.set_enabled(idle);
        }
        f.phones.set_enabled(idle);
        f.address.set_enabled(idle);
        f.code.set_enabled(idle);
        f.connect.set_text(if idle {
            "마이크 연결"
        } else {
            "연결 끊기"
        });
        f.connect.set_enabled(!idle || self.ready());
    }

    fn toggle(&self) {
        let f = &self.form;
        if let Some(active) = self.session.borrow().as_ref() {
            active.stop();
            f.connect.set_enabled(false);
            f.status.set_text("연결 해제 중…");
            return;
        }
        let Some(addr) = self.target().filter(|_| self.ready()) else {
            return;
        };
        self.search.take();
        let code = if self.needs_code() {
            f.code.text()
        } else {
            String::new()
        };
        f.code.set_text("");
        f.status.set_text("");
        let session = Session::start(addr.to_string(), code, self.controls.clone());
        self.session.replace(Some(session));
        self.show(Link::Connecting);
    }
    fn toggle_manual(&self) {
        let f = &self.form;
        let manual = !self.manual.get();
        if manual {
            let current = self.target().map(|v| v.to_string()).unwrap_or_default();
            f.address.set_text(&current);
        }
        self.manual.set(manual);
        self.show(Link::Idle);
        if manual {
            f.address.set_focus();
        }
    }
    fn toggle_code(&self) {
        let asking = !self.asking.get();
        self.asking.set(asking);
        self.form.code.set_text("");
        self.show(Link::Idle);
        if asking {
            self.form.code.set_focus();
        }
    }
    fn toggle_mute(&self) {
        let muted = !self.muted.get();
        self.muted.set(muted);
        self.controls.mute(muted);
        self.form.mute.set_text(if muted {
            "음소거 해제"
        } else {
            "음소거"
        });
    }
    fn apply_volume(&self) {
        let percent = self.form.slider.pos();
        self.controls.volume(percent);
        self.form.volume.set_text(&form::volume_text(percent));
    }
    fn forget(&self) {
        let f = &self.form;
        if self.memory.as_ref().is_some_and(|m| m.forget().is_ok()) {
            self.asking.set(false);
            f.code.set_text("");
            self.phones.borrow_mut().clear();
            f.phones.set_collection(vec![]);
            f.status
                .set_text("등록을 해제했습니다. 다음 연결에는 코드가 필요합니다.");
        } else {
            f.status
                .set_text("등록 해제 실패  ·  사용자 폴더 권한을 확인하세요.");
        }
        self.search_again();
    }
    fn search_again(&self) {
        self.search.take();
        self.found.set(Found::Searching);
        self.next_search.set(Instant::now());
        self.show(Link::Idle);
    }
    fn show_settings(&self) {
        let f = &self.form;
        for (check, on) in [
            (
                &f.autostart,
                self.settings.as_ref().map(Settings::autostart),
            ),
            (
                &f.close_to_tray,
                self.settings.as_ref().map(Settings::close_to_tray),
            ),
        ] {
            check.set_enabled(on.is_some());
            check.set_check_state(if on == Some(true) {
                nwg::CheckBoxState::Checked
            } else {
                nwg::CheckBoxState::Unchecked
            });
        }
    }
    fn save_settings(&self) {
        let f = &self.form;
        let Some(settings) = &self.settings else {
            return;
        };
        let checked = |v: &nwg::CheckBox| v.check_state() == nwg::CheckBoxState::Checked;
        let (autostart, close_to_tray) = (checked(&f.autostart), checked(&f.close_to_tray));
        let mut saved = Ok(());
        if autostart != settings.autostart() {
            saved = settings.set_autostart(autostart);
        }
        if close_to_tray != settings.close_to_tray() {
            saved = saved.and(settings.set_close_to_tray(close_to_tray));
        }
        if saved.is_err() {
            f.status.set_text("설정을 저장하지 못했습니다.");
            self.show_settings();
        }
    }
    fn on_close(&self, data: &nwg::EventData) {
        let keep = self.settings.as_ref().is_some_and(Settings::close_to_tray);
        if keep && self.tray.ensure() {
            if let nwg::EventData::OnWindowClose(close) = data {
                close.close(false);
            }
            self.form.window.set_visible(false);
        } else {
            self.quit();
        }
    }
    fn quit(&self) {
        self.session.take();
        self.search.take();
        self.tray.remove();
        nwg::stop_thread_dispatch();
    }

    fn tick(&self) {
        if self.session.borrow().is_some() {
            self.poll_session();
        } else if !self.list_open.get() && !self.manual.get() {
            self.poll_search();
        }
    }
    fn poll_session(&self) {
        let f = &self.form;
        let progress = match self.session.borrow_mut().as_mut() {
            Some(session) => session.poll(&mut self.wave.borrow_mut()),
            None => return,
        };
        if let Some(ended) = progress.ended {
            return self.finish(&ended);
        }
        for (label, text) in [
            (&f.status, &progress.status),
            (&f.clock, &progress.clock),
            (&f.peak, &progress.peak),
        ] {
            if let Some(text) = text {
                label.set_text(text);
            }
        }
        if progress.peak.is_some() {
            f.canvas.invalidate();
        }
        if progress.connected {
            self.asking.set(false);
            self.tray.set_tip("연결됨");
            self.show(Link::Connected);
        }
    }
    fn finish(&self, ended: &Ended) {
        let f = &self.form;
        self.session.take();
        if ended.code_rejected {
            self.asking.set(true);
        }
        self.tray.set_tip(&ended.message);
        f.status.set_text(&ended.message);
        f.clock.set_text(form::CLOCK_IDLE);
        f.peak.set_text(form::PEAK_IDLE);
        self.wave.take();
        f.canvas.invalidate();
        self.search_again();
    }
    fn poll_search(&self) {
        let result = match self.search.borrow().as_ref() {
            Some(job) => job.result(),
            None if Instant::now() < self.next_search.get() => return,
            None => None,
        };
        let Some(result) = result else {
            self.search.borrow_mut().get_or_insert_with(Search::start);
            return;
        };
        self.search.take();
        self.next_search.set(Instant::now() + SEARCH_INTERVAL);
        let current = self.target();
        let addresses = match result {
            Ok(result) => {
                self.found.set(if result.unconfirmed {
                    Found::Recent
                } else {
                    Found::Live
                });
                result.addresses
            }
            Err(msg) => {
                self.found.set(Found::Failed(msg));
                vec![]
            }
        };
        let list = &self.form.phones;
        if *self.phones.borrow() != addresses {
            list.set_collection(addresses.iter().map(ToString::to_string).collect());
        }
        list.set_selection(discovery::pick(current, &addresses));
        self.phones.replace(addresses);
        self.show(Link::Idle);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::settings::tests::Sandbox, *};
    #[test]
    fn hidden_window_validates_input_and_recovers_after_failure() {
        super::super::init().unwrap();
        let sandbox = Sandbox::new("app");
        let app = App::new(None, Some(sandbox.settings())).unwrap();
        let f = &app.form;
        let send = |event, handle| app.on_event(event, &nwg::EventData::NoData, handle);
        assert!(!f.window.visible());
        assert_eq!(
            (f.slider.range_min(), f.slider.pos(), f.slider.range_max()),
            (0, 100, 200)
        );
        let options = || {
            let s = sandbox.settings();
            (s.autostart(), s.close_to_tray())
        };
        assert_eq!(options(), (false, false));
        f.close_to_tray.set_check_state(nwg::CheckBoxState::Checked);
        send(OnButtonClick, f.close_to_tray.handle);
        assert_eq!(options(), (false, true));
        f.autostart.set_check_state(nwg::CheckBoxState::Checked);
        send(OnButtonClick, f.autostart.handle);
        assert_eq!(options(), (true, true));
        send(OnButtonClick, f.edit.handle);
        for (addr, code, usable) in [
            ("", "", false),
            ("8.8.8.8", "123456", false),
            ("192.168.0.10", "12345", false),
            ("192.168.0.10:49382", "123456", true),
        ] {
            f.address.set_text(addr);
            f.code.set_text(code);
            send(OnTextInput, f.address.handle);
            assert_eq!(f.connect.enabled(), usable, "{addr}");
        }
        // The library rejects loopback before opening any network or audio device.
        app.session.replace(Some(Session::start(
            "127.0.0.1".into(),
            "123456".into(),
            app.controls.clone(),
        )));
        app.show(Link::Connecting);
        assert_eq!(f.connect.text(), "연결 끊기");
        let until = Instant::now() + Duration::from_secs(2);
        while !f.status.text().starts_with("연결 종료") {
            send(OnTimerTick, f.timer.handle);
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(f.connect.text(), "마이크 연결");
        assert!(f.connect.enabled());
    }
}
