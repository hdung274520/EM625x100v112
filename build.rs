//! Embeds the icon and the product name into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let var = |name| std::env::var(name).unwrap_or_default();
    // Needs the MSVC resource compiler; cross checks from Linux skip it.
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ENV") == "msvc" {
        winresource::WindowsResource::new()
            .set_icon("packaging/windows/icon.ico")
            .set("ProductName", "Nplay AIM")
            .set("FileDescription", "Nplay AIM")
            .compile()
            .expect("embed Windows resources");
    }
}
