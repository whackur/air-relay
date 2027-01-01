mod app;
mod form;
mod guide;
mod hotkey;
mod instance;
mod log;
mod notice;
mod options;
mod reconnect;
mod session;
mod settings;
mod text;
mod tray;
mod tray_menu;
mod wave;

use app::App;
use native_windows_gui as nwg;
use settings::{Settings, TRAY_FLAG};
use std::rc::Rc;
use winapi::um::winuser::WM_HOTKEY;

/// nwg reserves raw handler IDs up to 0xFFFF.
const MESSAGE_HANDLER: usize = 0x10000;

pub fn run() -> Result<(), nwg::NwgError> {
    let in_tray = std::env::args().any(|arg| arg == TRAY_FLAG);
    let Some(_instance) = instance::claim() else {
        if !in_tray {
            instance::show_running();
        }
        return Ok(());
    };
    init()?;
    let app = Rc::new(App::new(
        air_relay::Memory::current().ok(),
        Settings::current().ok(),
    )?);
    let events = app.windows().map(|window| {
        let handler = app.clone();
        nwg::full_bind_event_handler(&window, move |event, data, handle| {
            handler.on_event(event, &data, handle);
        })
    });
    let [window, _] = app.windows();
    let (created, show) = (instance::taskbar_created(), instance::show_message());
    let receiver = app.clone();
    let messages = nwg::bind_raw_event_handler(&window, MESSAGE_HANDLER, move |_, msg, _, _| {
        if msg == created {
            receiver.restore_tray_icon();
        } else if msg == show {
            receiver.reopen();
        } else if msg == WM_HOTKEY {
            receiver.toggle_mute();
        }
        None
    })?;
    app.start(in_tray);
    nwg::dispatch_thread_events();
    nwg::unbind_raw_event_handler(&messages)?;
    for handler in &events {
        nwg::unbind_event_handler(handler);
    }
    Ok(())
}

fn init() -> Result<(), nwg::NwgError> {
    nwg::init()
}
