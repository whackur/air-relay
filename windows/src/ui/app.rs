//! Window state and the reaction to every event.
use super::{
    form::{self, Built, Form},
    guide::{guide, Found, Link},
    hotkey::MuteKey,
    log::Log,
    notice::Notice,
    options::Options,
    reconnect::{Call, Next},
    session::{Peak, Search, Session},
    settings::Settings,
    text::{fill, Language, Text},
    tray::{self, Tray},
    tray_menu::TrayMenu,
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

const PEAK_IDLE: &str = "—";
const SEARCH_INTERVAL: Duration = Duration::from_secs(4);

pub struct App {
    // Before `form`: its icon belongs to the window.
    tray: Tray,
    menu: RefCell<TrayMenu>,
    // Before `form`: owned by its window.
    options: Options,
    form: Form,
    text: Cell<&'static Text>,
    link: Cell<Link>,
    notice: RefCell<Notice>,
    log: Log,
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
    /// Outlives its sessions while an interrupted connection is being restored.
    call: RefCell<Option<Call>>,
    session: RefCell<Option<Session>>,
    search: RefCell<Option<Search>>,
    next_search: Cell<Instant>,
}

impl App {
    pub fn new(memory: Option<Memory>, settings: Option<Settings>) -> Built<Self> {
        let form = Form::build()?;
        let options = Options::build(&form.window)?;
        tray::decorate(&form.window);
        tray::decorate(&options.window);
        let text = Language::System.text();
        let app = Self {
            tray: Tray::new(form.window.handle),
            menu: RefCell::new(TrayMenu::build(&form.window, text)?),
            options,
            form,
            text: Cell::new(text),
            link: Cell::new(Link::Idle),
            notice: RefCell::default(),
            log: Log::new(memory.as_ref()),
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
            call: RefCell::new(None),
            session: RefCell::new(None),
            search: RefCell::new(None),
            next_search: Cell::new(Instant::now()),
        };
        app.translate()?;
        app.show_settings();
        let denoise = app.settings.as_ref().is_some_and(Settings::noise_removal);
        app.form.noise.set_check_state(state(denoise));
        app.controls.denoise(denoise);
        Ok(app)
    }
    pub fn start(&self, in_tray: bool) {
        self.form.timer.start();
        if !self.mute_key().register(self.form.window.handle) {
            self.notify(Notice::KeyTaken);
        }
        if !in_tray || !self.tray.ensure() {
            tray::open(&self.form.window);
        }
    }
    pub fn reopen(&self) {
        // Task Manager may have changed the startup option meanwhile.
        self.show_settings();
        tray::reopen(&self.form.window);
    }
    pub fn windows(&self) -> [nwg::ControlHandle; 2] {
        [self.form.window.handle, self.options.window.handle]
    }
    pub fn restore_tray_icon(&self) {
        self.tray.add();
    }

    pub fn on_event(&self, event: nwg::Event, data: &nwg::EventData, handle: nwg::ControlHandle) {
        let (f, o) = (&self.form, &self.options);
        if matches!(handle, nwg::ControlHandle::SystemTray(_)) {
            return self.on_tray(event);
        }
        match event {
            OnInit if handle == f.window.handle => self.show(Link::Idle),
            OnWindowClose if handle == f.window.handle => self.on_close(data),
            OnWindowMinimize if handle == f.window.handle => {
                if self.tray.ensure() {
                    self.hide();
                }
            }
            OnMenuItemSelected => self.on_menu(handle),
            OnPaint if handle == f.canvas.handle => {
                let paint = data.on_paint();
                let ps = paint.begin_paint();
                self.wave.borrow().draw(ps.hdc);
                paint.end_paint(&ps);
            }
            OnButtonClick if handle == f.connect.handle => self.toggle(),
            OnButtonClick if handle == f.settings.handle => {
                self.show_settings();
                self.options.open(&f.window);
            }
            OnButtonClick if handle == o.close.handle => o.window.set_visible(false),
            OnButtonClick if handle == o.autostart.handle || handle == o.close_to_tray.handle => {
                self.save_settings();
            }
            OnComboxBoxSelection if handle == o.language.handle => self.choose_language(),
            OnComboxBoxSelection if handle == o.mute_key.handle => self.choose_mute_key(),
            OnButtonClick if handle == f.noise.handle => self.toggle_noise(),
            OnButtonClick if handle == f.mute.handle => self.toggle_mute(),
            OnButtonClick if handle == f.reset.handle => {
                f.slider.set_pos(air_relay::audio::DEFAULT_VOLUME_PERCENT);
                self.apply_volume();
            }
            OnHorizontalScroll if handle == f.slider.handle => self.apply_volume(),
            OnTimerTick if handle == f.timer.handle => self.tick(),
            OnComboBoxDropdown if handle == f.phones.handle => self.list_open.set(true),
            OnComboBoxClosed if handle == f.phones.handle => self.list_open.set(false),
            OnComboxBoxSelection if handle == f.phones.handle => self.show(Link::Idle),
            _ if self.link.get() == Link::Idle => self.on_idle_event(event, handle),
            _ => {}
        }
    }
    fn on_tray(&self, event: nwg::Event) {
        match event {
            OnMousePress(nwg::MousePressEvent::MousePressLeftUp) | OnTrayNotificationUserClose => {
                self.reopen();
            }
            OnContextMenu => self.menu.borrow().popup(),
            OnTrayNotificationShow => self.log.write("notification shown"),
            _ => {}
        }
    }
    fn on_menu(&self, handle: nwg::ControlHandle) {
        let (open, quit) = {
            let menu = self.menu.borrow();
            (menu.open.handle, menu.quit.handle)
        };
        if handle == open {
            self.reopen();
        } else if handle == quit {
            self.quit();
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
        self.link.set(link);
        let (f, t) = (&self.form, self.text.get());
        let idle = link == Link::Idle;
        let (manual, needs_code) = (self.manual.get(), self.needs_code());
        let registered = self.registered();
        let (title, text) = guide(
            t,
            link,
            manual,
            self.found.get(),
            self.phones.borrow().len(),
            self.call
                .borrow()
                .as_ref()
                .map(|call| call.addr)
                .or_else(|| self.target()),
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
        f.edit.set_text(if manual { t.auto } else { t.manual });
        f.code.set_visible(needs_code);
        f.code_hint.set_visible(needs_code);
        f.no_code.set_visible(!needs_code);
        f.register.set_visible(registered);
        f.forget.set_visible(registered);
        f.register
            .set_text(if needs_code { t.code_hide } else { t.code_show });
        for control in [&f.refresh, &f.edit, &f.register, &f.forget] {
            control.set_enabled(idle);
        }
        f.phones.set_enabled(idle);
        f.address.set_enabled(idle);
        f.code.set_enabled(idle);
        f.connect
            .set_text(if idle { t.connect } else { t.disconnect });
        let stopping = *self.notice.borrow() == Notice::Disconnecting;
        f.connect
            .set_enabled(if idle { self.ready() } else { !stopping });
        self.show_tip();
    }

    fn toggle(&self) {
        let f = &self.form;
        let interrupted = self.call.take().is_some();
        if let Some(active) = self.session.borrow().as_ref() {
            active.stop();
            f.connect.set_enabled(false);
            self.notify(Notice::Disconnecting);
            return;
        }
        if interrupted {
            self.notify(Notice::Disconnected);
            return self.search_again();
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
        self.notify(Notice::None);
        self.call
            .replace(Some(Call::new(addr, code.clone(), Instant::now())));
        self.dial(addr, code);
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
    pub fn toggle_mute(&self) {
        let muted = !self.muted.get();
        self.muted.set(muted);
        self.controls.mute(muted);
        self.show_mute();
    }
    fn toggle_noise(&self) {
        let on = checked(&self.form.noise);
        self.controls.denoise(on);
        if let Some(Err(_)) = self.settings.as_ref().map(|s| s.set_noise_removal(on)) {
            self.notify(Notice::SettingsFailed);
        }
    }
    fn apply_volume(&self) {
        let percent = self.form.slider.pos();
        self.controls.volume(percent);
        self.form.show_volume(self.text.get(), percent);
    }
    fn forget(&self) {
        let f = &self.form;
        if self.memory.as_ref().is_some_and(|m| m.forget().is_ok()) {
            self.asking.set(false);
            f.code.set_text("");
            self.phones.borrow_mut().clear();
            f.phones.set_collection(vec![]);
            self.notify(Notice::Forgotten);
        } else {
            self.notify(Notice::ForgetFailed);
        }
        self.search_again();
    }
    fn search_again(&self) {
        self.search.take();
        self.found.set(Found::Searching);
        self.next_search.set(Instant::now());
        self.show(Link::Idle);
    }
    fn notify(&self, notice: Notice) {
        self.form.status.set_text(&notice.text(self.text.get()));
        self.notice.replace(notice);
    }
    fn show_tip(&self) {
        let (t, notice) = (self.text.get(), self.notice.borrow());
        let mut tip = match self.link.get() {
            Link::Idle if notice.ended() => notice.text(t),
            Link::Idle => t.idle.into(),
            Link::Connecting => t.connecting.into(),
            Link::Connected => notice.text(t),
            Link::Reconnecting => t.reconnecting.into(),
        };
        if self.muted.get() {
            tip = format!("{}  ·  {tip}", t.muted);
        }
        self.tray.set_tip(&tip);
    }
    fn show_mute(&self) {
        let t = self.text.get();
        self.form
            .mute
            .set_text(if self.muted.get() { t.unmute } else { t.mute });
        self.tray.set_muted(self.muted.get());
        self.show_tip();
    }
    fn show_peak(&self, peak: &Peak) {
        let t = self.text.get();
        let db = if peak.db.is_finite() {
            format!("{:.1}", peak.db)
        } else {
            "−∞".into()
        };
        let mut text = fill(t.peak, db);
        if peak.clipping {
            text = format!("{text}  ·  {}", t.clipping);
        }
        self.form.peak.set_text(&text);
    }
    fn choose_language(&self) {
        let (Some(settings), Some(language)) = (&self.settings, self.options.selected_language())
        else {
            return;
        };
        let saved = settings.set_language(language);
        if saved
            .and(self.translate().map_err(std::io::Error::other))
            .is_err()
        {
            self.notify(Notice::SettingsFailed);
        }
    }
    fn mute_key(&self) -> MuteKey {
        let stored = self.settings.as_ref().map(Settings::mute_key);
        stored.unwrap_or_default()
    }
    fn choose_mute_key(&self) {
        let (Some(settings), Some(key)) = (&self.settings, self.options.selected_mute_key()) else {
            return;
        };
        let window = self.form.window.handle;
        let failure = if !key.register(window) {
            Notice::KeyTaken
        } else if settings.set_mute_key(key).is_err() {
            Notice::SettingsFailed
        } else {
            return;
        };
        self.mute_key().register(window);
        self.options.show_mute_key(self.mute_key());
        self.notify(failure);
    }
    /// Shows the stored language everywhere, whatever is going on.
    fn translate(&self) -> Built<()> {
        let language = self.settings.as_ref().map(Settings::language);
        let t = language.unwrap_or_default().text();
        self.text.set(t);
        self.form.translate(t)?;
        self.options
            .translate(t, language.unwrap_or_default(), self.mute_key())?;
        self.menu.replace(TrayMenu::build(&self.form.window, t)?);
        self.form.show_volume(t, self.form.slider.pos());
        self.form.peak.set_text(&fill(t.peak, PEAK_IDLE));
        self.show_mute();
        self.form.status.set_text(&self.notice.borrow().text(t));
        self.show(self.link.get());
        Ok(())
    }
    fn show_settings(&self) {
        let f = &self.options;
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
            check.set_check_state(state(on == Some(true)));
        }
    }
    fn save_settings(&self) {
        let f = &self.options;
        let Some(settings) = &self.settings else {
            return;
        };
        let (autostart, close_to_tray) = (checked(&f.autostart), checked(&f.close_to_tray));
        let mut saved = Ok(());
        if autostart != settings.autostart() {
            saved = settings.set_autostart(autostart);
        }
        if close_to_tray != settings.close_to_tray() {
            saved = saved.and(settings.set_close_to_tray(close_to_tray));
        }
        if saved.is_err() {
            self.notify(Notice::SettingsFailed);
            self.show_settings();
        }
    }
    fn on_close(&self, data: &nwg::EventData) {
        let keep = self.settings.as_ref().is_some_and(Settings::close_to_tray);
        if keep && self.tray.ensure() {
            if let nwg::EventData::OnWindowClose(close) = data {
                close.close(false);
            }
            self.hide();
        } else {
            self.quit();
        }
    }
    fn hide(&self) {
        // Hiding an owner leaves its owned windows on the screen.
        self.options.window.set_visible(false);
        self.form.window.set_visible(false);
    }
    fn quit(&self) {
        self.call.take();
        self.session.take();
        self.search.take();
        self.tray.remove();
        nwg::stop_thread_dispatch();
    }

    fn tick(&self) {
        let news =
            (self.call.borrow_mut().as_mut()).is_some_and(|call| call.loss_is_news(Instant::now()));
        if news {
            self.announce(self.text.get().connection_lost_retrying);
        }
        if self.session.borrow().is_some() {
            self.poll_session();
        } else if self.call.borrow().is_some() {
            self.poll_call();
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
            return self.finish(ended);
        }
        if let Some(clock) = progress.clock {
            f.clock.set_text(&clock);
        }
        if let Some(peak) = progress.peak {
            self.show_peak(&peak);
            f.canvas.invalidate();
        }
        if let Some(live) = progress.live {
            self.asking.set(false);
            self.notify(live);
            self.show(Link::Connected);
            self.log.write("connected");
            let restored = self.call.borrow_mut().as_mut().is_some_and(Call::live);
            if restored {
                self.announce(self.text.get().reconnected);
            }
        }
    }
    fn finish(&self, ended: Notice) {
        let f = &self.form;
        self.log
            .write(&format!("ended after {}: {ended:?}", f.clock.text()));
        self.session.take();
        f.clock.set_text(form::CLOCK_IDLE);
        f.peak.set_text(&fill(self.text.get().peak, PEAK_IDLE));
        self.wave.take();
        f.canvas.invalidate();
        let registered = self.registered();
        let next = match self.call.borrow_mut().as_mut() {
            Some(call) => call.ended(ended, Instant::now(), registered),
            None => Next::End(ended),
        };
        match next {
            Next::Retry => {
                self.notify(Notice::None);
                self.show(Link::Reconnecting);
            }
            Next::End(notice) => {
                if matches!(notice, Notice::Failed(problem) if problem.code_rejected()) {
                    self.asking.set(true);
                }
                // The user's own disconnect has already taken the call.
                if self.call.take().is_some_and(|call| call.was_live()) {
                    self.announce(&notice.text(self.text.get()));
                }
                self.notify(notice);
                self.search_again();
            }
        }
    }
    /// Tells a user who is looking at something else.
    fn announce(&self, text: &str) {
        if tray::in_front(&self.form.window) {
            self.log.write("notification skipped, window in front");
        } else {
            self.log.write("notification sent");
            self.tray.announce(text);
        }
    }
    /// Searches before each attempt because the phone may return with another address.
    fn poll_call(&self) {
        let found = {
            let mut search = self.search.borrow_mut();
            if !self
                .call
                .borrow()
                .as_ref()
                .is_some_and(|c| c.due(Instant::now()))
            {
                return;
            }
            let Some(result) = search.get_or_insert_with(Search::start).result() else {
                return;
            };
            search.take();
            result
        };
        let next = self.call.borrow_mut().as_mut().map(|call| {
            if let Ok(found) = found {
                call.follow(&found);
            }
            (call.addr, call.code.clone())
        });
        if let Some((addr, code)) = next {
            self.dial(addr, code);
        }
    }
    fn dial(&self, addr: Ipv4Addr, code: String) {
        let session = Session::start(addr.to_string(), code, self.controls.clone());
        self.session.replace(Some(session));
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

fn checked(v: &nwg::CheckBox) -> bool {
    v.check_state() == nwg::CheckBoxState::Checked
}
fn state(on: bool) -> nwg::CheckBoxState {
    if on {
        nwg::CheckBoxState::Checked
    } else {
        nwg::CheckBoxState::Unchecked
    }
}

#[cfg(test)]
mod tests {
    use super::{super::settings::tests::Sandbox, *};
    #[test]
    fn hidden_window_validates_input_and_recovers_after_failure() {
        super::super::init().unwrap();
        let sandbox = Sandbox::new("app");
        sandbox.settings().set_language(Language::Korean).unwrap();
        let app = App::new(None, Some(sandbox.settings())).unwrap();
        let (f, o) = (&app.form, &app.options);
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
        o.close_to_tray.set_check_state(nwg::CheckBoxState::Checked);
        send(OnButtonClick, o.close_to_tray.handle);
        assert_eq!(options(), (false, true));
        o.autostart.set_check_state(nwg::CheckBoxState::Checked);
        send(OnButtonClick, o.autostart.handle);
        assert_eq!(options(), (true, true));
        f.noise.set_check_state(nwg::CheckBoxState::Checked);
        send(OnButtonClick, f.noise.handle);
        assert!(sandbox.settings().noise_removal());
        let restarted = App::new(None, Some(sandbox.settings())).unwrap();
        assert!(checked(&restarted.form.noise));
        drop(restarted);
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
        let korean = Language::Korean.text();
        assert_eq!(f.connect.text(), korean.disconnect);
        let until = Instant::now() + Duration::from_secs(2);
        while !f.status.text().starts_with(&fill(korean.ended, "")) {
            send(OnTimerTick, f.timer.handle);
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(f.connect.text(), korean.connect);
        assert!(f.connect.enabled());

        // An interrupted connection keeps the inputs locked and can be given up.
        let mut call = Call::new(Ipv4Addr::LOCALHOST, String::new(), Instant::now());
        call.live();
        app.call.replace(Some(call));
        app.finish(Notice::Failed(air_relay::Problem::ConnectionLost));
        assert!(app.link.get() == Link::Reconnecting);
        assert!(f.connect.enabled() && !f.edit.enabled());
        send(OnButtonClick, f.connect.handle);
        assert!(app.link.get() == Link::Idle && app.call.borrow().is_none());
        app.toggle_mute();
        assert_eq!(f.mute.text(), korean.unmute);
        app.toggle_mute();
        app.notify(Notice::Failed(air_relay::Problem::BadAddress));

        // A language change reaches fixed texts and the message already on screen.
        o.language.set_selection(Some(2));
        send(OnComboxBoxSelection, o.language.handle);
        let t = Language::English.text();
        assert_eq!(sandbox.settings().language(), Language::English);
        assert_eq!(f.connect.text(), t.connect);
        assert_eq!(f.window.text(), t.title);
        assert_eq!(f.status.text(), fill(t.ended, t.bad_address));
        assert_eq!(o.language.selection(), Some(2));
    }
}
