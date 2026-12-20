//! Windows Core Audio (WASAPI): master volume/mute, per-app session mixer,
//! microphone mute, output device listing, and real-time Zen ambient noise synth
//! (White, Pink, Brown noise).

#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use hi_core::settings::AmbientNoise;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE_ACTIVE, IAudioClient, IAudioRenderClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator, WAVEFORMATEX, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_core::Interface;

#[derive(Clone, Debug, Default)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AppVolumeSession {
    pub pid: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AudioSnapshot {
    pub master_volume: f32,
    pub master_muted: bool,
    pub mic_volume: f32,
    pub mic_muted: bool,
    pub devices: Vec<AudioDevice>,
    pub app_sessions: Vec<AppVolumeSession>,
}

fn ensure_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn process_name(pid: u32) -> String {
    if pid == 0 {
        return "System Sounds".into();
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return format!("App ({pid})");
        };
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows_core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            if let Some(stem) = std::path::Path::new(&full).file_stem() {
                return stem.to_string_lossy().into_owned();
            }
        }
    }
    format!("App ({pid})")
}

pub fn poll_audio() -> AudioSnapshot {
    ensure_com();
    let mut snap = AudioSnapshot::default();
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return snap;
        };

        // Default render endpoint (master volume + per-app mixer)
        let mut default_id = String::new();
        if let Ok(render) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
            if let Ok(id_pw) = render.GetId() {
                default_id = id_pw.to_string().unwrap_or_default();
            }
            if let Ok(vol) = render.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                snap.master_volume = vol.GetMasterVolumeLevelScalar().unwrap_or(0.5);
                snap.master_muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            }
            if let Ok(mgr) = render.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                && let Ok(list) = mgr.GetSessionEnumerator()
                && let Ok(count) = list.GetCount()
            {
                for idx in 0..count {
                    let Ok(ctrl) = list.GetSession(idx) else { continue };
                    let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
                    let pid = ctrl2.GetProcessId().unwrap_or(0);
                    let Ok(simple) = ctrl.cast::<ISimpleAudioVolume>() else { continue };
                    let vol = simple.GetMasterVolume().unwrap_or(1.0);
                    let muted = simple.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    if snap.app_sessions.iter().any(|s| s.pid == pid) {
                        continue;
                    }
                    snap.app_sessions.push(AppVolumeSession {
                        pid,
                        name: process_name(pid),
                        volume: vol,
                        muted,
                    });
                }
            }
        }

        // Default capture endpoint (microphone)
        if let Ok(cap) = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)
            && let Ok(vol) = cap.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
        {
            snap.mic_volume = vol.GetMasterVolumeLevelScalar().unwrap_or(1.0);
            snap.mic_muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        }

        // Active output devices
        if let Ok(col) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            && let Ok(count) = col.GetCount()
        {
            for idx in 0..count {
                let Ok(dev) = col.Item(idx) else { continue };
                let id = dev
                    .GetId()
                    .ok()
                    .and_then(|p| p.to_string().ok())
                    .unwrap_or_default();
                let mut name = String::from("Audio Output");
                if let Ok(store) = dev.OpenPropertyStore(STGM_READ)
                    && let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName)
                {
                    let s = prop.to_string();
                    if !s.is_empty() {
                        name = s;
                    }
                }
                snap.devices.push(AudioDevice {
                    is_default: !default_id.is_empty() && id == default_id,
                    id,
                    name,
                });
            }
        }
    }
    snap
}

pub fn set_master_volume(level: f32) {
    ensure_com();
    unsafe {
        if let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            && let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eConsole)
            && let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
        {
            let _ = vol.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
        }
    }
}

pub fn toggle_master_mute() {
    ensure_com();
    unsafe {
        if let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            && let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eConsole)
            && let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
            && let Ok(muted) = vol.GetMute()
        {
            let _ = vol.SetMute(!muted.as_bool(), std::ptr::null());
        }
    }
}

pub fn toggle_mic_mute() {
    ensure_com();
    unsafe {
        if let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            && let Ok(dev) = en.GetDefaultAudioEndpoint(eCapture, eConsole)
            && let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
            && let Ok(muted) = vol.GetMute()
        {
            let _ = vol.SetMute(!muted.as_bool(), std::ptr::null());
        }
    }
}

pub fn set_app_volume(pid: u32, level: f32) {
    ensure_com();
    unsafe {
        let Ok(en): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return;
        };
        let Ok(list) = mgr.GetSessionEnumerator() else {
            return;
        };
        let count = list.GetCount().unwrap_or(0);
        for idx in 0..count {
            let Ok(ctrl) = list.GetSession(idx) else { continue };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            if ctrl2.GetProcessId().unwrap_or(u32::MAX) == pid
                && let Ok(simple) = ctrl.cast::<ISimpleAudioVolume>()
            {
                let _ = simple.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null());
            }
        }
    }
}

