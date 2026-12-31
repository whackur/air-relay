#![windows_subsystem = "windows"]
mod ui;

fn main() -> Result<(), native_windows_gui::NwgError> {
    ui::run()
}
