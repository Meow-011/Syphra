// No console window next to the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Ending a live recording on Windows: Syphra starts itself with a process
    // id to send that process Ctrl+C (syphra-core's process.rs), and that copy
    // does only that.
    if let Some(code) = syphra_core::process::interrupt_helper(std::env::args_os()) {
        std::process::exit(code);
    }
    syphra_lib::run();
}
