fn main() {
    let windows = tauri_build::WindowsAttributes::new().window_icon_path("assets/osu-timing.ico");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("building the Tauri context");
}
