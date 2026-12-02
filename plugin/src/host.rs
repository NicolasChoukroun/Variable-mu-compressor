//! **The plug-in's half of the panel protocol**: writing one control from the page.
//!
//! This lives here rather than in `editor.rs` so it is compiled — and tested — on
//! every platform, not only the ones with a webview. That matters because the rule it
//! encodes is the one that broke the product in Cubase, and a rule worth stating is
//! worth a test that runs on the machine the fix was written on.
//!
//! ## Why a page write goes to two places
//!
//! A knob has to do two things: change what the DSP is doing, and tell the host what
//! the user did, so the automation lane moves and the host's own model of the parameter
//! is right. Those are two different stores and neither one is optional.
//!
//! Doing only the second is what shipped, and it is why Variable MU compressed nothing
//! in Cubase. nih-plug forwards the edit with `performEdit` and — while the host is
//! processing audio — leaves its own parameter object alone, expecting the host to pass
//! the value back in the process call. Cubase does not, so the parameters stayed at
//! their defaults: 0 % compression, both needles on 0.0, and the knob back at 0 % the
//! next time the window opened.
//!
//! So the mirror ([`PanelMirror`]) is written first and is what the audio thread reads;
//! the host is told second, exactly as before.

use std::sync::Arc;

use nih_plug::prelude::{BoolParam, FloatParam, GuiContext, IntParam, Param, ParamSetter};

use crate::bridge::HostSync;
use crate::{KuParams, SharedMirror};

/// Open a URL in the system browser. Best effort, by design: the panel's fallback
/// message already tells the customer where to go if this does nothing.
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
pub(crate) fn open_in_browser(url: &str) {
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

/// The real `HostSync` behind a host.
#[cfg_attr(
    all(not(any(target_os = "windows", target_os = "macos")), not(test)),
    allow(dead_code)
)]
pub struct GuiHost {
    pub context: Arc<dyn GuiContext>,
    pub params: Arc<KuParams>,
    pub panel: SharedMirror,
}

impl HostSync for GuiHost {
    /// The page cannot open a browser from inside the webview, so the plug-in does it.
    /// The URL has already been through the bridge's allowlist; `true` means it was
    /// handed to the system and the page needs no fallback message.
    fn open(&self, url: &str) -> bool {
        open_in_browser(url);
        true
    }

    fn set(&self, id: &str, value: f64) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }

        // **The DSP first.** Whatever the host does with the edit, the next block runs
        // on this value. `None` here means the page named a control that does not
        // exist, and the host is not told either.
        let kept = self.panel.write(id, value)?;

        // **And the host.** Its model, its automation lanes and its undo all follow
        // from these three calls. The value is already clamped and snapped by the
        // mirror, so the host sees the same number the DSP is using.
        let setter = ParamSetter::new(&*self.context);
        match id {
            "input" => Self::float(&setter, &self.params.input, kept),
            "thresh" => Self::float(&setter, &self.params.threshold, kept),
            "attack" => Self::float(&setter, &self.params.attack, kept),
            "output" => Self::float(&setter, &self.params.output, kept),
            "link" => Self::float(&setter, &self.params.link, kept),
            "valve" => Self::float(&setter, &self.params.valve_drive, kept),
            "recovery" => {
                let max = (crate::RECOVERIES.len() - 1) as i32;
                Self::int(&setter, &self.params.recovery, kept.round() as i32, 0, max);
            }
            "tube" => {
                let max = (crate::TUBES.len() - 1) as i32;
                Self::int(&setter, &self.params.tube, kept.round() as i32, 0, max);
            }
            "limit" => Self::switch(&setter, &self.params.limit, kept >= 0.5),
            "schp" => Self::switch(&setter, &self.params.sc_hp, kept >= 0.5),
            "power" => Self::switch(&setter, &self.params.power, kept >= 0.5),
            _ => {}
        }

        Some(kept)
    }
}

#[cfg_attr(
    all(not(any(target_os = "windows", target_os = "macos")), not(test)),
    allow(dead_code)
)]
impl GuiHost {
    /// The value written is the value the host will hold, so it is what the page is
    /// told — never a read-back, which inside a host is the value from before the
    /// write. See `HostSync::set`.
    fn float(setter: &ParamSetter<'_>, param: &FloatParam, v: f32) {
        let plain = param.preview_plain(param.preview_normalized(v));
        setter.begin_set_parameter(param);
        setter.set_parameter(param, plain);
        setter.end_set_parameter(param);
    }

    /// The same for a stepped parameter, in its own integer units.
    fn int(setter: &ParamSetter<'_>, param: &IntParam, v: i32, min: i32, max: i32) {
        let i = param.preview_plain(param.preview_normalized(v.clamp(min, max)));
        setter.begin_set_parameter(param);
        setter.set_parameter(param, i);
        setter.end_set_parameter(param);
    }

