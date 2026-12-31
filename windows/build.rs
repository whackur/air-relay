fn main() {
    println!("cargo:rerun-if-changed=air-relay.ico");
    // Resource ID 1 is both the Explorer icon and the one loaded at run time.
    winresource::WindowsResource::new()
        .set_icon_with_id("air-relay.ico", "1")
        .set("ProductName", "Air Relay")
        .set("FileDescription", "Air Relay")
        .compile()
        .expect("embed application icon");
}
