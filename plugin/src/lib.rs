//! **Variable MU as a plugin** — VST3 and CLAP from the same engine as the app.
//!
//! The plugin is deliberately thin. Everything that decides how Variable MU sounds
//! lives in `variablemu-engine`, everything the panel and the plugin share lives in
//! `variablemu-core`, and this crate owns what only a plugin has:
//!
//! 1. **The host's audio thread.** A `process` that hands the buffer to the engine.
//! 2. **The host's parameters.** The controls, re-exported from the core crate.
//! 3. **The editor.** A webview child window (see `editor.rs` and `ui.html`).
//!
//! ## Why there is no preset document
//!
//! NikVerb keeps a whole patch document beside its host parameters, because a
//! reverb patch is hundreds of fields and only a handful are automatable. A
//! compressor is the opposite: the panel has a handful of controls, every one of them *is* a
//! host parameter, and a preset is the parameter values. So there is no second patch
//! document and no patch format of our own; the host's preset mechanism is one.
//!
//! ## Why the DSP does not read the parameters directly
//!
//! A host is allowed to accept a GUI edit with `performEdit` and never hand it back to
//! the processor, and nih-plug only writes a parameter from the GUI when the host is
//! not processing — so reading `KuParams` in `process` meant reading the defaults for
//! ever in Cubase, and the unit compressed nothing. [`VariableMu::block_params`] reads a
//! mirror instead: the page's writes, plus every value the host has moved. See
//! `core/src/mirror.rs`. **Never call `self.params.engine_params()` from `process`.**
//!
//! ## What runs where
//!
//! | Thread | Work |
//! |---|---|
//! | host GUI | draws the panel, sends `set` commands through the GUI context |
//! | audio | one pass over the buffer; never parses JSON, allocates, frees or waits |
//!
//! ## This crate embeds a Windows resource
//!
//! `build.rs` compiles the icon and VERSIONINFO into the DLLs, and cargo propagates that
//! resource into anything linking this crate. That is why the standalone app depends on
//! `variablemu-core` rather than on this crate: two resources in one binary do not link.

#![allow(unknown_lints, semicolon_in_expressions_from_non_local_macros)]

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod editor;

// **Platform-neutral on purpose.** Everything the page's writes do to the plug-in and
// to the host lives here, so it compiles and is tested on Linux too — the machine this
// was diagnosed on. See the module docs for the Cubase failure it exists to prevent.
mod host;

// The shared half, re-exported so `crate::KuParams`, `crate::bridge` and the rest keep
// reading the same from inside this crate (and from `editor.rs`).
pub use variablemu_core::{
    bridge, values, KuParams, Meter, PanelMirror, PanelState, SharedMirror, Store, Values,
    EDITOR_HEIGHT, EDITOR_WIDTH, RECOVERIES, TUBES,
};

use std::sync::Arc;

use nih_plug::prelude::*;

// ---------------------------------------------------------------------------
// The plugin
// ---------------------------------------------------------------------------

pub struct VariableMu {
    params: Arc<KuParams>,
    /// **What the audio thread actually runs on.** The page writes here as well as to
    /// the host, because a host is allowed to accept a GUI edit with `performEdit` and
    /// never hand it back to the processor — Cubase does exactly that, and it made the
    /// unit compress nothing. See `core/src/mirror.rs`.
    panel: SharedMirror,
    engine: variablemu_engine::Engine,
    meter: Arc<Meter>,
    /// The sample rate the engine was last prepared for, so a redundant
    /// `initialize` does not reset the followers mid-playback.
    prepared_rate: f32,
    /// The reminder's mute, ramped. 1 is playing, 0 is silent; moving it in steps of
    /// a few milliseconds is what keeps the reminder from clicking on or off.
    mute_gain: f32,
}

impl Default for VariableMu {
    fn default() -> Self {
        Self {
            params: Arc::new(KuParams::default()),
            panel: Arc::new(PanelMirror::new()),
            engine: variablemu_engine::Engine::new(48_000.0),
            meter: Arc::new(Meter::default()),
            prepared_rate: 0.0,
            mute_gain: 1.0,
        }
    }
}

