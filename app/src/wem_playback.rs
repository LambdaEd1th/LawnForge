//! Stream local previews without changing the source or converter output.
#[cfg(not(target_arch = "wasm32"))]
use std::io::Cursor;
use std::{future::poll_fn, time::Duration};

#[cfg(not(target_arch = "wasm32"))]
use nsh_core::time::Instant;
use nsh_core::{
    audio::{AudioEvent, PlayerSettings},
    element::{Stored, stored},
    prelude::*,
};
use wem_audio_worker::PreparedAudio;

#[cfg(target_os = "linux")]
mod linux;
mod spectrum;
mod waveform;
use spectrum::Spectrum;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_os = "linux")]
use linux::Player;
#[cfg(not(any(target_os = "linux", target_arch = "wasm32")))]
use nsh_core::element::AudioPlayer as Player;
#[cfg(target_arch = "wasm32")]
use web::Player;

fn create_player(source: &Source) -> Result<Player, String> {
    let settings = PlayerSettings::default();
    #[cfg(target_os = "linux")]
    {
        Player::new(&source.uri, source._file.clone(), settings)
    }
    #[cfg(target_arch = "wasm32")]
    {
        Player::new(&source.uri, settings)
    }
    #[cfg(not(any(target_os = "linux", target_arch = "wasm32")))]
    {
        Ok(nsh_core::element::audio_player(&source.uri, settings))
    }
}

pub(super) const BARS: usize = 56;
const RATES: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

