//! Puts the app icon and name inside the Windows .exe, so Explorer, shortcuts and a
//! pinned taskbar button show them too.

fn main() {
    let icon = "../../../assets/icon.ico";
    println!("cargo::rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("FileDescription", "Aula Control Rust")
            .set("ProductName", "Aula Control Rust")
            .compile()
            .expect("could not put the icon into the .exe");
    }
}
