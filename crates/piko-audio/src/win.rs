//! WASAPI loopback capture of the default output device.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};

use crate::{Analyzer, Spectrum};

/// How often packets are collected.
const POLL: Duration = Duration::from_millis(8);
/// How often the spectrum is worked out; no wallpaper needs it faster than this.
const ANALYSE: Duration = Duration::from_millis(16);
/// How often we look whether the user switched to another output device.
const DEVICE_CHECK: Duration = Duration::from_secs(2);
/// Pause before trying again after the device went away or could not be opened.
const RETRY: Duration = Duration::from_secs(2);
/// `AUDCLNT_BUFFERFLAGS_SILENT`: the packet holds no data and stands for silence.
const SILENT: u32 = 0x2;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

#[derive(Clone, Copy)]
enum Sample {
    F32,
    I16,
}

struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    device_id: String,
    rate: u32,
    channels: usize,
    sample: Sample,
}

/// The thread body: capture until `stop` is set, reopening the device when it changes.
pub fn run(shared: &Arc<Mutex<Spectrum>>, stop: &AtomicBool) {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        tracing::warn!("audio: COM is not available on this thread");
        return;
    }
    let enumerator: windows::core::Result<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    match enumerator {
        Ok(enumerator) => {
            let mut complained = false;
            while !stop.load(Ordering::Relaxed) {
                match open(&enumerator) {
                    Ok(stream) => {
                        complained = false;
                        tracing::debug!(
                            "audio: listening to the output at {} Hz, {} channel(s)",
                            stream.rate,
                            stream.channels
                        );
                        listen(&enumerator, &stream, shared, stop);
                        let _ = unsafe { stream.client.Stop() };
                    }
                    // A machine without speakers stays that way for a while; say it once.
                    Err(err) if !complained => {
                        tracing::debug!("audio: cannot open the output device: {err}");
                        complained = true;
                    }
                    Err(_) => {}
                }
                set(shared, Spectrum::default());
                let until = Instant::now() + RETRY;
                while Instant::now() < until && !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
        Err(err) => tracing::warn!("audio: no device enumerator: {err}"),
    }
    unsafe { CoUninitialize() };
}

fn set(shared: &Mutex<Spectrum>, spectrum: Spectrum) {
    *shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = spectrum;
}

fn default_device_id(enumerator: &IMMDeviceEnumerator) -> windows::core::Result<String> {
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let id = device.GetId()?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as *const _));
        Ok(text)
    }
}

fn open(enumerator: &IMMDeviceEnumerator) -> windows::core::Result<Stream> {
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let device_id = default_device_id(enumerator)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format: *mut WAVEFORMATEX = client.GetMixFormat()?;
        let (tag, channels, rate, bits) = {
            let format = format.read_unaligned();
            (format.wFormatTag, format.nChannels, format.nSamplesPerSec, format.wBitsPerSample)
        };
        // A fifth of a second of buffer, in 100 ns units; we empty it far more often.
        let started = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            2_000_000,
            0,
            format,
            None,
        );
        CoTaskMemFree(Some(format as *const _));
        started?;

        // The mix format of shared mode is float in practice; 16-bit is handled for the odd
        // driver that says otherwise.
        let sample = match (tag, bits) {
            (WAVE_FORMAT_IEEE_FLOAT | WAVE_FORMAT_EXTENSIBLE, 32) => Sample::F32,
            (_, 16) => Sample::I16,
            _ => return Err(windows::core::Error::from(windows::Win32::Foundation::E_NOTIMPL)),
        };
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok(Stream {
            client,
            capture,
            device_id,
            rate,
            channels: usize::from(channels.max(1)),
            sample,
        })
    }
}

/// Reads packets and publishes the spectrum until `stop`, an error, or a device change.
fn listen(
    enumerator: &IMMDeviceEnumerator,
    stream: &Stream,
    shared: &Mutex<Spectrum>,
    stop: &AtomicBool,
) {
    let mut analyzer = Analyzer::new(stream.rate);
    let mut mono = Vec::new();
    let mut analysed = Instant::now();
    let mut checked = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(POLL);
        if let Err(err) = drain(stream, &mut mono) {
            tracing::debug!("audio: the stream ended: {err}");
            return;
        }
        analyzer.push(&mono);
        mono.clear();

        let now = Instant::now();
        if now - analysed >= ANALYSE {
            set(shared, analyzer.update((now - analysed).as_secs_f32()));
            analysed = now;
        }
        if now - checked >= DEVICE_CHECK {
            checked = now;
            if default_device_id(enumerator).ok().as_deref() != Some(stream.device_id.as_str()) {
                tracing::debug!("audio: the default output changed");
                return;
            }
        }
    }
}

/// Moves every waiting packet into `mono`, mixed down to one channel.
fn drain(stream: &Stream, mono: &mut Vec<f32>) -> windows::core::Result<()> {
    unsafe {
        while stream.capture.GetNextPacketSize()? > 0 {
            let mut data = std::ptr::null_mut::<u8>();
            let mut frames = 0u32;
            let mut flags = 0u32;
            stream.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let count = frames as usize;
            if flags & SILENT != 0 || data.is_null() {
                mono.extend(std::iter::repeat_n(0.0, count));
            } else {
                let channels = stream.channels;
                match stream.sample {
                    Sample::F32 => {
                        let samples =
                            std::slice::from_raw_parts(data.cast::<f32>(), count * channels);
                        mono.extend(
                            samples
                                .chunks_exact(channels)
                                .map(|f| f.iter().sum::<f32>() / channels as f32),
                        );
                    }
                    Sample::I16 => {
                        let samples =
                            std::slice::from_raw_parts(data.cast::<i16>(), count * channels);
                        mono.extend(samples.chunks_exact(channels).map(|f| {
                            f.iter().map(|s| f32::from(*s) / 32768.0).sum::<f32>() / channels as f32
                        }));
                    }
                }
            }
            stream.capture.ReleaseBuffer(frames)?;
        }
    }
    Ok(())
}
