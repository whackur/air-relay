mod app;
mod form;
mod guide;
mod session;
mod tray;
mod wave;

use app::App;
use native_windows_gui as nwg;
use std::rc::Rc;

/// nwg reserves raw handler IDs up to 0xFFFF.
const EXPLORER_HANDLER: usize = 0x10000;

pub fn run() -> Result<(), nwg::NwgError> {
    init()?;
    let app = Rc::new(App::new(true, air_relay::Memory::current().ok())?);
    let window = app.window();
    let handler = app.clone();
    let events = nwg::full_bind_event_handler(&window, move |event, data, handle| {
        handler.on_event(event, &data, handle);
    });
    let created = tray::taskbar_created();
    let icon = app.clone();
    let restarted = nwg::bind_raw_event_handler(&window, EXPLORER_HANDLER, move |_, msg, _, _| {
        if msg == created {
            icon.restore_tray_icon();
        }
        None
    })?;
    nwg::dispatch_thread_events();
    nwg::unbind_raw_event_handler(&restarted)?;
    nwg::unbind_event_handler(&events);
    Ok(())
}

fn init() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family(form::FONT)?;
    Ok(())
}
