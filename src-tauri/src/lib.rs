//! **Variable MU Compressor, standalone.**
//!
//! Tauri opens the window; the panel is the same page the plugin's editor draws;
//! the app owns the audio device through cpal instead of sitting in a host.
//!
//! ## The one thing that differs from the plugin
//!
//! A plugin's parameters are owned by the host, and nih-plug only lets a host write
//! them. Here there is no host, so the app keeps the values itself in one
//! [`Store`]: the panel writes through the bridge, the audio thread reads once per
//! block. There is no second copy and no document, so the class of bug where the
//! panel and the engine disagree cannot arise.
//!
//! ## Why the bridge is the plugin's
//!
//! [`variablemu_core::bridge`] is the same code the editor runs. Sharing it means a
//! command that works in the plugin works here, and a command that is wrong is wrong
//! in one place with one set of tests.

mod audio;

use std::sync::Arc;

use tauri::{Manager, State};

use variablemu_core::bridge::{bridge, HostSync, Message, Reply};
use variablemu_core::{session, Meter, Store};

/// What the commands share.
pub struct App {
    store: Arc<Store>,
    meter: Arc<Meter>,
    /// Kept alive for the life of the app; dropping it closes the device. `None`
    /// when no output device could be opened - the panel still opens and still
    /// edits, which is why the state is managed either way.
    _audio: Option<audio::AudioOut>,
}

/// The app's host: the store takes the write, and this process opens the browser.
///
/// A plugin has a GUI context to submit parameter changes to; here there is nobody
/// to ask, so the store *is* the host. The two behaviours the bridge needs beyond
/// `set` — opening a link — belong to the shell, which is why they are implemented
/// here and not in `core`.
struct AppHost<'a>(&'a Store);

impl HostSync for AppHost<'_> {
    fn set(&self, id: &str, value: f64) -> Option<f32> {
        self.0.set_value(id, value)
    }

    fn open(&self, url: &str) -> bool {
        open_in_browser(url);
        true
    }
}

/// One round trip with the panel.
///
/// Returns the reply as data; the page applies it itself. Nothing the page sent is
/// ever evaluated as code.
#[tauri::command]
fn bridge_msg(app: State<'_, App>, msg: String) -> Reply {
    let Ok(message) = serde_json::from_str::<Message>(&msg) else {
        return Reply::none();
    };
    // The store is both halves: it holds the values the reply echoes, and it is the
    // "host" that accepts the write, because there is nobody else to ask.
    bridge(&*app.store, &app.meter, &AppHost(&*app.store), &message)
}

/// The app's entry point, called by `main`.
pub fn run() {
    // The session starts with the process: the first reminder is ten minutes after
    // the app opens, and the update check runs once per run.
    session::begin();

    let store = Arc::new(Store::new());
    let meter = Arc::new(Meter::default());

    let audio = match audio::AudioOut::start(store.clone(), meter.clone(), 48_000.0) {
        Ok(a) => Some(a),
        Err(e) => {
            // The panel still opens and still edits: a machine with no output
            // device can be looked at, and the reason is printed rather than
            // swallowed. The state is managed either way, with or without audio.
            eprintln!("Variable MU: {e}");
            None
        }
    };

    tauri::Builder::default()
        .setup(move |app| {
            app.manage(App {
                store: store.clone(),
                meter: meter.clone(),
                _audio: audio,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![bridge_msg])
        .run(tauri::generate_context!())
        .expect("Variable MU could not start");
}

/// Open a URL in the system browser. Best effort, by design.
///
/// The URL has already been through `license::open_url_allowed` in the bridge: this
/// function is the last step, not the check.
fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        // The URL handler directly, **not** `cmd /C start`: cmd would read `&`, `|`
        // or `^` in a URL as its own syntax and run what followed.
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
