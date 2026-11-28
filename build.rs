// Embeds the Crust icon and file details in the Windows exe.
fn main() {
    println!("cargo:rerun-if-changed=resources/windows/crust.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("resources/windows/crust.ico")
            .set("ProductName", "Crust")
            .set("FileDescription", "Crust");
        resource.compile().expect("could not embed the Windows icon");
    }
}
