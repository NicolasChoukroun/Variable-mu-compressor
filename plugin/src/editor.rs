//! **The plugin's editor** — the Variable MU panel in a webview child window.
//!
//! ## Why a child webview
//!
//! In the standalone app Tauri owns a process and a window. In a plugin there is no
//! process of our own, so the editor creates a webview as a **child of the window
//! the host hands us**, and speaks to it over wry's IPC channel. The page is
//! `ui.html`, embedded in the binary. It is the same page the Tauri app loads, so
//! there is one panel to draw and one to fix.
//!
//! ## Why everything is guarded
//!
//! A plugin editor that panics takes the host down with it, and a plugin that
//! panics while a host scans its folders can be blacklisted. Every creation step is
//! inside `catch_unwind`: if the webview runtime is missing, blocked by policy or
//! fails for any other reason, the editor simply does not appear and the host shows
//! its own generic controls. The plugin still loads and still processes audio,
//! which is the outcome that matters.
//!
//! ## Two things that work in the app and fail inside a host
//!
//! * **The profile folder.** Without one the webview puts its cache next to the
//!   *host's* executable, which is not writable, so the view is created and stays
//!   white. It is given a folder under the user's local app data instead.
//! * **The page's size.** `with_html` is `NavigateToString`, which refuses anything
//!   over 2 MB; a panel with its assets inlined can pass that. The page is served
//!   from a custom protocol instead, which has no such limit.
//!
//! ## Platform status
//!
//! Windows is the reference implementation (WebView2). macOS uses WKWebView through
//! the same wry builder and the same page; it compiles here but has not been run on
//! a Mac yet, so treat it as unproven until `auval` and a real host have opened it.
//! Linux has no editor in this build and falls back to the host's controls.

use std::any::Any;
use std::borrow::Cow;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use nih_plug::prelude::{Editor, GuiContext, ParentWindowHandle};
use parking_lot::Mutex;

use crate::bridge::{bridge, HostSync, Message};
use crate::host::GuiHost;
use crate::{KuParams, Meter, SharedMirror, EDITOR_HEIGHT, EDITOR_WIDTH};

/// The panel, served to the webview from `variablemu://localhost/`.
const PAGE: &str = include_str!("ui.html");

/// The smallest and largest window the panel allows, logical pixels.
const MIN_W: u32 = 720;
const MIN_H: u32 = 448;
const MAX_W: u32 = 2560;
const MAX_H: u32 = 1600;

/// A folder under the user's local app data, never next to the host's executable.
fn app_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                let mut p = PathBuf::from(h);
                p.push(".local/share");
                p.into_os_string()
            })
        })
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("VariableMU")
}

/// One line in `editor.log`, for when the editor does not appear. Never fails.
fn log(msg: &str) {
    let dir = app_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("editor.log"))
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}

/// Build the editor, or `None` when this platform has none.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn make(
    params: Arc<KuParams>,
    panel: SharedMirror,
    meter: Arc<Meter>,
) -> Option<Box<dyn Editor>> {
    Some(Box::new(KuEditor {
        params,
        panel,
        meter,
        webview: Arc::new(Mutex::new(WebViewSlot(None, None))),
        scale: Mutex::new(1.0),
    }))
}

// ---------------------------------------------------------------------------
// The webview
// ---------------------------------------------------------------------------

/// A `WebView` is not `Send`, but the editor trait requires a `Send` handle.
///
/// **Safety:** the webview is created in `spawn` and destroyed when the handle is
/// dropped, and nih-plug both calls `spawn` and drops the handle on the host's GUI
/// thread — the thread the webview runtime requires. The handle is only touched
/// from there, and every access goes through this mutex.
struct WebViewSlot(Option<wry::WebView>, Option<wry::WebContext>);
unsafe impl Send for WebViewSlot {}

/// What the host keeps while the editor is open. Dropping it closes the window.
struct EditorHandle(Arc<Mutex<WebViewSlot>>);