pub(super) struct Source {
    uri: String,
    waveform: Option<Spectrum>,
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
            let bytes = js_sys::Uint8Array::from(audio.playback.as_slice());
            let parts = js_sys::Array::new();
            parts.push(bytes.as_ref());
            let options = web_sys::BlobPropertyBag::new();
            options.set_type(&audio.playback_mime);
            let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
                .map_err(crate::browser_files::js_error)?;
            let uri = web_sys::Url::create_object_url_with_blob(&blob)
                .map_err(crate::browser_files::js_error)?;
            let waveform = Spectrum::from_blob(&audio.playback, blob);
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
    let waveform = Spectrum::from_file(&audio.playback, &file);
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

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ViewState {
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
    pub ended: bool,
    pub buffering: bool,
    pub loaded: bool,
    pub failed: Option<String>,
}

struct Engine {
    // Drop the player before releasing its Blob or generated file.
    player: Player,
    source: Source,
}

/// A visual-only projection between native position notifications (normally
/// every 250 ms). Never feed it back into transport, seek, or displayed time.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default)]
struct SpectrumClock {
    anchor: Option<(Instant, f64)>,
    last_seek: Option<(Instant, f64)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl SpectrumClock {
    fn anchor(&mut self, at: Instant, position: f64) {
        self.anchor = Some((at, position));
    }

    fn seek(&mut self, at: Instant, target: f64) {
        self.anchor(at, target);
        self.last_seek = self.anchor;
    }

    fn progress(&mut self, at: Instant, position: f64) -> bool {
        // AVPlayer can report the old timestamp *after* acknowledging a
        // seek. For one tick, reject positions unreachable from that seek
        // even at maximum speed, allowing a frame of timestamp rounding.
        if let Some((since, target)) = self.last_seek {
            let elapsed = at.saturating_duration_since(since);
            if elapsed >= nsh_core::audio::PROGRESS_INTERVAL {
                self.last_seek = None;
            } else {
                let tolerance = waveform::SAMPLE_PERIOD.as_secs_f64();
                let max_advance = elapsed.as_secs_f64() * f64::from(RATES[RATES.len() - 1]);
                if position < target - tolerance || position > target + max_advance + tolerance {
                    return false;
                }
            }
        }
        self.anchor(at, position);
        true
    }

    fn rebase(&mut self, at: Instant, rate: f32, state: &ViewState) {
        self.anchor(at, self.position(at, rate, state));
    }

    fn position(self, at: Instant, rate: f32, state: &ViewState) -> f64 {
        let Some((last, position)) = self.anchor else {
            return state.position;
        };
        if !state.playing || state.buffering || state.ended {
            return position;
        }
        // AVPlayer ticks in media time (333 ms at 0.75x); other backends
        // use wall time. Allow one late tick, then stop extrapolating.
        let elapsed = at
            .saturating_duration_since(last)
            .min(nsh_core::audio::PROGRESS_INTERVAL * 2);
        let projected = position + elapsed.as_secs_f64() * f64::from(rate);
        if state.duration > 0.0 {
            projected.min(state.duration)
        } else {
            projected
        }
    }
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
    #[cfg(not(target_arch = "wasm32"))]
    spectrum_clock: Stored<SpectrumClock>,
    seek_revision: Signal<u64>,
    pub state: Signal<ViewState>,
    pub active: Signal<bool>,
    pub desired: Signal<bool>,
    pub volume: Signal<PreviewVolume>,
    pub rate: Signal<f32>,
}

impl Playback {
    pub fn new(source: Result<Source, String>) -> Self {
        let (engine, error) =
            match source.and_then(|source| create_player(&source).map(|player| (source, player))) {
                Ok((source, player)) => (Some(Engine { player, source }), None),
                Err(error) => (None, Some(error)),
            };
        let state = Self {
            active: signal(engine.is_some()),
            engine: stored(engine),
            #[cfg(not(target_arch = "wasm32"))]
            spectrum_clock: stored(SpectrumClock::default()),
            seek_revision: signal(0),
            state: signal(ViewState {
                failed: error,
                ..Default::default()
            }),
            desired: signal(false),
            volume: signal(PreviewVolume::default()),
            rate: signal(1.0),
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
        #[cfg(not(target_arch = "wasm32"))]
        match &event {
            AudioEvent::Progress { position, .. } => {
                if !self
                    .spectrum_clock
                    .with(|clock| clock.progress(nsh_core::time::now(), position.as_secs_f64()))
                {
                    return;
                }
            }
            AudioEvent::Playing | AudioEvent::Paused | AudioEvent::Buffer { .. } => {
                self.rebase_spectrum()
            }
            _ => {}
        }
        match event {
            AudioEvent::Load { duration } => self.state.update(|s| {
                s.duration = duration.unwrap_or_default().as_secs_f64();
                s.loaded = true;
                s.failed = None;
            }),
            AudioEvent::Playing if self.desired.get_untracked() => self.state.update(|s| {
                s.playing = true;
                s.ended = false;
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
                    s.ended = true;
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
            #[cfg(not(target_arch = "wasm32"))]
            self.rebase_spectrum();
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
        self.seek_revision
            .update(|revision| *revision = revision.wrapping_add(1));
        #[cfg(not(target_arch = "wasm32"))]
        self.spectrum_clock
            .with(|clock| clock.seek(nsh_core::time::now(), seconds));
        self.call(|player| player.seek(Duration::from_secs_f64(seconds)));
        self.state.update(|s| {
            s.position = seconds;
            if seconds < s.duration {
                s.ended = false;
            }
        });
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
        #[cfg(not(target_arch = "wasm32"))]
        self.rebase_spectrum();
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

    #[cfg(not(target_arch = "wasm32"))]
    fn rebase_spectrum(self) {
        // Freeze at the interpolated playhead before pausing or changing
        // rate. On resume, restart from that point, not the last UI tick.
        let at = nsh_core::time::now();
        self.state.with_untracked(|state| {
            self.spectrum_clock.with(|clock| {
                clock.rebase(at, self.rate.get_untracked(), state);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{BARS, PreviewVolume, spectrum::probe};

    fn change_pitch_wav(frames: u32) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        {
            let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
            for index in 0..frames {
                let pitch = if index < frames / 2 { 440.0 } else { 2_300.0 };
                let phase = std::f32::consts::TAU * index as f32 * pitch / 16_000.0;
                writer.write_sample((phase.sin() * 5000.0) as i16).unwrap();
            }
            writer.finalize().unwrap();
        }
        cursor.into_inner()
    }

    /// Feed real Wwise containers through the browser file picker, decoder and
    /// visualizer without requiring any game assets or external codec tools.
    #[test]
    fn write_wem_waveform_fixtures_when_requested() {
        use wem_audio_worker::{ConvertRequest, ExportTarget};

        let Some(dir) = std::env::var_os("NSH_AUDIO_FIXTURE_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        let wav = change_pitch_wav(70_400); // 4.4 s, like the compressed test clips.
        for (stem, target) in [
            ("two-tone-pcm", ExportTarget::PcmWem),
            ("two-tone-adpcm", ExportTarget::AdpcmWem),
        ] {
            let encoded = wem_audio_worker::convert(ConvertRequest {
                name: format!("{stem}.wav"),
                data: wav.clone(),
                target,
            })
            .unwrap();
            std::fs::write(dir.join(encoded.name), encoded.data).unwrap();
        }
    }

    #[test]
    fn sampled_spectrum_follows_playhead_and_distinguishes_tone_bands() {
        let wav = change_pitch_wav(32_000);
        let peak = |levels: [f32; BARS]| {
            levels
                .into_iter()
                .enumerate()
                .max_by(|(_, left), (_, right)| left.total_cmp(right))
                .unwrap()
                .0
        };
        let low = probe(&wav, 0.3).unwrap();
        let high = probe(&wav, 1.3).unwrap();
        let (low_band, high_band) = (peak(low), peak(high));
        assert!((3..=7).contains(&low_band), "440 Hz peak: band {low_band}");
        assert!(
            (13..=20).contains(&high_band),
            "2300 Hz peak: band {high_band}"
        );
        assert!(low[low_band] > high[low_band] + 0.1);
        assert!(high[high_band] > low[high_band] + 0.1);
    }

    #[test]
    fn unsupported_preview_has_no_spectrum() {
        assert!(probe(b"not PCM audio", 0.0).is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_meter_moves_between_progress_events_and_resyncs_on_seek() {
        use super::{SpectrumClock, ViewState};
        use std::time::{Duration, Instant};

        let wav = change_pitch_wav(32_000);
        let at = Instant::now();
        let ms = Duration::from_millis;
        let mut state = ViewState {
            position: 0.85,
            duration: 2.0,
            playing: true,
            ..Default::default()
        };
        let mut clock = SpectrumClock::default();
        assert_eq!(clock.position(at, 1.0, &state), state.position);
        clock.anchor(at, state.position);
        let before = probe(&wav, clock.position(at + ms(33), 1.0, &state)).unwrap();
        let after = probe(&wav, clock.position(at + ms(220), 1.0, &state)).unwrap();
        let peak = |bands: [f32; BARS], range: std::ops::Range<usize>| {
            bands[range].iter().copied().fold(0.0_f32, f32::max)
        };
        assert!(peak(before, 0..12) > peak(before, 12..BARS));
        assert!(peak(after, 12..BARS) > peak(after, 0..12));
        assert_eq!(
            state.position, 0.85,
            "projection did not change transport time"
        );
        assert_eq!(
            clock.position(at + ms(2000), 1.0, &state),
            clock.position(at + nsh_core::audio::PROGRESS_INTERVAL * 2, 1.0, &state),
            "meter does not advance indefinitely without real progress"
        );

        clock.anchor(at + ms(250), 0.5);
        assert_eq!(clock.position(at + ms(250), 2.0, &state), 0.5);
        assert_eq!(clock.position(at + ms(500), 2.0, &state), 1.0);
        clock.rebase(at + ms(500), 2.0, &state);
        state.buffering = true;
        assert_eq!(clock.position(at + ms(1500), 2.0, &state), 1.0);
        state.buffering = false;
        state.playing = false;
        clock.rebase(at + ms(2000), 2.0, &state);
        state.playing = true;
        let resumed = clock.position(at + ms(2320), 0.75, &state);
        assert!(
            (resumed - 1.24).abs() < 1e-6,
            "slow playback froze or rewound at {resumed}"
        );
        clock.rebase(at + ms(2320), 0.75, &state);
        assert!((clock.position(at + ms(2420), 2.0, &state) - 1.44).abs() < 1e-6);
        clock.anchor(at + ms(2500), 1.9);
        assert_eq!(clock.position(at + ms(2700), 2.0, &state), 2.0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_meter_ignores_late_ticks_from_before_a_seek() {
        use super::{SpectrumClock, ViewState};
        use std::time::{Duration, Instant};

        let now = Instant::now();
        let ms = Duration::from_millis;
        let state = ViewState {
            playing: true,
            ..Default::default()
        };
        let mut clock = SpectrumClock::default();
        clock.seek(now, 1.83);
        assert!(clock.progress(now + ms(10), 1.83));
        assert!(!clock.progress(now + ms(11), 0.74));
        assert!((clock.position(now + ms(30), 1.0, &state) - 1.85).abs() < 1e-6);

        clock.seek(now + ms(40), 0.2);
        assert!(!clock.progress(now + ms(45), 1.83));
        assert!(clock.progress(now + ms(80), 0.28));
        // A backend correction after the guard expires is authoritative.
        assert!(clock.progress(now + ms(300), 0.12));
        assert_eq!(clock.position(now + ms(300), 1.0, &state), 0.12);
    }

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
