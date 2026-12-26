fn main() {
    // On Windows the window and taskbar icon come from the icon this step builds
    // into the exe, and tauri-build re-runs only for config changes: watch the
    // icons too, or new icons never reach the app.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
