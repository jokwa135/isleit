//! Loudness per frequency band of whatever the PC is playing, from WASAPI loopback capture.
//!
//! It listens only while `watch` is being called, and only ever keeps the band levels, never the sound.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};

pub const BANDS: usize = 16;
const SIZE: usize = 1024;

static LEVELS: [AtomicU32; BANDS] = [const { AtomicU32::new(0) }; BANDS];
static WANTED_AT: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Stop listening this long after the last `watch`.
const LINGER_MS: u64 = 1500;

fn now_ms() -> u64 {
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + LINGER_MS
}

/// Current band levels, 0 to 1. Starts listening if it was not.
pub fn watch() -> [f32; BANDS] {
    WANTED_AT.store(now_ms(), Ordering::Relaxed);
    if !RUNNING.swap(true, Ordering::AcqRel) {
        let started = std::thread::Builder::new().name("hi-spectrum".into()).spawn(|| {
            let _ = unsafe { listen() };
            LEVELS.iter().for_each(|l| l.store(0, Ordering::Relaxed));
            // Without a usable device, wait before the next try
            std::thread::sleep(Duration::from_millis(500));
            RUNNING.store(false, Ordering::Release);
        });
        if started.is_err() {
            RUNNING.store(false, Ordering::Release);
        }
    }
    std::array::from_fn(|i| f32::from_bits(LEVELS[i].load(Ordering::Relaxed)))
}

fn wanted() -> bool {
    now_ms() - WANTED_AT.load(Ordering::Relaxed) < LINGER_MS
}

unsafe fn listen() -> windows_core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let started = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, format, None);
        let WAVEFORMATEX { nChannels: channels, nSamplesPerSec: rate, wBitsPerSample: bits, .. } = std::ptr::read_unaligned(format);
        CoTaskMemFree(Some(format as *const _));
        started?;
        // The shared mix is 32-bit float on every Windows version this runs on
        if bits != 32 || channels == 0 {
            return Ok(());
        }
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut window = Vec::with_capacity(SIZE);
        let mut quiet_since = Instant::now();
        while wanted() {
            std::thread::sleep(Duration::from_millis(10));
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                    let samples = std::slice::from_raw_parts(data as *const f32, frames as usize * channels as usize);
                    for frame in samples.chunks_exact(channels as usize) {
                        window.push(frame.iter().sum::<f32>() / channels as f32);
                        if window.len() == SIZE {
                            for (to, v) in LEVELS.iter().zip(bands(&window, rate as f32)) {
                                to.store(v.to_bits(), Ordering::Relaxed);
                            }
                            window.clear();
                            quiet_since = Instant::now();
                        }
                    }
                }
                capture.ReleaseBuffer(frames)?;
            }
            // Loopback sends nothing at all during silence
            if quiet_since.elapsed() > Duration::from_millis(120) {
                LEVELS.iter().for_each(|l| l.store(0, Ordering::Relaxed));
            }
        }
        client.Stop()
    }
}

/// Splits a block of sound into bands spaced evenly by ear, from 50 Hz to 12 kHz.
fn bands(samples: &[f32], rate: f32) -> [f32; BANDS] {
    let n = samples.len();
    let mut re: Vec<f32> = samples
        .iter()
        .enumerate()
        .map(|(i, s)| s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()))
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let edge = |b: usize| 50.0 * (12_000.0f32 / 50.0).powf(b as f32 / BANDS as f32) / rate * n as f32;
    std::array::from_fn(|b| {
        let (lo, hi) = (edge(b), edge(b + 1));
        let (from, to) = (lo.floor().max(1.0) as usize, (hi.ceil() as usize).clamp(lo.floor() as usize + 1, n / 2));
        let peak = (from..to).map(|i| re[i].hypot(im[i])).fold(0.0, f32::max) * 4.0 / n as f32;
        // High notes carry less energy, so they are lifted; -60 dB is silent and -8 dB is full
        let db = 20.0 * peak.max(1e-6).log10() + b as f32 * 1.1;
        ((db + 60.0) / 52.0).clamp(0.0, 1.0)
    })
}

/// In-place radix-2 transform; the length must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (s, c) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for start in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in start..start + len / 2 {
                let (a, b) = (k, k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
                (wr, wi) = (wr * c - wi * s, wr * s + wi * c);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_own_band() {
        let tone = |hz: f32| -> Vec<f32> { (0..SIZE).map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin()).collect() };
        let loudest = |hz: f32| {
            let b = bands(&tone(hz), 48_000.0);
            (0..BANDS).max_by(|&x, &y| b[x].total_cmp(&b[y])).unwrap()
        };
        let (low, mid, high) = (loudest(100.0), loudest(1_000.0), loudest(8_000.0));
        assert!(low < 4 && (7..11).contains(&mid) && high > 12, "{low} {mid} {high}");
        assert!(bands(&[0.0; SIZE], 48_000.0).iter().all(|v| *v == 0.0));
    }
}
