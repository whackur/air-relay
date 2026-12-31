mod app;
mod form;
mod guide;
mod instance;
mod session;
mod settings;
mod tray;
mod wave;

use app::App;
use native_windows_gui as nwg;
use settings::{Settings, TRAY_FLAG};
use std::rc::Rc;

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
    let window = app.window();
    let handler = app.clone();
    let events = nwg::full_bind_event_handler(&window, move |event, data, handle| {
        handler.on_event(event, &data, handle);
    });
    let (created, show) = (instance::taskbar_created(), instance::show_message());
    let receiver = app.clone();
    let messages = nwg::bind_raw_event_handler(&window, MESSAGE_HANDLER, move |_, msg, _, _| {
        if msg == created {
            receiver.restore_tray_icon();
        } else if msg == show {
            receiver.reopen();
        }
        None
    })?;
    app.start(in_tray);
    nwg::dispatch_thread_events();
    nwg::unbind_raw_event_handler(&messages)?;
    nwg::unbind_event_handler(&events);
    Ok(())
}

fn init() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family(form::FONT)?;
    Ok(())
}