impl Drop for EditorHandle {
    fn drop(&mut self) {
        // **Closing the editor unmutes.** The reminder mutes the whole process, so an
        // editor closed while the reminder was up would leave every instance silent
        // with no window left to dismiss it: the host would look like it had stopped
        // passing audio. This is the one thing the closing editor must always do.
        variablemu_core::session::nag(false);
        // `try_lock`, not `lock`: this runs on the host's GUI thread, which is also
        // where a command could be in flight. Failing to take the lock leaves the
        // webview for the editor object to drop, which is still correct.
        if let Some(mut slot) = self.0.try_lock() {
            slot.0 = None;
            slot.1 = None;
        }
    }
}

pub struct KuEditor {
    params: Arc<KuParams>,
    /// The values the DSP is running on. The page is drawn from these, never from the
    /// host's parameters: a host that accepts a GUI edit without echoing it back to
    /// the processor leaves those at their defaults (Cubase does), and the plate would
    /// then show a knob at 0 % while the audio ran at something else.
    panel: SharedMirror,
    meter: Arc<Meter>,
    webview: Arc<Mutex<WebViewSlot>>,
    scale: Mutex<f32>,
}

impl KuEditor {
    fn logical_size(&self, params: &KuParams) -> (u32, u32) {
        let (w, h) = *params.editor_size.lock();
        if w == 0 || h == 0 {
            (EDITOR_WIDTH, EDITOR_HEIGHT)
        } else {
            (w.clamp(MIN_W, MAX_W), h.clamp(MIN_H, MAX_H))
        }
    }

    /// Send the whole state to the page. GUI thread only.
    ///
    /// The values come from the mirror — the ones the DSP is using — after picking up
    /// anything the host has moved since the last time it was asked. That is what makes
    /// the plate agree with the audio for a page edit the host never echoed, and what
    /// lets an automated knob follow its lane while the window is open.
    fn push_state(&self) {
        let json = self.panel.sync_and_json(self.params.snapshot());
        let (reduction, input, output) = self.meter.read();
        let script = format!(
            "window.ku && window.ku.state({})",
            serde_json::to_string(&serde_json::json!({
                "params": json,
                "meter": { "reduction": reduction, "input": input, "output": output },
            }))
            .unwrap_or_else(|_| "null".into())
        );
        self.eval(&script);
    }

    fn eval(&self, script: &str) {
        let guard = self.webview.lock();
        if let Some(view) = guard.0.as_ref() {
            let _ = view.evaluate_script(script);
        }
    }
}

