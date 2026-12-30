fn main() {
    println!("cargo:rerun-if-changed=assets/icon/markdesk.ico");

    #[cfg(target_os = "windows")]
    embed_windows_resources();
}

#[cfg(target_os = "windows")]
fn embed_windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    for (bin_name, original_filename) in [
        ("markdesk", "markdesk.exe"),
        ("markdesk-gui", "markdesk-gui.exe"),
    ] {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/markdesk.ico");
        res.set("ProductName", "MarkDesk");
        res.set(
            "FileDescription",
            "MarkDesk — Pure-Rust Office & PDF to Markdown Workbench",
        );
        res.set("OriginalFilename", original_filename);
        if let Ok(version) = std::env::var("CARGO_PKG_VERSION") {
            res.set("ProductVersion", &version);
            res.set("FileVersion", &version);
        }
        if let Err(err) = res.compile_for(bin_name) {
            panic!("failed to embed Windows resources for `{bin_name}`: {err}");
        }
    }
}
