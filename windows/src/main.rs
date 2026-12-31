#![windows_subsystem = "windows"]
mod tray;
mod wave;
use air_relay::{discovery, Controls, Level};
use native_windows_gui::{self as nwg, Event::*};
use std::{
    cell::{Cell, RefCell},
    net::Ipv4Addr,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use tray::Tray;
use wave::{elapsed, Wave};

type Results = Result<discovery::Results, &'static str>;
struct Search {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Results>,
}
impl Search {
    fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let _ = tx.send(discovery::discover(&flag));
        });
        Self { cancel, rx }
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum Update {
    Live(Instant, String),
    Done(String),
}
struct Session {
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<Update>,
    meter: rtrb::Consumer<Level>,
    started: Option<Instant>,
    clipped: Option<Instant>,
    seconds: Option<u64>,
}
impl Session {
    fn start(addr: String, pin: String, controls: Arc<Controls>) -> Self {
        let (render, meter) = air_relay::monitor(controls);
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let result = air_relay::receive_with_monitor(
                &addr,
                &pin,
                flag.clone(),
                |msg| {
                    let _ = tx.send(Update::Live(Instant::now(), msg.to_owned()));
                },
                render,
            );
            let msg = match result {
                Err(e) if !flag.load(Ordering::Relaxed) => format!("연결 종료  ·  {e}"),
                _ => "연결을 끊었습니다.".into(),
            };
            let _ = tx.send(Update::Done(msg));
        });
        Self {
            stop,
            rx,
            meter,
            started: None,
            clipped: None,
            seconds: None,
        }
    }
    fn tick(
        &mut self,
        wave: &mut Wave,
        state: &nwg::Label,
        clock: &nwg::Label,
        peak: &nwg::Label,
        canvas: &nwg::ExternCanvas,
    ) -> Option<String> {
        loop {
            match self.rx.try_recv() {
                Ok(Update::Live(now, msg)) => {
                    self.started = Some(now);
                    if !self.stop.load(Ordering::Relaxed) {
                        state.set_text(&msg);
                    }
                }
                Ok(Update::Done(msg)) => return Some(msg),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Some("수신 작업이 중단되었습니다.".into())
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        let start = self.started?;
        let secs = start.elapsed().as_secs();
        if self.seconds != Some(secs) {
            clock.set_text(&elapsed(secs));
            self.seconds = Some(secs);
        }
        let mut db = f32::NEG_INFINITY;
        let mut changed = false;
        while let Ok(level) = self.meter.pop() {
            changed = true;
            wave.push(level);
            db = db.max(level.dbfs());
            if level.clipped {
                self.clipped = Some(Instant::now());
            }
        }
        if changed {
            canvas.invalidate();
            let text = if db.is_finite() {
                format!("{db:.1}")
            } else {
                "−∞".into()
            };
            let warning = if self
                .clipped
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                "  ·  클리핑"
            } else {
                ""
            };
            peak.set_text(&format!("피크  {text} dBFS{warning}"));
        }
        None
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Found {
    Searching,
    Live,
    /// Nothing answered; the list only holds the last address that worked.
    Recent,
    Failed(&'static str),
}
#[derive(Clone, Copy, PartialEq)]
enum Link {
    Idle,
    Connecting,
    Connected,
}

/// A pasted `ip:port` is accepted because the port is fixed and never asked for.
fn address(text: &str) -> Option<Ipv4Addr> {
    let host = text.trim().split(':').next()?;
    host.parse()
        .ok()
        .filter(|ip: &Ipv4Addr| ip.is_private() || (cfg!(test) && ip.is_loopback()))
}

/// Headline and the single next thing to do.
fn guide(
    link: Link,
    manual: bool,
    found: Found,
    count: usize,
    target: Option<Ipv4Addr>,
    needs_code: bool,
) -> (String, &'static str) {
    let ip = target.map(|v| v.to_string()).unwrap_or_default();
    match link {
        Link::Connecting => return ("연결하는 중…".into(), "잠시만 기다려 주세요."),
        Link::Connected => {
            return (
                format!("연결됨  ·  {ip}"),
                "브라우저나 통화 앱에서 마이크로 Air Relay를 선택하세요.",
            )
        }
        Link::Idle => {}
    }
    let act = if needs_code {
        "휴대폰 화면에 보이는 6자리 연결 코드를 입력하세요."
    } else {
        "입력할 것이 없습니다. 바로 마이크 연결을 누르세요."
    };
    const OPEN_PHONE: &str = "휴대폰에서 Air Relay를 열고 시작을 누르면 자동으로 찾습니다.";
    if manual {
        return (
            "주소 직접 입력  ·  포트 번호 불필요".into(),
            if target.is_none() {
                "휴대폰 화면에 보이는 주소만 입력하세요."
            } else if needs_code {
                act
            } else {
                "마이크 연결을 누르세요."
            },
        );
    }
    match found {
        Found::Searching => ("휴대폰을 찾는 중…".into(), OPEN_PHONE),
        Found::Failed(why) => (
            why.into(),
            "PC의 Wi-Fi 연결을 확인하거나 직접 입력을 누르세요.",
        ),
        Found::Recent => ("휴대폰이 아직 응답하지 않습니다".into(), OPEN_PHONE),
        Found::Live if count == 0 => ("휴대폰을 찾지 못했습니다".into(), OPEN_PHONE),
        Found::Live if target.is_none() => (
            format!("휴대폰 {count}대를 찾았습니다"),
            "목록에서 휴대폰 화면의 주소와 같은 것을 고르세요.",
        ),
        Found::Live => ("휴대폰을 찾았습니다".into(), act),
    }
}

fn main() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family("Malgun Gothic")?;
    let mut win = nwg::Window::default();
    nwg::Window::builder()
        .title("Air Relay  ·  Wi-Fi 마이크")
        .size((648, 552))
        .flags(
            nwg::WindowFlags::WINDOW
                | nwg::WindowFlags::MINIMIZE_BOX
                | if cfg!(test) {
                    nwg::WindowFlags::empty()
                } else {
                    nwg::WindowFlags::VISIBLE
                },
        )
        .build(&mut win)?;
    let label = |x, y, w, h, text: &str| -> Result<nwg::Label, nwg::NwgError> {
        let mut v = nwg::Label::default();
        nwg::Label::builder()
            .parent(&win)
            .position((x, y))
            .size((w, h))
            .text(text)
            .build(&mut v)?;
        Ok(v)
    };
    let button = |x, y, w, h, text: &str| -> Result<nwg::Button, nwg::NwgError> {
        let mut v = nwg::Button::default();
        nwg::Button::builder()
            .parent(&win)
            .position((x, y))
            .size((w, h))
            .text(text)
            .build(&mut v)?;
        Ok(v)
    };
    let mut large = nwg::Font::default();
    nwg::Font::builder()
        .family("Malgun Gothic")
        .size(28)
        .weight(700)
        .build(&mut large)?;
    let headline = label(24, 16, 480, 34, "")?;
    headline.set_font(Some(&large));
    let refresh = button(516, 14, 108, 36, "다시 찾기")?;
    let detail = label(24, 54, 600, 26, "")?;

    let _phone = label(24, 101, 100, 26, "휴대폰 주소")?;
    let mut list = nwg::ComboBox::<String>::default();
    nwg::ComboBox::builder()
        .parent(&win)
        .position((130, 97))
        .size((258, 180))
        .build(&mut list)?;
    let mut ip = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(&win)
        .position((130, 97))
        .size((258, 30))
        .placeholder_text(Some("예: 192.168.0.12"))
        .build(&mut ip)?;
    let edit = button(402, 94, 222, 36, "")?;

    let _pin = label(24, 149, 100, 26, "연결 코드")?;
    let no_code = label(130, 149, 262, 26, "필요 없음  ·  등록된 휴대폰")?;
    let mut code = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(&win)
        .position((130, 145))
        .size((110, 30))
        .limit(6)
        .password(Some('●'))
        .build(&mut code)?;
    let code_hint = label(250, 149, 146, 26, "휴대폰의 6자리")?;
    let register = button(402, 142, 108, 36, "")?;
    let forget = button(516, 142, 108, 36, "등록 해제")?;

    let connect = button(24, 192, 600, 44, "마이크 연결")?;
    let state = label(24, 248, 486, 48, "")?;
    let clock = label(524, 248, 100, 24, "00:00:00")?;
    let _title = label(24, 300, 300, 24, "출력 파형  ·  최근 3초")?;
    let peak = label(345, 300, 279, 24, "피크  — dBFS")?;
    let mut canvas = nwg::ExternCanvas::default();
    nwg::ExternCanvas::builder()
        .parent(Some(&win))
        .position((24, 328))
        .size((wave::W as i32, wave::H as i32))
        .build(&mut canvas)?;
    let volume = label(24, 466, 160, 26, "출력 음량  100%")?;
    let _range = label(190, 466, 434, 26, "빨간 파형이 보이면 음량을 낮추세요.")?;
    let mut slider = nwg::TrackBar::default();
    nwg::TrackBar::builder()
        .parent(&win)
        .position((19, 500))
        .size((338, 34))
        .flags(
            nwg::TrackBarFlags::VISIBLE
                | nwg::TrackBarFlags::TAB_STOP
                | nwg::TrackBarFlags::NO_TICK,
        )
        .range(Some(0..200))
        .pos(Some(100))
        .build(&mut slider)?;
    let reset = button(368, 496, 119, 36, "100% 복원")?;
    let mute = button(499, 496, 125, 36, "음소거")?;
    let memory = if cfg!(test) {
        None
    } else {
        air_relay::Memory::current().ok()
    };
    let mut timer = nwg::AnimationTimer::default();
    nwg::AnimationTimer::builder()
        .parent(&win)
        .interval(Duration::from_millis(40))
        .active(!cfg!(test))
        .build(&mut timer)?;
    let mut menu = nwg::Menu::default();
    nwg::Menu::builder()
        .popup(true)
        .parent(&win)
        .build(&mut menu)?;
    let item = |text: &str| -> Result<nwg::MenuItem, nwg::NwgError> {
        let mut v = nwg::MenuItem::default();
        nwg::MenuItem::builder()
            .text(text)
            .parent(&menu)
            .build(&mut v)?;
        Ok(v)
    };
    let open = item("열기")?;
    let quit = item("종료")?;
    tray::decorate(&win);
    let win = Rc::new(win);
    let tray = Rc::new(Tray::new(win.handle));
    #[cfg(not(test))]
    let (window, icon) = (win.handle, tray.clone());
    let controls = Arc::new(Controls::default());
    let muted = Cell::new(false);
    // The user chose to type an address instead of using discovery.
    let manual = Cell::new(false);
    // The user, or a rejected connection, asked for the code although a phone is registered.
    let asking = Cell::new(false);
    let found = Cell::new(Found::Searching);
    let phones = RefCell::new(Vec::<Ipv4Addr>::new());
    let wave = RefCell::new(Wave::default());
    let session = RefCell::new(None::<Session>);
    let search = RefCell::new(None::<Search>);
    let next = Cell::new(Instant::now());
    let opened = Cell::new(false);
    #[cfg(test)]
    assert!(!win.visible());
    #[cfg(test)]
    assert_eq!(
        (slider.range_min(), slider.pos(), slider.range_max()),
        (0, 100, 200)
    );
    #[cfg(test)]
    let (ip, code, connect, state) = (Rc::new(ip), Rc::new(code), Rc::new(connect), Rc::new(state));
    #[cfg(test)]
    let (test_ip, test_code, test_connect, status) =
        (ip.clone(), code.clone(), connect.clone(), state.clone());
    #[cfg(test)]
    let (tick_id, edit_id) = (timer.handle, edit.handle);
    let handler = move |event, data: nwg::EventData, handle: nwg::ControlHandle| {
        let needs_code = || asking.get() || !memory.as_ref().is_some_and(air_relay::Memory::paired);
        let target = || {
            if manual.get() {
                address(&ip.text())
            } else {
                list.selection()
                    .and_then(|i| phones.borrow().get(i).copied())
            }
        };
        let ready = || {
            let pin = code.text();
            target().is_some()
                && (!needs_code() || (pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit())))
        };
        let view = |link: Link| {
            let idle = link == Link::Idle;
            let (manual, needs_code) = (manual.get(), needs_code());
            let registered = memory.as_ref().is_some_and(air_relay::Memory::paired);
            let (title, text) = guide(
                link,
                manual,
                found.get(),
                phones.borrow().len(),
                target(),
                needs_code,
            );
            for (label, text) in [(&headline, title.as_str()), (&detail, text)] {
                if label.text() != text {
                    label.set_text(text);
                }
            }
            list.set_visible(!manual);
            ip.set_visible(manual);
            refresh.set_visible(!manual);
            edit.set_text(if manual {
                "자동으로 찾기"
            } else {
                "직접 입력"
            });
            code.set_visible(needs_code);
            code_hint.set_visible(needs_code);
            no_code.set_visible(!needs_code);
            register.set_visible(registered);
            forget.set_visible(registered);
            register.set_text(if needs_code {
                "코드 없이"
            } else {
                "코드 입력"
            });
            for control in [&refresh, &edit, &register, &forget] {
                control.set_enabled(idle);
            }
            list.set_enabled(idle);
            ip.set_enabled(idle);
            code.set_enabled(idle);
            connect.set_text(if idle {
                "마이크 연결"
            } else {
                "연결 끊기"
            });
            connect.set_enabled(!idle || ready());
        };
        let toggle = || {
            if let Some(active) = session.borrow().as_ref() {
                active.stop.store(true, Ordering::Relaxed);
                connect.set_enabled(false);
                state.set_text("연결 해제 중…");
                return;
            }
            let Some(addr) = target().filter(|_| ready()) else {
                return;
            };
            search.take();
            let pin = if needs_code() {
                code.text()
            } else {
                String::new()
            };
            code.set_text("");
            state.set_text("");
            session.replace(Some(Session::start(
                addr.to_string(),
                pin,
                controls.clone(),
            )));
            view(Link::Connecting);
        };
        match event {
            OnInit if handle == win.handle => view(Link::Idle),
            OnWindowClose => {
                session.take();
                search.take();
                tray.remove();
                nwg::stop_thread_dispatch();
            }
            OnWindowMinimize if handle == win.handle => {
                if tray.ensure() {
                    win.set_visible(false);
                }
            }
            OnMousePress(nwg::MousePressEvent::MousePressLeftUp)
                if matches!(handle, nwg::ControlHandle::SystemTray(_)) =>
            {
                tray::reopen(&win);
            }
            OnContextMenu if matches!(handle, nwg::ControlHandle::SystemTray(_)) => {
                let (x, y) = nwg::GlobalCursor::position();
                menu.popup(x, y);
            }
            OnMenuItemSelected if handle == open.handle => tray::reopen(&win),
            OnMenuItemSelected if handle == quit.handle => win.close(),
            OnPaint if handle == canvas.handle => {
                let paint = data.on_paint();
                let ps = paint.begin_paint();
                wave.borrow().draw(ps.hdc);
                paint.end_paint(&ps);
            }
            OnTextInput
                if (handle == ip.handle || handle == code.handle) && session.borrow().is_none() =>
            {
                view(Link::Idle);
            }
            OnKeyEnter if (ip.focus() || code.focus()) && session.borrow().is_none() => toggle(),
            OnComboBoxDropdown if handle == list.handle => opened.set(true),
            OnComboBoxClosed if handle == list.handle => opened.set(false),
            OnComboxBoxSelection if handle == list.handle => view(Link::Idle),
            OnButtonClick if handle == edit.handle && session.borrow().is_none() => {
                if !manual.get() {
                    let current = target().map(|v| v.to_string()).unwrap_or_default();
                    ip.set_text(&current);
                }
                manual.set(!manual.get());
                view(Link::Idle);
                if manual.get() {
                    ip.set_focus();
                }
            }
            OnButtonClick if handle == register.handle && session.borrow().is_none() => {
                asking.set(!asking.get());
                code.set_text("");
                view(Link::Idle);
                if asking.get() {
                    code.set_focus();
                }
            }
            OnButtonClick if handle == forget.handle && session.borrow().is_none() => {
                search.take();
                if memory.as_ref().is_some_and(|s| s.forget().is_ok()) {
                    asking.set(false);
                    code.set_text("");
                    phones.borrow_mut().clear();
                    list.set_collection(vec![]);
                    state.set_text("등록을 해제했습니다. 다음 연결에는 코드가 필요합니다.");
                } else {
                    state.set_text("등록 해제 실패  ·  사용자 폴더 권한을 확인하세요.");
                }
                found.set(Found::Searching);
                next.set(Instant::now());
                view(Link::Idle);
            }
            OnButtonClick if handle == refresh.handle && session.borrow().is_none() => {
                search.take();
                next.set(Instant::now());
                found.set(Found::Searching);
                view(Link::Idle);
            }
            OnButtonClick if handle == connect.handle => toggle(),
            OnButtonClick if handle == mute.handle => {
                muted.set(!muted.get());
                controls.mute(muted.get());
                mute.set_text(if muted.get() {
                    "음소거 해제"
                } else {
                    "음소거"
                });
            }
            OnHorizontalScroll | OnButtonClick
                if handle == slider.handle || handle == reset.handle =>
            {
                if handle == reset.handle {
                    slider.set_pos(100);
                }
                let value = slider.pos();
                controls.volume(value);
                volume.set_text(&format!("출력 음량  {value}%"));
            }
            OnTimerTick if handle == timer.handle => {
                let mut running = session.borrow_mut();
                if let Some(active) = running.as_mut() {
                    let starting = active.started.is_none();
                    let done = active.tick(&mut wave.borrow_mut(), &state, &clock, &peak, &canvas);
                    if let Some(msg) = done {
                        running.take();
                        // Every code-related rejection names the code, so offer the field again.
                        if msg.contains("연결 코드") {
                            asking.set(true);
                        }
                        tray.set_tip(&msg);
                        state.set_text(&msg);
                        clock.set_text("00:00:00");
                        peak.set_text("피크  — dBFS");
                        wave.replace(Wave::default());
                        canvas.invalidate();
                        found.set(Found::Searching);
                        next.set(Instant::now());
                        view(Link::Idle);
                    } else if starting
                        && active.started.is_some()
                        && !active.stop.load(Ordering::Relaxed)
                    {
                        asking.set(false);
                        tray.set_tip("연결됨");
                        view(Link::Connected);
                    }
                    return;
                }
                if opened.get() || manual.get() {
                    return;
                }
                let mut pending = search.borrow_mut();
                if let Some(job) = pending.as_ref() {
                    let result = match job.rx.try_recv() {
                        Ok(v) => v,
                        Err(mpsc::TryRecvError::Empty) => return,
                        Err(_) => Err("자동 탐색 실패"),
                    };
                    pending.take();
                    next.set(Instant::now() + Duration::from_secs(4));
                    let current = target();
                    let addresses = match result {
                        Ok(result) => {
                            found.set(if result.unconfirmed {
                                Found::Recent
                            } else {
                                Found::Live
                            });
                            result.addresses
                        }
                        Err(msg) => {
                            found.set(Found::Failed(msg));
                            vec![]
                        }
                    };
                    if *phones.borrow() != addresses {
                        list.set_collection(addresses.iter().map(ToString::to_string).collect());
                    }
                    list.set_selection(discovery::pick(current, &addresses));
                    phones.replace(addresses);
                    view(Link::Idle);
                } else if Instant::now() >= next.get() {
                    *pending = Some(Search::start());
                }
            }
            _ => {}
        }
    };
    #[cfg(not(test))]
    {
        let events = nwg::full_bind_event_handler(&window, handler);
        let created = tray::taskbar_created();
        let restarted = nwg::bind_raw_event_handler(&window, 0x10000, move |_, msg, _, _| {
            if msg == created {
                icon.add();
            }
            None
        })?;
        nwg::dispatch_thread_events();
        nwg::unbind_raw_event_handler(&restarted)?;
        nwg::unbind_event_handler(&events);
    }
    #[cfg(test)]
    {
        let send = |event, handle| handler(event, nwg::EventData::NoData, handle);
        send(OnButtonClick, edit_id);
        for (addr, pin, usable) in [
            ("", "", false),
            ("8.8.8.8", "123456", false),
            ("192.168.0.10", "12345", false),
            ("192.168.0.10:49382", "123456", true),
        ] {
            test_ip.set_text(addr);
            test_code.set_text(pin);
            send(OnTextInput, test_ip.handle);
            assert_eq!(test_connect.enabled(), usable, "{addr}");
        }
        // The library rejects loopback before opening any network or audio device.
        test_ip.set_text("127.0.0.1");
        send(OnButtonClick, test_connect.handle);
        assert_eq!(test_connect.text(), "연결 끊기");
        let until = Instant::now() + Duration::from_secs(2);
        while !status.text().starts_with("연결 종료") {
            send(OnTimerTick, tick_id);
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(test_connect.text(), "마이크 연결");
        assert_eq!(test_ip.text(), "127.0.0.1");
    }
    Ok(())
}
#[test]
fn hidden_window_recovers_after_validation_failure() {
    main().unwrap();
}
#[test]
fn guide_asks_only_for_what_is_missing() {
    let ip = Some(Ipv4Addr::new(192, 168, 0, 10));
    let auto = |found, count, target, needs_code| {
        guide(Link::Idle, false, found, count, target, needs_code)
    };
    assert!(auto(Found::Live, 1, ip, false)
        .1
        .starts_with("입력할 것이 없습니다"));
    assert!(auto(Found::Live, 1, ip, true).1.contains("6자리"));
    assert!(auto(Found::Live, 2, None, false).1.contains("목록"));
    for (found, target) in [(Found::Live, None), (Found::Recent, ip)] {
        assert!(auto(found, 0, target, false).1.contains("시작"));
    }
    let typed = guide(Link::Idle, true, Found::Live, 1, None, true);
    assert!(typed.0.contains("포트 번호 불필요") && typed.1.contains("주소만"));
}
