//! Встраивает иконку и сведения о приложении в EXE для Windows.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packaging")
        .join("icon.ico");

    let mut res = tauri_winres::WindowsResource::new();
    res.set_icon(icon.to_str().expect("путь к icon.ico не в UTF-8"));
    res.set("ProductName", "OpenCode Sandbox");
    res.set("FileDescription", "OpenCode Sandbox");
    res.set("OriginalFilename", "OpenCode Sandbox.exe");
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    res.compile()
        .expect("не удалось собрать ресурсы Windows");
}
