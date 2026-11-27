// Embeds the Windowpane icon and file details in the Windows exe.
fn main() {
    println!("cargo:rerun-if-changed=resources/windows/windowpane.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("resources/windows/windowpane.ico")
            .set("ProductName", "Windowpane")
            .set("FileDescription", "Windowpane");
        resource.compile().expect("could not embed the Windows icon");
    }
}