    /// A switch, in the two positions a host parameter takes.
    fn switch(setter: &ParamSetter<'_>, param: &BoolParam, on: bool) {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, on);
        setter.end_set_parameter(param);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{bridge, Message, Reply};
    use nih_plug::prelude::{ParamPtr, PluginApi, PluginState};
    use variablemu_engine::Params as EngineParams;

    /// **A host that behaves like Cubase.** It accepts `performEdit` (the calls do not
    /// panic, and it counts them) but never writes the value back into the plug-in's
    /// parameters, which is what the real one does while it is processing audio.
    struct SilentHost {
        edits: std::sync::atomic::AtomicUsize,
    }

    impl SilentHost {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                edits: Default::default(),
            })
        }
        fn edits(&self) -> usize {
            self.edits.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    impl GuiContext for SilentHost {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }
        fn request_resize(&self) -> bool {
            true
        }
        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, _normalized: f32) {
            self.edits
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            // The bridge never asks a host for its state in these tests (`preset.*`
            // answers from the mirror), so an empty state is enough.
            PluginState {
                version: String::new(),
                params: Default::default(),
                fields: Default::default(),
            }
        }
        fn set_state(&self, _state: PluginState) {}
    }

    fn panel_write(host: &GuiHost, id: &str, value: f64) -> Option<f32> {
        // Exactly what the editor's IPC handler calls.
        HostSync::set(host, id, value)
    }

    fn engine(panel: &crate::PanelMirror, params: &KuParams) -> EngineParams {
        panel.engine_params(params.snapshot())
    }

    /// A percentage becomes a fraction in the engine (`thresh × 0.01`), so 60 % is
    /// 0.59999996 in `f32`. Compare within a step, never bit-for-bit.
    #[track_caller]
    fn close(got: f32, want: f32) {
        assert!((got - want).abs() < 1e-6, "{got} is not {want}");
    }

    /// **The reported bug, end to end at the plug-in's own boundary.** Compression goes
    /// to maximum in the panel; the host never echoes the edit; the engine must run at
    /// maximum compression anyway.
    #[test]
    fn a_panel_write_compresses_even_when_the_host_never_echoes_it() {
        let context = SilentHost::new();
        let params = Arc::new(KuParams::default());
        let panel = Arc::new(crate::PanelMirror::new());
        panel.sync_host(params.snapshot());
        let host = GuiHost {
            context: context.clone(),
            params: params.clone(),
            panel: panel.clone(),
        };

        assert_eq!(engine(&panel, &params).compression, 0.0);
        assert_eq!(panel_write(&host, "thresh", 100.0), Some(100.0));

        // The host was told...
        assert_eq!(
            context.edits(),
            1,
            "the host must still hear about the edit"
        );
        // ...and did nothing with it, as Cubase does.
        assert_eq!(
            params.threshold.value(),
            0.0,
            "the fake host never applies the edit"
        );
        // The engine is compressing regardless.
        close(engine(&panel, &params).compression, 1.0);
    }

    /// Every control, not just Compression: a write of each id must reach the engine.
    #[test]
    fn every_control_the_page_writes_reaches_the_engine() {
        let context = SilentHost::new();
        let params = Arc::new(KuParams::default());
        let panel = Arc::new(crate::PanelMirror::new());
        panel.sync_host(params.snapshot());
        let host = GuiHost {
            context,
            params: params.clone(),
            panel: panel.clone(),
        };

        for (id, value) in [
            ("input", 6.0),
            ("thresh", 60.0),
            ("attack", 12.0),
            ("output", -3.0),
            ("link", 0.0),
            ("recovery", 4.0),
            ("tube", 3.0),
            ("valve", 25.0),
            ("limit", 1.0),
            ("schp", 0.0),
        ] {
            assert_eq!(panel_write(&host, id, value), Some(value as f32), "{id}");
        }

        let e = engine(&panel, &params);
        assert_eq!(e.input_db, 6.0);
        close(e.compression, 0.6);
        assert_eq!(e.attack_ms, 12.0);
        assert_eq!(e.output_db, -3.0);
        assert_eq!(e.link, 0.0);
        assert_eq!(e.recovery_ms, crate::RECOVERIES[4]);
        assert_eq!(e.model, 3);
        assert_eq!(e.valve_drive, 0.25);
        assert_eq!(e.mode, variablemu_engine::Mode::Limit);
        assert!(!e.sc_hp);
    }

    /// The bridge answers with what the plug-in kept, so the page paints the value the
    /// DSP is using — not the host's stale parameter.
    #[test]
    fn the_bridge_echoes_the_value_the_dsp_is_using() {
        let context = SilentHost::new();
        let params = Arc::new(KuParams::default());
        let panel = Arc::new(crate::PanelMirror::new());
        panel.sync_host(params.snapshot());
        let host = GuiHost {
            context,
            params: params.clone(),
            panel: panel.clone(),
        };

        let msg = Message {
            cmd: "set".into(),
            id: "thresh".into(),
            value: 42.4,
            ..Message::default()
        };
        let reply: Reply = bridge(&*panel, &crate::Meter::default(), &host, &msg);
        close(reply.value.unwrap() as f32, 42.4);
        close(engine(&panel, &params).compression, 0.424);

        // And a re-open of the window draws from the same numbers.
        let ready = Message {
            cmd: "ready".into(),
            ..Message::default()
        };
        let state = bridge(&*panel, &crate::Meter::default(), &host, &ready);
        close(
            state.params.unwrap()["thresh"].as_f64().unwrap() as f32,
            42.4,
        );
    }

    /// One control's write must not disturb the others, and a second write must not
    /// lose the first — the mirror holds the whole panel, not just the last knob.
    ///
    /// (A host's *own* write cannot be staged from here: nih-plug keeps every setter
    /// crate-private, which is why the mirror exists at all. That half of the rule —
    /// a value the host moved wins — is covered by
    /// `the_host_automation_wins_over_a_stale_page_value` in `core/src/mirror.rs`.)
    #[test]
    fn writes_accumulate_instead_of_replacing_the_panel() {
        let context = SilentHost::new();
        let params = Arc::new(KuParams::default());
        let panel = Arc::new(crate::PanelMirror::new());
        panel.sync_host(params.snapshot());
        let host = GuiHost {
            context,
            params: params.clone(),
            panel: panel.clone(),
        };

        let _ = panel_write(&host, "thresh", 80.0);
        let _ = panel_write(&host, "input", 9.0);
        let e = engine(&panel, &params);
        close(e.compression, 0.8);
        assert_eq!(e.input_db, 9.0);
    }
}
