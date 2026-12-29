#![windows_subsystem = "windows"]
mod wave;
use air_relay::{discovery, Controls, Level};
use native_windows_gui::{self as nwg, Event::*};
use std::{
    cell::{Cell, RefCell},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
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

fn main() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family("Malgun Gothic")?;
    let mut win = nwg::Window::default();
    nwg::Window::builder()
        .title("Air Relay  ·  Wi-Fi 마이크")
        .size((648, 626))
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
    let button = |x, y, w, text: &str| -> Result<nwg::Button, nwg::NwgError> {
        let mut v = nwg::Button::default();
        nwg::Button::builder()
            .parent(&win)
            .position((x, y))
            .size((w, 36))
            .text(text)
            .build(&mut v)?;
        Ok(v)
    };
    let _intro = label(
        24,
        18,
        600,
        26,
        "같은 Wi-Fi에서 휴대폰의 Air Relay를 시작하고 마이크 연결을 누르세요.",
    )?;
    let found = label(24, 61, 266, 26, "휴대폰 자동 탐색 중…")?;
    let mut list = nwg::ComboBox::<String>::default();
    nwg::ComboBox::builder()
        .parent(&win)
        .position((294, 56))
        .size((212, 180))
        .build(&mut list)?;
    let refresh = button(516, 50, 108, "다시 찾기")?;
    let _addr = label(24, 102, 260, 24, "휴대폰 IPv4  ·  직접 입력 가능")?;
    let _pin = label(294, 102, 150, 24, "연결 코드 6자리")?;
    let mut ip = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(&win)
        .position((24, 130))
        .size((254, 32))
        .placeholder_text(Some("예: 192.168.0.12"))
        .build(&mut ip)?;
    let mut code = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(&win)
        .position((294, 130))
        .size((134, 32))
        .limit(32)
        .password(Some('●'))
        .build(&mut code)?;
    let connect = button(444, 128, 180, "마이크 연결")?;
    let state = label(
        24,
        183,
        486,
        51,
        "대기 중  ·  주소와 코드를 확인한 뒤 연결하세요.",
    )?;
    let clock = label(524, 183, 100, 24, "00:00:00")?;
    let _title = label(24, 236, 300, 24, "출력 파형  ·  최근 3초")?;
    let peak = label(345, 236, 279, 24, "피크  — dBFS")?;
    let mut canvas = nwg::ExternCanvas::default();
    nwg::ExternCanvas::builder()
        .parent(Some(&win))
        .position((24, 265))
        .size((wave::W as i32, wave::H as i32))
        .build(&mut canvas)?;
    let volume = label(24, 409, 300, 26, "출력 음량  100%")?;
    let mut slider = nwg::TrackBar::default();
    nwg::TrackBar::builder()
        .parent(&win)
        .position((19, 441))
        .size((338, 34))
        .flags(
            nwg::TrackBarFlags::VISIBLE
                | nwg::TrackBarFlags::TAB_STOP
                | nwg::TrackBarFlags::NO_TICK,
        )
        .range(Some(0..200))
        .pos(Some(100))
        .build(&mut slider)?;
    let reset = button(368, 435, 119, "100% 복원")?;
    let mute = button(499, 435, 125, "음소거")?;
    let _range = label(
        24,
        478,
        600,
        24,
        "0 ~ 200%  ·  빨간 파형이 보이면 음량을 낮추세요.",
    )?;
    let _tip = label(
        24,
        524,
        600,
        36,
        "브라우저나 통화 앱에서 마이크로 Air Relay를 선택하세요.",
    )?;
    let memory = if cfg!(test) {
        None
    } else {
        air_relay::Memory::current().ok()
    };
    let hint = |memory: &Option<air_relay::Memory>| {
        if memory.as_ref().is_some_and(air_relay::Memory::paired) {
            "기억한 휴대폰은 코드를 비워 두세요."
        } else {
            "첫 연결과 구버전은 코드 6자리가 필요합니다."
        }
    };
    let remembered = label(24, 572, 460, 32, hint(&memory))?;
    let forget = button(495, 562, 129, "기억 삭제")?;
    let mut timer = nwg::AnimationTimer::default();
    nwg::AnimationTimer::builder()
        .parent(&win)
        .interval(Duration::from_millis(40))
        .active(!cfg!(test))
        .build(&mut timer)?;
    let controls = Arc::new(Controls::default());
    let muted = Cell::new(false);
    let manual = Cell::new(false);
    let filling = Cell::new(false);
    let wave = RefCell::new(Wave::default());
    let session = RefCell::new(None::<Session>);
    let search = RefCell::new(None::<Search>);
    let next = Cell::new(Instant::now());
    let opened = Cell::new(false);
    #[cfg(test)]
    let state = std::rc::Rc::new(state);
    #[cfg(test)]
    let (connect_id, tick_id, status) = (connect.handle, timer.handle, state.clone());
    #[cfg(test)]
    {
        assert!(!win.visible());
        assert_eq!(
            (slider.range_min(), slider.pos(), slider.range_max()),
            (0, 100, 200)
        );
    }
    #[cfg(test)]
    let (ip, manual, refresh) = (
        std::rc::Rc::new(ip),
        std::rc::Rc::new(manual),
        std::rc::Rc::new(refresh),
    );
    #[cfg(test)]
    let (test_ip, test_manual, test_refresh) = (ip.clone(), manual.clone(), refresh.clone());
    let handler = move |event, data: nwg::EventData, handle: nwg::ControlHandle| {
        let enable = |v| {
            ip.set_enabled(v);
            code.set_enabled(v);
            list.set_enabled(v);
            refresh.set_enabled(v);
            forget.set_enabled(v);
        };
        match event {
            OnWindowClose => {
                session.take();
                search.take();
                nwg::stop_thread_dispatch();
            }
            OnPaint if handle == canvas.handle => {
                let paint = data.on_paint();
                let ps = paint.begin_paint();
                wave.borrow().draw(ps.hdc);
                paint.end_paint(&ps);
            }
            OnTextInput if handle == ip.handle && !filling.get() => {
                manual.set(!ip.text().trim().is_empty());
                if !manual.get() {
                    next.set(Instant::now());
                }
                list.set_selection(None);
            }
            OnComboBoxDropdown if handle == list.handle => opened.set(true),
            OnComboBoxClosed if handle == list.handle => opened.set(false),
            OnComboxBoxSelection if handle == list.handle => {
                if let Some(addr) = list.selection_string() {
                    manual.set(true);
                    filling.set(true);
                    ip.set_text(&addr);
                    filling.set(false);
                }
            }
            OnButtonClick if handle == forget.handle && session.borrow().is_none() => {
                search.take();
                refresh.set_enabled(true);
                if memory.as_ref().is_some_and(|s| s.forget().is_ok()) {
                    remembered.set_text(hint(&memory));
                    code.set_text("");
                    if !manual.get() {
                        filling.set(true);
                        ip.set_text("");
                        filling.set(false);
                    }
                    list.set_collection(vec![]);
                    state.set_text("휴대폰 기억과 최근 주소를 삭제했습니다.");
                } else {
                    state.set_text("기억 삭제 실패 · 사용자 폴더 권한을 확인하세요.");
                }
                found.set_text("휴대폰 자동 탐색 중…");
                next.set(Instant::now());
            }
            OnButtonClick if handle == refresh.handle && session.borrow().is_none() => {
                search.take();
                next.set(Instant::now());
                found.set_text("휴대폰 자동 탐색 중…");
            }
            OnButtonClick if handle == connect.handle => {
                if let Some(active) = session.borrow().as_ref() {
                    active.stop.store(true, Ordering::Relaxed);
                    connect.set_enabled(false);
                    state.set_text("연결 해제 중…");
                    return;
                }
                search.take();
                enable(false);
                found.set_text("자동 탐색 일시 정지");
                state.set_text("휴대폰에 연결 중…");
                connect.set_text("연결 끊기");
                let pin = code.text();
                code.set_text("");
                session.replace(Some(Session::start(ip.text(), pin, controls.clone())));
            }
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
                    if starting && (active.started.is_some() || done.is_some()) {
                        remembered.set_text(hint(&memory));
                    }
                    if let Some(msg) = done {
                        running.take();
                        state.set_text(&msg);
                        clock.set_text("00:00:00");
                        peak.set_text("피크  — dBFS");
                        wave.replace(Wave::default());
                        canvas.invalidate();
                        enable(true);
                        connect.set_enabled(true);
                        connect.set_text("마이크 연결");
                        found.set_text("휴대폰 자동 탐색 중…");
                        next.set(Instant::now());
                    }
                    return;
                }
                if opened.get() {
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
                    refresh.set_enabled(true);
                    next.set(Instant::now() + Duration::from_secs(4));
                    let addresses = match result {
                        Ok(result) if result.unconfirmed => {
                            found.set_text("최근 성공 주소 · 미확인");
                            result.addresses
                        }
                        Ok(result) => {
                            let v = result.addresses;
                            found.set_text(&match v.len() {
                                0 => "발견된 휴대폰 없음".into(),
                                1 => "휴대폰 1대 발견".into(),
                                n => format!("휴대폰 {n}대  ·  목록에서 선택"),
                            });
                            v
                        }
                        Err(msg) => {
                            found.set_text(msg);
                            vec![]
                        }
                    };
                    let names: Vec<_> = addresses.iter().map(ToString::to_string).collect();
                    if *list.collection() != names {
                        list.set_collection(names);
                    }
                    if let Some(value) = discovery::autofill(manual.get(), &addresses) {
                        if value != ip.text() {
                            filling.set(true);
                            ip.set_text(&value);
                            filling.set(false);
                        }
                    }
                    let current = ip.text();
                    list.set_selection(
                        addresses
                            .iter()
                            .position(|addr| addr.to_string() == current),
                    );
                } else if Instant::now() >= next.get() {
                    refresh.set_enabled(false);
                    *pending = Some(Search::start());
                }
            }
            _ => {}
        }
    };
    #[cfg(not(test))]
    {
        let events = nwg::full_bind_event_handler(&win.handle, handler);
        nwg::dispatch_thread_events();
        nwg::unbind_event_handler(&events);
    }
    #[cfg(test)]
    {
        test_ip.set_text("192.168.0.10");
        handler(OnTextInput, nwg::EventData::NoData, test_ip.handle);
        assert!(test_manual.get());
        handler(OnButtonClick, nwg::EventData::NoData, test_refresh.handle);
        assert_eq!(test_ip.text(), "192.168.0.10");
        assert!(test_manual.get());
        test_ip.set_text("");
        handler(OnTextInput, nwg::EventData::NoData, test_ip.handle);
        assert!(!test_manual.get());
        // Empty input fails validation before opening any network or audio device.
        handler(OnButtonClick, nwg::EventData::NoData, connect_id);
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            handler(OnTimerTick, nwg::EventData::NoData, tick_id);
            if status.text().starts_with("연결 종료") {
                break;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(())
}
#[test]
fn hidden_window_recovers_after_validation_failure() {
    main().unwrap();
}
