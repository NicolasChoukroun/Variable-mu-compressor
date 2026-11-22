//! Tauri's build step: it writes the platform's capability and resource files
//! from `tauri.conf.json` before the crate compiles.

fn main() {
    tauri_build::build();
}