impl VariableMu {
    /// **The parameters for the block about to be processed.**
    ///
    /// The host's snapshot first, so anything it moved — automation, a preset, a
    /// restored session — reaches the engine; then the values the page owns, which
    /// the host may never have applied. Never `self.params.engine_params()` directly:
    /// a host that accepts a GUI edit with `performEdit` without echoing it back to
    /// the processor leaves the parameters at their defaults for ever, and that is
    /// exactly what happened in Cubase. See `core/src/mirror.rs`.
    fn block_params(&self) -> variablemu_engine::Params {
        self.panel.engine_params(self.params.snapshot())
    }
}

impl Plugin for VariableMu {
    const NAME: &'static str = "Variable MU Compressor";
    const VENDOR: &'static str = "Nikkoid";
    // The product's own site: the repository is private now, so a host's "more
    // information" link must not point at a page no customer can open.
    const URL: &'static str = "https://variablemu.nikkoid.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo in, stereo out, and nothing else.
    //
    // This is a stereo instrument by requirement: the link switch only means
    // anything with two channels to link, and a mono instance would have to either
    // ignore that control or invent a second channel. A host puts it on a mono
    // track by upmixing to a stereo bus, which every DAW does.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        // The session starts when the plugin loads, not when an editor opens: the
        // first reminder is ten minutes after the host brought us in.
        variablemu_core::session::begin();
        // **The host's values are the starting point.** A session restored from disk is
        // already in the parameters when `initialize` runs, so the mirror takes them
        // before the first block — and a fresh instance takes the defaults. "All of
        // them", not "the ones that changed": nih-plug re-initialises after a state
        // restore, and a restored patch is allowed to leave a control where it was.
        self.panel.adopt_all(self.params.snapshot());
        if (buffer_config.sample_rate - self.prepared_rate).abs() > 0.5 {
            self.engine.prepare(
                buffer_config.sample_rate,
                &self.panel.engine_params(self.params.snapshot()),
            );
            self.prepared_rate = buffer_config.sample_rate;
        }
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let params = self.block_params();
        let channels = buffer.as_slice();
        let meter = match channels {
            // The layout declares two channels. A host that hands one anyway is
            // misconfigured; pass the block through untouched rather than guess
            // what the missing side would have been.
            [left, right, ..] => self.engine.process_stereo(left, right, &params),
            _ => return ProcessStatus::Normal,
        };
        self.meter.publish(meter);

        // **The reminder mutes the output while it is on screen.** The flag is
        // process-wide (it is on in every instance while any editor shows the
        // reminder), and it is read once per block and ramped here — never inside
        // the DSP, which would make every audio test depend on a reminder's timing.
        // 5 ms is below the ear's ability to hear a step and well above a click.
        let target = if variablemu_core::session::muted() {
            0.0
        } else {
            1.0
        };
        if (self.mute_gain - target).abs() > f32::EPSILON {
            let step = (1.0 / (0.005 * self.prepared_rate.max(1.0))).min(1.0);
            let gain = if target > self.mute_gain {
                (self.mute_gain + step).min(target)
            } else {
                (self.mute_gain - step).max(target)
            };
            // One gain for the block is within a step of a sample-accurate ramp at
            // 5 ms; the alternative is computing it per sample in every instance.
            self.mute_gain = gain;
        }
        if self.mute_gain <= 0.0 {
            for ch in buffer.as_slice() {
                ch.fill(0.0);
            }
        } else if self.mute_gain < 1.0 {
            for ch in buffer.as_slice() {
                for s in ch.iter_mut() {
                    *s *= self.mute_gain;
                }
            }
        }
        ProcessStatus::Normal
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            editor::make(self.params.clone(), self.panel.clone(), self.meter.clone())
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            // No webview runtime on this platform yet: the host draws its own
            // controls. The plugin is fully functional without an editor.
            None
        }
    }
}

impl ClapPlugin for VariableMu {
    const CLAP_ID: &'static str = "com.variablemu.compressor";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Stereo vari-mu valve compressor");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Compressor,
    ];
}

