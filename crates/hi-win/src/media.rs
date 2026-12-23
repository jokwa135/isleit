//! Windows SMTC (GlobalSystemMediaTransportControls) media reader and controller.

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaSnapshot {
    pub active: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub position_secs: f64,
    pub duration_secs: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum MediaAction {
    PlayPause,
    Next,
    Prev,
    Seek(f64),
}

pub fn poll_media() -> MediaSnapshot {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return MediaSnapshot::default();
    };
    let Ok(mgr) = op.join() else {
        return MediaSnapshot::default();
    };
    let Ok(session) = mgr.GetCurrentSession() else {
        return MediaSnapshot::default();
    };

    let mut snap = MediaSnapshot {
        active: true,
        source_app: session
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default(),
        ..Default::default()
    };

    if let Ok(info) = session.GetPlaybackInfo()
        && let Ok(st) = info.PlaybackStatus()
    {
        snap.playing = st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    }

    if let Ok(props_op) = session.TryGetMediaPropertiesAsync()
        && let Ok(props) = props_op.join()
    {
        snap.title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
        snap.artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
        snap.album = props
            .AlbumTitle()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
    }

    if let Ok(tl) = session.GetTimelineProperties() {
        if let Ok(pos) = tl.Position() {
            snap.position_secs = (pos.Duration as f64 / 10_000_000.0).max(0.0);
        }
        if let Ok(end) = tl.EndTime() {
            snap.duration_secs = (end.Duration as f64 / 10_000_000.0).max(0.0);
        }
    }

    if snap.title.is_empty() && snap.artist.is_empty() {
        snap.active = false;
    }
    snap
}

pub fn send_media_action(action: MediaAction) {
    let _ = std::thread::Builder::new()
        .name("hi-media-act".into())
        .spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                );
            }
            let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
                return;
            };
            let Ok(mgr) = op.join() else { return };
            let Ok(session) = mgr.GetCurrentSession() else {
                return;
            };
            match action {
                MediaAction::PlayPause => {
                    if let Ok(a) = session.TryTogglePlayPauseAsync() {
                        let _ = a.join();
                    }
                }
                MediaAction::Next => {
                    if let Ok(a) = session.TrySkipNextAsync() {
                        let _ = a.join();
                    }
                }
                MediaAction::Prev => {
                    if let Ok(a) = session.TrySkipPreviousAsync() {
                        let _ = a.join();
                    }
                }
                MediaAction::Seek(secs) => {
                    let ticks = (secs.max(0.0) * 10_000_000.0) as i64;
                    if let Ok(a) = session.TryChangePlaybackPositionAsync(ticks) {
                        let _ = a.join();
                    }
                }
            }
        });
}
