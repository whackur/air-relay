fn main() {
    println!("cargo:rerun-if-changed=air-relay.ico");
    println!("cargo:rerun-if-changed=air-relay-muted.ico");
    // Explorer shows the lowest ID; `ui::tray` loads both.
    winresource::WindowsResource::new()
        .set_icon_with_id("air-relay.ico", "1")
        .set_icon_with_id("air-relay-muted.ico", "2")
        .set("ProductName", "Air Relay")
        .set("FileDescription", "Air Relay")
        .compile()
        .expect("embed application icon");
}