impl Editor for KuEditor {
    fn spawn(
        &self,
        parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn Any + Send> {
        let params = self.params.clone();
        let panel = self.panel.clone();
        let meter = self.meter.clone();
        let webview = self.webview.clone();
        let scale = *self.scale.lock();
        let (lw, lh) = self.logical_size(&self.params);
        let width = (lw as f32 * scale).round() as u32;
        let height = (lh as f32 * scale).round() as u32;

        // **Owned, not borrowed.** The IPC handler below is `'static`, so it can only
        // capture things that outlive the call: a `&dyn HostSync` pointing at a local
        // of `spawn` is rejected with "`host` does not live long enough".
        let host = Arc::new(GuiHost {
            context,
            params: params.clone(),
            panel: panel.clone(),
        });
        let profile = app_dir().join("webview");
        let _ = std::fs::create_dir_all(&profile);

        let mut web_context = wry::WebContext::new(Some(profile.clone()));
        let slot_for_handler = webview.clone();
        let resize_ctx = host.context.clone();
        let resize_params = params.clone();
        let host_for_bridge: Arc<dyn HostSync> = host.clone();

        let created = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let host_for_bridge = Arc::clone(&host_for_bridge);
            let panel_for_bridge = panel.clone();
            let meter_for_bridge = meter.clone();

            let builder = wry::WebViewBuilder::new_with_web_context(&mut web_context)
                .with_custom_protocol("variablemu".into(), |_id, _request| {
                    let mut response = wry::http::Response::new(Cow::Borrowed(PAGE.as_bytes()));
                    response.headers_mut().insert(
                        wry::http::header::CONTENT_TYPE,
                        wry::http::HeaderValue::from_static("text/html; charset=utf-8"),
                    );
                    response
                })
                .with_url("variablemu://localhost/")
                // The page shows its corner grip only inside a plugin window.
                .with_initialization_script("window.KU_PLUGIN = true;")
                .with_background_color((26, 12, 10, 255))
                .with_bounds(wry::Rect {
                    position: wry::dpi::Position::Logical(wry::dpi::LogicalPosition::new(0.0, 0.0)),
                    size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(width, height)),
                })
                .with_ipc_handler(move |request| {
                    let Ok(msg) = serde_json::from_str::<Message>(request.body()) else {
                        return;
                    };

                    // **The page's own report of whether it is visible.** A page the
                    // engine thinks is hidden gets no animation frames and its timers
                    // are throttled to about one a minute, which freezes the meters and
                    // the valve while every knob still works. The panel sends this once
                    // at boot; it lands in `editor.log` so the question can be answered
                    // from a customer's machine instead of guessed at.
                    if msg.cmd == "diag" {
                        log(&format!("page: {}", msg.text));
                        return;
                    }

                    // The corner grip: nih-plug will not let a host drag the frame,
                    // but it will let the plugin ask for a new size. The page sends
                    // the size it wants; the bounds move only if the host agrees.
                    if msg.cmd == "resize" {
                        if let Some((w, h)) = parse_size(&msg.text) {
                            let old = *resize_params.editor_size.lock();
                            *resize_params.editor_size.lock() = (w, h);
                            if resize_ctx.request_resize() {
                                if let Some(guard) = slot_for_handler.try_lock() {
                                    if let Some(view) = guard.0.as_ref() {
                                        let _ = view.set_bounds(wry::Rect {
                                            position: wry::dpi::Position::Logical(
                                                wry::dpi::LogicalPosition::new(0.0, 0.0),
                                            ),
                                            size: wry::dpi::Size::Physical(
                                                wry::dpi::PhysicalSize::new(w, h),
                                            ),
                                        });
                                    }
                                }
                            } else {
                                *resize_params.editor_size.lock() = old;
                            }
                        }
                        return;
                    }

                    // The state half of the bridge is the mirror, so `ready` and a
                    // saved patch carry the values the DSP is using.
                    let script = bridge(
                        &*panel_for_bridge,
                        &meter_for_bridge,
                        &*host_for_bridge,
                        &msg,
                    )
                    .script();
                    if script.is_empty() {
                        return;
                    }
                    if let Some(guard) = slot_for_handler.try_lock() {
                        if let Some(view) = guard.0.as_ref() {
                            let _ = view.evaluate_script(&script);
                        }
                    }
                });

            match parent {
                #[cfg(target_os = "windows")]
                ParentWindowHandle::Win32Hwnd(hwnd) => {
                    // **Not a browser.** WebView2's own context menu (Back, Reload,
                    // Save as, Inspect) and its browser accelerators (F5, Ctrl+R)
                    // are switched off at the engine, not only in the page: a
                    // customer who presses F5 in a plug-in window must not reload
                    // the editor, and a right-click must never name the technology
                    // this is built on.
                    use wry::WebViewBuilderExtWindows;
                    builder
                        .with_default_context_menus(false)
                        .with_browser_accelerator_keys(false)
                        .build_as_child(&HwndParent(hwnd as isize))
                }
                #[cfg(target_os = "macos")]
                ParentWindowHandle::AppKitNsView(view) => {
                    builder.build_as_child(&NsViewParent(view as isize))
                }
                // X11 has no editor in this build.
                #[allow(unreachable_patterns)]
                _ => return Err(wry::Error::UnsupportedWindowHandle),
            }
        }));

        match created {
            Ok(Ok(view)) => {
                // **Say the editor is visible.** WebView2 decides a page's visibility
                // from the controller's own flag, and a page reported hidden gets no
                // animation frames at all and timers throttled to roughly one a
                // minute: the needles and the valve freeze for as long as the window
                // is open, while every knob — which works off pointer events — keeps
                // responding. A child view created inside a host's window can be left
                // with that flag off, so set it explicitly; on a view that is already
                // shown this is a no-op.
                let _ = view.set_visible(true);
                *webview.lock() = WebViewSlot(Some(view), Some(web_context));
                self.push_state();
            }
            Ok(Err(e)) => log(&format!("could not open the editor: {e}")),
            Err(_) => log("the editor panicked while starting"),
        }

        Box::new(EditorHandle(webview))
    }

    fn size(&self) -> (u32, u32) {
        let s = *self.scale.lock();
        let (w, h) = self.logical_size(&self.params);
        (
            ((w as f32) * s).round() as u32,
            ((h as f32) * s).round() as u32,
        )
    }

    /// The host's display scale multiplies the logical size the window should have
    /// (`size()`), and the page fits the plate to whatever space that leaves — it
    /// reads the window, not this factor. Sending the factor down as well would scale
    /// the plate twice. Returning `false` says "the window size is `size()`'s to set".
    fn set_scale_factor(&self, factor: f32) -> bool {
        *self.scale.lock() = factor.clamp(0.5, 3.0);
        false
    }

    /// **The host's side of the panel.** nih-plug posts these to the GUI thread while
    /// the editor is open — the only thread that may touch the webview — and calls them
    /// when the host stores a value: our own write once it has been applied, a preset
    /// or state restored, and automation as it plays. Sending the whole state is one
    /// path for all of them, and the page skips any control under the pointer, so a
    /// drag is never fought.
    fn param_value_changed(&self, _id: &str, _normalized_value: f32) {
        // One control. `push_state` picks up whatever the host moved, so the plate
        // follows the host and the DSP agrees with both.
        self.push_state();
    }
    fn param_modulation_changed(&self, _id: &str, _modulation_offset: f32) {}
    fn param_values_changed(&self) {
        // **Every control, changed or not.** This is the host's "a preset or a state
        // was loaded" signal — not sent while a knob is dragged — and a patch may
        // leave a control on the number the host already had, which change-detection
        // alone would not adopt.
        self.panel.adopt_all(self.params.snapshot());
        self.push_state();
    }
}

