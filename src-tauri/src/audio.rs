//! The audio thread: the device's callback running the compressor.
//!
//! The engine is *pulled* by the device, never pushed by a timer, so a slow UI can
//! delay a control move by one buffer but can never delay a sample. The UI never
//! touches the engine: it writes the shared `Store`, and the callback reads it once
//! per block.
//!
//! Why a dedicated thread: `cpal::Stream` is `!Send` and `!Sync` on several
//! backends, so it must live where it was made. `AudioOut::start` opens the device on
//! the thread it creates and returns only when the device is open (or has failed), so
//! the caller can report the reason instead of opening a window onto silence.
//! Dropping the handle disconnects the channel that thread is parked on, and the
//! stream is dropped there, on the thread that made it.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample};
use variablemu_core::{Meter, Store};
use variablemu_engine::Engine;

/// The running output stream, and the channel that closes it.
///
/// **`Send + Sync` on purpose.** Tauri keeps this inside the app's managed state,
/// which requires both, and `cpal::Stream` is neither -- so the stream stays on the
/// worker thread and only its handle travels. The `Mutex` is never contended: it is
/// there because a bare `Sender` is `Send` but not `Sync`.
pub struct AudioOut {
    /// Dropping this disconnects the worker, which then drops the stream.
    _stop: Mutex<mpsc::Sender<()>>,
    /// Not joined: a cpal stream on Windows can block in its own teardown, and a
    /// short-lived standalone app should not hang on exit for it. Dropping the
    /// handle detaches the thread, which ends with the process.
    _thread: JoinHandle<()>,
}

impl AudioOut {
    /// Open the default output device and start processing.
    pub fn start(store: Arc<Store>, meter: Arc<Meter>, sample_rate: f32) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();

        let thread = std::thread::Builder::new()
            .name("variablemu-audio".into())
            .spawn(move || {
                // Everything that touches the stream happens here: opened, played
                // and dropped on the same thread, which is what `!Send` requires.
                match open_stream(store, meter, sample_rate) {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        // Park until the app drops its handle.
                        let _ = stop_rx.recv();
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| format!("could not start the audio thread: {e}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                _stop: Mutex::new(stop_tx),
                _thread: thread,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the audio thread stopped before the device opened".into()),
        }
    }
}

/// Open, start and hand back the stream. Worker thread only.
fn open_stream(
    store: Arc<Store>,
    meter: Arc<Meter>,
    sample_rate: f32,
) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default output device".to_string())?;

    let config = cpal::StreamConfig {
        channels: 2,
        sample_rate: cpal::SampleRate(sample_rate.max(8_000.0) as u32),
        buffer_size: cpal::BufferSize::Default,
    };

    let mut engine = Engine::new(sample_rate);
    engine.prepare(sample_rate, &store.engine_params());

    // The reminder's mute, ramped. 5 ms is below the ear's ability to hear a step
    // and well above a click; the value is carried across blocks.
    let mute_step = 1.0 / (0.005 * sample_rate.max(8_000.0));
    let mut mute_gain = 1.0f32;

    let stream = device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                // The parameter struct is read once per block: a control move
                // lands at the next buffer boundary, which is what every mixer
                // expects and what makes a transport change land on time.
                if data.len() < 2 {
                    return;
                }
                let p = store.engine_params();
                let n = data.len() / 2;
                let (left, right) = data.split_at_mut(n);
                // **Publish the meter.** The engine hands back what the needle reads;
                // dropping it here left every needle at zero in the standalone app,
                // because nothing else in this process has the number.
                let m = engine.process_stereo(left, right, &p);
                meter.publish(m);

                // **The reminder mutes the output while it is on screen.** The flag
                // is process-wide and read once per block; the ramp is what keeps
                // the reminder from clicking on or off. The needle keeps moving, so
                // a customer can see the unit is working while it is muted.
                let target = if variablemu_core::session::muted() {
                    0.0
                } else {
                    1.0
                };
                if (mute_gain - target).abs() > f32::EPSILON {
                    mute_gain = if target > mute_gain {
                        (mute_gain + mute_step).min(target)
                    } else {
                        (mute_gain - mute_step).max(target)
                    };
                }
                if mute_gain <= 0.0 {
                    data.fill(0.0);
                } else if mute_gain < 1.0 {
                    for s in data.iter_mut() {
                        *s *= mute_gain;
                    }
                }
            },
            |err| eprintln!("Variable MU: the audio stream failed: {err}"),
            None,
        )
        .map_err(|e| format!("could not open the output stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("could not start the output stream: {e}"))?;

    Ok(stream)
}

/// Silence the unused-import warning for the sample-conversion traits when this
/// module is compiled without the `f64` device path.
#[allow(dead_code)]
fn _assert_sample_traits<S>()
where
    S: Sample + FromSample<f32>,
{
}
