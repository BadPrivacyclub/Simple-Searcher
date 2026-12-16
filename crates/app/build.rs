fn main() {
    slint_build::compile("ui/app.slint").expect("failed to compile the Slint UI");

    // The icon and version info Explorer, the taskbar and Alt+Tab show for the exe.
    // `res/app.ico` is generated from the SVG drawings by `cargo run -p icon-gen`.
    println!("cargo:rerun-if-changed=res/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("res/app.ico")
            .set("ProductName", "Simple Search")
            .set("FileDescription", "Simple Search");
        res.compile()
            .expect("failed to embed the Windows resources");
    }
}