impl Vst3Plugin for VariableMu {
    // Sixteen bytes, stable for the product's life: a host keys its saved state
    // and its plug-in cache on this, so changing it orphans every session.
    const VST3_CLASS_ID: [u8; 16] = *b"VariableMUComp01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nih_export_clap!(VariableMu);
nih_export_vst3!(VariableMu);

#[cfg(test)]
mod tests {
    use super::*;

    /// **The wiring the bug hid in.** The block's parameters come from the mirror, so a
    /// value the page wrote is what the engine runs on even while the host's own
    /// parameter object still says 0 %. Asserted on the object the host actually drives,
    /// because the previous tests passed while the product compressed nothing.
    #[test]
    fn the_audio_path_reads_the_page_and_not_the_stale_host() {
        let plugin = VariableMu::default();
        plugin.panel.sync_host(plugin.params.snapshot());
        assert_eq!(plugin.block_params().compression, 0.0);

        let _ = plugin.panel.write("thresh", 100.0);
        assert_eq!(
            plugin.params.threshold.value(),
            0.0,
            "the host never applied the edit, as in Cubase"
        );
        assert_eq!(
            plugin.block_params().compression,
            1.0,
            "the block must run at the panel's value"
        );
    }

    #[test]
    fn every_control_maps_to_the_engine() {
        let p = KuParams::default();
        let e = p.engine_params();
        assert_eq!(e.compression, 0.0);
        assert_eq!(e.model, variablemu_engine::model::DEFAULT_MODEL);
        assert_eq!(e.recovery_ms, RECOVERIES[2]);
        assert_eq!(e.valve_drive, 0.0, "the clean engine is the default");
        assert_eq!(e.mode, variablemu_engine::Mode::Compress);
        assert!(e.power);
    }

    #[test]
    fn the_plugin_is_named_variable_mu_compressor() {
        assert_eq!(
            <VariableMu as Plugin>::NAME,
            "Variable MU Compressor",
            "the host-visible name is the product name"
        );
    }

    #[test]
    fn the_plugin_is_stereo_only() {
        let layouts = <VariableMu as Plugin>::AUDIO_IO_LAYOUTS;
        assert_eq!(layouts.len(), 1, "there is exactly one layout");
        let l = &layouts[0];
        assert_eq!(l.main_input_channels.map(|c| c.get()), Some(2));
        assert_eq!(l.main_output_channels.map(|c| c.get()), Some(2));
        assert!(l.aux_input_ports.is_empty(), "no sidechain port");
    }

    #[test]
    fn no_mono_feature_is_advertised() {
        let features = <VariableMu as ClapPlugin>::CLAP_FEATURES;
        assert!(features.contains(&ClapFeature::Stereo));
        assert!(
            !features.contains(&ClapFeature::Mono),
            "a stereo-only plugin must not advertise the mono feature"
        );
    }

    #[test]
    fn recovery_steps_are_the_panel_five() {
        assert_eq!(RECOVERIES, [200.0, 400.0, 600.0, 4000.0, 8000.0]);
    }

    #[test]
    fn json_carries_every_id_the_panel_writes_to() {
        let json = KuParams::default().to_json();
        for id in [
            "input", "thresh", "attack", "recovery", "limit", "link", "schp", "output", "tube",
            "valve", "power",
        ] {
            assert!(
                json.get(id).is_some(),
                "{id} is missing from the panel state"
            );
        }
        assert_eq!(json["tubes"].as_array().map(|a| a.len()), Some(5));
    }

    #[test]
    fn meter_publishes_and_reads_back() {
        let m = Meter::default();
        m.publish(variablemu_engine::Meter {
            gain_reduction_db: [6.5, 6.5],
            input_rms: 0.5,
            output_rms: 0.25,
        });
        let (gr, input, output) = m.read();
        assert!((gr[0] - 6.5).abs() < 1e-6);
        assert!((gr[1] - 6.5).abs() < 1e-6);
        assert!((input - 0.5).abs() < 1e-6);
        assert!((output - 0.25).abs() < 1e-6);
    }
}
