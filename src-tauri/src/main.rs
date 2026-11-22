// Tauri's convention: the binary is a two-line shell around the library, so the
// same code can be built for a platform that has no `main` of its own.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    variablemu_lib::run();
}
