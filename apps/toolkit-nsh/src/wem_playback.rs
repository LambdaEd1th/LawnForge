//! Stream local previews without changing the source or converter output.
use std::{future::poll_fn, io::Cursor, time::Duration};

use nsh_core::{
    audio::{AudioEvent, PlayerSettings},
    element::{Stored, stored},
    prelude::*,
};
use wem_audio_worker::PreparedAudio;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Player;
#[cfg(not(target_os = "linux"))]
use nsh_core::element::AudioPlayer as Player;

fn create_player(source: &Source) -> Result<Player, String> {
    let settings = PlayerSettings::default();
    #[cfg(target_os = "linux")]
    {
        Player::new(&source.uri, source._file.clone(), settings)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(nsh_core::element::audio_player(&source.uri, settings))
    }
}

pub(super) const BARS: usize = 56;
const RATES: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

pub(super) struct Source {
    uri: String,
    pub waveform: Option<[f32; BARS]>,
    #[cfg(target_os = "linux")]
    _file: std::sync::Arc<tempfile::TempPath>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
    _file: tempfile::TempPath,
}

impl Source {
    pub async fn prepare(audio: PreparedAudio) -> Result<Self, String> {
        if audio.playback.is_empty() {
            return Err("没有可用的播放数据。".into());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let waveform = peaks(&audio.playback);
            let bytes = js_sys::Uint8Array::from(audio.playback.as_slice());
            let parts = js_sys::Array::new();
            parts.push(bytes.as_ref());
            let options = web_sys::BlobPropertyBag::new();
            options.set_type(&audio.playback_mime);
            let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
                .map_err(crate::browser_files::js_error)?;
            let uri = web_sys::Url::create_object_url_with_blob(&blob)
                .map_err(crate::browser_files::js_error)?;
            Ok(Self { uri, waveform })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let base = nsh_core::element::data_dir()
                .unwrap_or_else(|| std::env::temp_dir().join("io.github.lambdaed1th.pvz-toolkit"));
            blocking(move || local_source(audio, base.join("wem-preview")))
                .await
                .map_err(|error| error.to_string())?
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for Source {
    fn drop(&mut self) {
        let _ = web_sys::Url::revoke_object_url(&self.uri);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn local_source(mut audio: PreparedAudio, cache: std::path::PathBuf) -> Result<Source, String> {
    use std::io::Write as _;

    // AVFoundation does not play Ogg Vorbis directly. Prefer the same
    // PCM preview on desktops for compressed input when a decoder is present.
    if audio.playback_mime != "audio/wav"
        && let Ok(bytes) = decode_preview_pcm(&audio.playback, &audio.playback_mime)
    {
        audio.playback = bytes;
        audio.playback_mime = "audio/wav".to_owned();
    }
    let waveform = peaks(&audio.playback);
    let suffix = match audio.playback_mime.as_str() {
        "audio/wav" => ".wav",
        "audio/ogg" => ".ogg",
        "audio/aac" => ".aac",
        _ => ".m4a",
    };
    let error = |error: std::io::Error| format!("无法建立本地预听文件：{error}");
    std::fs::create_dir_all(&cache).map_err(error)?;
    let mut file = tempfile::Builder::new()
        .prefix("preview-")
        .suffix(suffix)
        .tempfile_in(&cache)
        .map_err(error)?;
    file.write_all(&audio.playback).map_err(error)?;
    let path = file.into_temp_path();
    // Use the actual pinned temporary file rather than granting the audio
    // player direct access to arbitrary user input paths.
    let canonical = path.canonicalize().map_err(error)?;
    let uri = url::Url::from_file_path(canonical)
        .map_err(|()| "本地预听路径无法转换为文件 URL".to_owned())?
        .into();
    Ok(Source {
        uri,
        waveform,
        #[cfg(target_os = "linux")]
        _file: std::sync::Arc::new(path),
        #[cfg(not(target_os = "linux"))]
        _file: path,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_preview_pcm(bytes: &[u8], mime: &str) -> Result<Vec<u8>, String> {
    use symphonia::core::{
        codecs::audio::{AudioCodecId, AudioDecoderOptions},
        formats::{FormatOptions, probe::Hint},
        io::MediaSourceStream,
        meta::MetadataOptions,
    };
    let mut hint = Hint::new();
    hint.with_extension(match mime {
        "audio/ogg" => "ogg",
        "audio/aac" => "aac",
        _ => "m4a",
    });
    let input = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            input,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| error.to_string())?;
    let (track, parameters) = format
        .tracks()
        .iter()
        .filter_map(|track| Some((track.id, track.codec_params.as_ref()?.audio()?)))
        .find(|(_, params)| params.codec != AudioCodecId::default())
        .ok_or("没有受支持的音轨")?;
    let channels = parameters
        .channels
        .as_ref()
        .map(|channels| channels.count())
        .and_then(|count| u16::try_from(count).ok())
        .filter(|count| (1..=32).contains(count))
        .ok_or("预听声道数不受支持")?;
    let sample_rate = parameters
        .sample_rate
        .filter(|rate| (1..=768_000).contains(rate))
        .ok_or("无效采样率")?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    let mut wav = hound::WavWriter::new(
        Cursor::new(&mut bytes),
        hound::WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .map_err(|error| error.to_string())?;
    let mut samples = Vec::<i16>::new();
    let mut written = 0usize;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(symphonia::core::errors::Error::IoError(error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(error) => return Err(error.to_string()),
        };
        if packet.track_id != track {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(|error| error.to_string())?;
        samples.clear();
        decoded.copy_to_vec_interleaved(&mut samples);
        written = written.saturating_add(samples.len());
        if written > 128 * 1024 * 1024 {
            return Err("PCM 预听超过 256 MiB".into());
        }
        for &sample in &samples {
            wav.write_sample(sample)
                .map_err(|error| error.to_string())?;
        }
    }
    wav.finalize().map_err(|error| error.to_string())?;
    (!bytes.is_empty() && written > 0)
        .then_some(bytes)
        .ok_or_else(|| "预听没有采样".into())
}

fn peaks(bytes: &[u8]) -> Option<[f32; BARS]> {
    // Sample several windows per bar rather than decoding the full PCM on
    // the browser's UI thread. Playback still uses the complete audio.
    const WINDOWS: u64 = 8;
    const FRAMES_PER_WINDOW: u64 = 64;
    let mut wav = hound::WavReader::new(Cursor::new(bytes)).ok()?;
    let spec = wav.spec();
    let frames = u64::from(wav.duration());
    let mut peaks = [0.0_f32; BARS];
    let scale = (1_i64 << spec.bits_per_sample.saturating_sub(1).min(31)) as f32;
    for (bar, peak) in peaks.iter_mut().enumerate() {
        for window in 0..WINDOWS {
            let index = bar as u64 * WINDOWS + window;
            let regions = BARS as u64 * WINDOWS;
            let start = index * frames / regions;
            let end = (index + 1) * frames / regions;
            let count = (FRAMES_PER_WINDOW.min(end - start) * u64::from(spec.channels)) as usize;
            if count == 0 {
                continue;
            }
            wav.seek(start as u32).ok()?;
            match spec.sample_format {
                hound::SampleFormat::Float => {
                    for sample in wav.samples::<f32>().take(count) {
                        *peak = peak.max(sample.ok()?.abs().min(1.0));
                    }
                }
                hound::SampleFormat::Int => {
                    for sample in wav.samples::<i32>().take(count) {
                        *peak = peak.max((sample.ok()? as f32 / scale).abs().min(1.0));
                    }
                }
            }
        }
    }
    Some(peaks)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ViewState {
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
    pub buffering: bool,
    pub loaded: bool,
    pub failed: Option<String>,
}

struct Engine {
    // Drop the player before releasing its Blob or generated file.
    player: Player,
    _source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PreviewVolume {
    pub level: f32,
    pub muted: bool,
    last_audible: f32,
}

impl Default for PreviewVolume {
    fn default() -> Self {
        Self {
            level: 1.0,
            muted: false,
            last_audible: 1.0,
        }
    }
}

impl PreviewVolume {
    fn set_level(&mut self, level: f32) {
        self.level = level.clamp(0.0, 1.0);
        self.muted = self.level == 0.0;
        if !self.muted {
            self.last_audible = self.level;
        }
    }

    fn toggle_mute(&mut self) {
        if self.muted && self.level == 0.0 {
            self.set_level(self.last_audible.max(0.1));
        } else {
            self.muted = !self.muted;
        }
    }

    fn gain(self) -> f32 {
        if self.muted { 0.0 } else { self.level }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Playback {
    engine: Stored<Option<Engine>>,
    pub state: Signal<ViewState>,
    pub active: Signal<bool>,
    pub desired: Signal<bool>,
    pub volume: Signal<PreviewVolume>,
    pub rate: Signal<f32>,
    pub waveform: Signal<Option<[f32; BARS]>>,
}

impl Playback {
    pub fn new(source: Result<Source, String>) -> Self {
        let (engine, waveform, error) =
            match source.and_then(|source| create_player(&source).map(|player| (source, player))) {
                Ok((source, player)) => {
                    let waveform = source.waveform;
                    (
                        Some(Engine {
                            player,
                            _source: source,
                        }),
                        waveform,
                        None,
                    )
                }
                Err(error) => (None, None, Some(error)),
            };
        let state = Self {
            active: signal(engine.is_some()),
            engine: stored(engine),
            state: signal(ViewState {
                failed: error,
                ..Default::default()
            }),
            desired: signal(false),
            volume: signal(PreviewVolume::default()),
            rate: signal(1.0),
            waveform: signal(waveform),
        };
        if state.active.get_untracked() {
            // The borrow ends each poll; UI handlers can still pause or seek
            // while the next backend notification is pending.
            state.call(|player| player.preload());
            drop(spawn(async move {
                while let Some(event) = poll_fn(|cx| {
                    state.engine.with(|slot| {
                        slot.as_mut()
                            .map_or(std::task::Poll::Ready(None), |handle| {
                                handle.player.poll_next(cx)
                            })
                    })
                })
                .await
                {
                    state.event(event);
                }
            }));
        }
        state
    }

    fn call(self, f: impl FnOnce(&Player)) {
        self.engine.with(|slot| {
            if let Some(handle) = slot {
                f(&handle.player);
            }
        });
    }

    fn event(self, event: AudioEvent) {
        match event {
            AudioEvent::Load { duration } => self.state.update(|s| {
                s.duration = duration.unwrap_or_default().as_secs_f64();
                s.loaded = true;
                s.failed = None;
            }),
            AudioEvent::Playing if self.desired.get_untracked() => self.state.update(|s| {
                s.playing = true;
                s.buffering = false;
                s.failed = None;
            }),
            AudioEvent::Playing => self.call(Player::pause),
            AudioEvent::Paused => self.state.update(|s| {
                s.playing = false;
                s.buffering = false;
            }),
            AudioEvent::Progress { position, duration } => self.state.update(|s| {
                s.position = position.as_secs_f64();
                if let Some(duration) = duration {
                    s.duration = duration.as_secs_f64();
                }
            }),
            AudioEvent::Buffer { buffering } => self.state.update(|s| {
                s.buffering = buffering && self.desired.get_untracked();
            }),
            AudioEvent::Ended => batch(|| {
                self.desired.set(false);
                self.state.update(|s| {
                    s.playing = false;
                    s.buffering = false;
                    s.position = s.duration;
                });
            }),
            AudioEvent::Failed { message, .. } => batch(|| {
                self.desired.set(false);
                self.state.update(|s| {
                    s.playing = false;
                    s.buffering = false;
                    s.failed = Some(format!("无法预听：{message}"));
                });
            }),
            _ => {}
        }
    }

    pub fn toggle(self) {
        if self.desired.get_untracked() {
            self.pause();
        } else if self.active.get_untracked() {
            let s = self.state.get_untracked();
            if s.duration > 0.0 && s.position >= s.duration {
                self.seek(0.0);
            }
            self.desired.set(true);
            self.state.update(|s| s.failed = None);
            self.call(Player::play);
        }
    }

    pub fn pause(self) {
        if self.desired.get_untracked() || self.state.with_untracked(|s| s.playing) {
            self.desired.set(false);
            self.state.update(|s| {
                s.playing = false;
                s.buffering = false;
            });
            self.call(Player::pause);
        }
    }

    pub fn seek(self, value: f64) {
        if !value.is_finite() {
            return;
        }
        let seconds = value.clamp(0.0, self.state.with_untracked(|s| s.duration));
        self.call(|player| player.seek(Duration::from_secs_f64(seconds)));
        self.state.update(|s| s.position = seconds);
    }

    pub fn relative_seek(self, delta: f64) {
        self.seek(self.state.with_untracked(|s| s.position) + delta);
    }

    pub fn set_volume(self, volume: f32) {
        if volume.is_finite() {
            self.volume.update(|state| state.set_level(volume));
            self.apply_settings();
        }
    }

    pub fn toggle_mute(self) {
        self.volume.update(PreviewVolume::toggle_mute);
        self.apply_settings();
    }

    pub fn cycle_rate(self) {
        let current = self.rate.get_untracked();
        let index = RATES
            .iter()
            .position(|rate| *rate == current)
            .unwrap_or_default();
        self.rate.set(RATES[(index + 1) % RATES.len()]);
        self.apply_settings();
    }

    fn apply_settings(self) {
        let rate = self.rate.get_untracked();
        let volume = self.volume.get_untracked().gain();
        self.call(|player| {
            let mut settings = player.settings();
            settings.rate = rate;
            settings.volume = volume;
            player.set_settings(settings);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::PreviewVolume;

    #[test]
    fn manual_mute_keeps_slider_level_and_zero_remembers_the_last_audible_level() {
        let mut volume = PreviewVolume::default();
        volume.set_level(0.41);
        volume.toggle_mute();
        assert!(volume.muted);
        assert_eq!(volume.level, 0.41);
        assert_eq!(volume.gain(), 0.0);
        volume.toggle_mute();
        assert_eq!(volume.gain(), 0.41);
        volume.set_level(0.0);
        assert!(volume.muted);
        assert_eq!(volume.gain(), 0.0);
        volume.toggle_mute();
        assert!(!volume.muted);
        assert_eq!(volume.gain(), 0.41);
    }

    #[test]
    fn unmuting_zero_restores_at_least_ten_percent() {
        let mut volume = PreviewVolume::default();
        volume.set_level(0.04);
        volume.set_level(0.0);
        volume.toggle_mute();
        assert_eq!(volume.gain(), 0.1);
    }
}