// --------------------------------------------------------------------------- Zen Ambient Noise Synth

/// Pure-Rust real-time WASAPI ambient noise synthesizer (White, Pink, Brown noise).
pub struct ZenNoiseSynth {
    kind: Arc<AtomicU32>,
    volume_bits: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

impl Default for ZenNoiseSynth {
    fn default() -> Self {
        Self::new()
    }
}

impl ZenNoiseSynth {
    pub fn new() -> Self {
        let kind = Arc::new(AtomicU32::new(0));
        let volume_bits = Arc::new(AtomicU32::new(0.30f32.to_bits()));
        let stop = Arc::new(AtomicBool::new(false));

        let k = kind.clone();
        let v = volume_bits.clone();
        let s = stop.clone();
        let _ = std::thread::Builder::new()
            .name("hi-zen-audio".into())
            .spawn(move || synth_thread(k, v, s));

        Self {
            kind,
            volume_bits,
            stop,
        }
    }

    pub fn set(&self, noise: AmbientNoise, volume: f32) {
        let code = match noise {
            AmbientNoise::Off => 0,
            AmbientNoise::White => 1,
            AmbientNoise::Pink => 2,
            AmbientNoise::Brown => 3,
        };
        self.kind.store(code, Ordering::Relaxed);
        self.volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

impl Drop for ZenNoiseSynth {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn xorshift64(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    ((x >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
}

fn synth_thread(kind: Arc<AtomicU32>, volume_bits: Arc<AtomicU32>, stop: Arc<AtomicBool>) {
    ensure_com();
    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut pink = [0.0f32; 7];
    let mut brown = 0.0f32;

    while !stop.load(Ordering::Relaxed) {
        if kind.load(Ordering::Relaxed) == 0 {
            std::thread::sleep(Duration::from_millis(80));
            continue;
        }
        unsafe {
            let Ok(en): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eConsole) else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let Ok(client) = dev.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let Ok(mix_ptr) = client.GetMixFormat() else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let mix: WAVEFORMATEX = *mix_ptr;
            let channels = mix.nChannels.max(1) as usize;
            let is_float = mix.wBitsPerSample == 32;

            if client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, mix_ptr, None)
                .is_err()
            {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            let Ok(buf_frames) = client.GetBufferSize() else { continue };
            let Ok(render) = client.GetService::<IAudioRenderClient>() else { continue };
            if client.Start().is_err() {
                continue;
            }

            while !stop.load(Ordering::Relaxed) && kind.load(Ordering::Relaxed) != 0 {
                let k = kind.load(Ordering::Relaxed);
                let vol = f32::from_bits(volume_bits.load(Ordering::Relaxed)) * 0.18;
                let padding = client.GetCurrentPadding().unwrap_or(buf_frames);
                let avail = buf_frames.saturating_sub(padding);
                if avail > 0
                    && let Ok(ptr) = render.GetBuffer(avail)
                {
                    if is_float {
                        let out =
                            std::slice::from_raw_parts_mut(ptr as *mut f32, avail as usize * channels);
                        for frame in 0..avail as usize {
                            let w = xorshift64(&mut rng);
                            let sample = match k {
                                1 => w * 0.45,
                                2 => {
                                    // Paul Kellet pink noise filter
                                    pink[0] = 0.99886 * pink[0] + w * 0.0555179;
                                    pink[1] = 0.99332 * pink[1] + w * 0.0750759;
                                    pink[2] = 0.96900 * pink[2] + w * 0.1538520;
                                    pink[3] = 0.86650 * pink[3] + w * 0.3104856;
                                    pink[4] = 0.55000 * pink[4] + w * 0.5329522;
                                    pink[5] = -0.7616 * pink[5] - w * 0.0168980;
                                    let out_p = pink[0] + pink[1] + pink[2] + pink[3] + pink[4] + pink[5] + pink[6] + w * 0.5362;
                                    pink[6] = w * 0.115926;
                                    out_p * 0.11
                                }
                                _ => {
                                    // Smooth brownian noise
                                    brown = (brown + 0.02 * w) / 1.02;
                                    (brown * 3.5).clamp(-1.0, 1.0)
                                }
                            } * vol;
                            for c in 0..channels {
                                out[frame * channels + c] = sample;
                            }
                        }
                    }
                    let _ = render.ReleaseBuffer(avail, 0);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = client.Stop();
        }
    }
}