/// `"1280x800"` → `(1280, 800)`, clamped to the grip's limits.
fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.split_once('x')?;
    let w: f32 = w.trim().parse().ok()?;
    let h: f32 = h.trim().parse().ok()?;
    if !(w.is_finite() && h.is_finite()) {
        return None;
    }
    Some((
        (w.round() as u32).clamp(MIN_W, MAX_W),
        (h.round() as u32).clamp(MIN_H, MAX_H),
    ))
}

// ---------------------------------------------------------------------------
// The window-handle bridge
// ---------------------------------------------------------------------------

/// nih-plug's `ParentWindowHandle` speaks `raw-window-handle` 0.5; wry 0.57 speaks
/// 0.6. This is the adapter between the two: one handle, nothing else.

#[cfg(target_os = "windows")]
pub(crate) struct HwndParent(pub(crate) isize);

#[cfg(target_os = "windows")]
impl raw_window_handle::HasWindowHandle for HwndParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{HandleError, RawWindowHandle, Win32WindowHandle, WindowHandle};
        let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        let handle = Win32WindowHandle::new(hwnd);
        // SAFETY: the HWND is the live parent window the host passed to `spawn`, and
        // the borrow only lives for the call that builds the webview.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

#[cfg(target_os = "macos")]
pub(crate) struct NsViewParent(pub(crate) isize);

#[cfg(target_os = "macos")]
impl raw_window_handle::HasWindowHandle for NsViewParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{AppKitWindowHandle, HandleError, RawWindowHandle, WindowHandle};
        let view = std::ptr::NonNull::new(self.0 as *mut _).ok_or(HandleError::Unavailable)?;
        let handle = AppKitWindowHandle::new(view);
        // SAFETY: the NSView is the live parent the host passed to `spawn`, and the
        // borrow only lives for the call that builds the webview.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_size_accepts_the_grips_format() {
        assert_eq!(parse_size("1280x800"), Some((1280, 800)));
        assert_eq!(parse_size(" 900 x 560 "), Some((900, 560)));
    }

    #[test]
    fn parse_size_clamps_and_rejects() {
        assert_eq!(parse_size("10x10"), Some((MIN_W, MIN_H)));
        assert_eq!(parse_size("99999x99999"), Some((MAX_W, MAX_H)));
        assert_eq!(parse_size("garbage"), None);
        assert_eq!(parse_size("1280"), None);
    }
}
