//! Stream local previews without changing the source or converter output.
use std::{future::poll_fn, io::Cursor, time::Duration};

use nsh_core::{
    audio::{AudioEvent, PlayerSettings},
    element::{Stored, stored},
    prelude::*,
    time::Instant,
};
use wem_audio_worker::PreparedAudio;

#[cfg(target_os = "linux")]
mod linux;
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
            let waveform = Spectrum::from_wav(&audio.playback);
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
    let waveform = Spectrum::from_wav(&audio.playback);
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

const FFT_LEN: usize = 256;
const VISUAL_SAMPLE_RATE: u32 = 48_000;
const MAX_SPECTRUM_FRAMES: usize = 384;
const MAX_VISUAL_INPUT_RATE: u32 = 192_000;
const MAX_WAV_WINDOW: usize = FFT_LEN * (MAX_VISUAL_INPUT_RATE / VISUAL_SAMPLE_RATE) as usize;

/// NSH's cross-platform transport doesn't expose an audio analyzer. Sample
/// short PCM windows for the same 56 bands as the legacy analyzer, then use
/// the backend's actual playhead when drawing. Keep less than 22 KiB of
/// metadata per file, no whole-file playback copy, and no per-frame FFT.
struct Spectrum {
    span: f32,
    frames: Box<[[u8; BARS]]>,
}

impl Spectrum {
    fn from_wav(bytes: &[u8]) -> Option<Self> {
        let mut wav = hound::WavReader::new(Cursor::new(bytes)).ok()?;
        let spec = wav.spec();
        let frames = wav.duration();
        let channels = usize::from(spec.channels);
        if frames == 0
            || !(8_000..=MAX_VISUAL_INPUT_RATE).contains(&spec.sample_rate)
            || !(1..=8).contains(&channels)
        {
            return None;
        }

        let step = spec.sample_rate as f32 / VISUAL_SAMPLE_RATE as f32;
        let read_len = (((FFT_LEN - 1) as f32 * step) as usize + 2).min(MAX_WAV_WINDOW);
        let last = frames.saturating_sub(read_len as u32);
        let span = last as f32 / spec.sample_rate as f32;
        let count = ((span / 0.03).ceil() as usize + 1).min(MAX_SPECTRUM_FRAMES);
        let scale = (1_u32 << spec.bits_per_sample.saturating_sub(1).min(31)) as f32;
        let blackman: [f32; FFT_LEN] = std::array::from_fn(|index| {
            let phase = std::f32::consts::TAU * index as f32 / FFT_LEN as f32;
            0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos()
        });
        let mut atlas = Vec::with_capacity(count);
        for slice in 0..count {
            let start = (slice as u64 * u64::from(last) / (count - 1).max(1) as u64) as u32;
            let mut mono = [0.0_f32; MAX_WAV_WINDOW];
            wav.seek(start).ok()?;
            let window = &mut mono[..read_len];
            match spec.sample_format {
                hound::SampleFormat::Float => {
                    downmix(wav.samples::<f32>(), window, channels, |sample| sample)?;
                }
                hound::SampleFormat::Int => {
                    downmix(wav.samples::<i32>(), window, channels, |sample| {
                        sample as f32 / scale
                    })?;
                }
            }

            let pcm = std::array::from_fn(|index| {
                let at = index as f32 * step;
                let base = at as usize;
                (mono[base] + (mono[base + 1] - mono[base]) * at.fract()) * blackman[index]
            });
            atlas.push(spectrum_bars(pcm));
        }
        Some(Self {
            span,
            frames: atlas.into_boxed_slice(),
        })
    }

    fn at(&self, seconds: f64) -> [f32; BARS] {
        let last = self.frames.len() - 1;
        let cursor = (seconds as f32 / self.span.max(f32::EPSILON)).clamp(0.0, 1.0) * last as f32;
        let from = cursor as usize;
        let to = (from + 1).min(last);
        let alpha = cursor.fract();
        std::array::from_fn(|band| {
            let start = f32::from(self.frames[from][band]);
            let end = f32::from(self.frames[to][band]);
            (start + (end - start) * alpha) / 255.0
        })
    }
}

fn downmix<T>(
    samples: impl Iterator<Item = Result<T, hound::Error>>,
    output: &mut [f32],
    channels: usize,
    normalized: impl Fn(T) -> f32,
) -> Option<()> {
    for (index, sample) in samples.take(output.len() * channels).enumerate() {
        let sample = normalized(sample.ok()?);
        if sample.is_finite() {
            output[index / channels] += sample.clamp(-1.0, 1.0) / channels as f32;
        }
    }
    Some(())
}

fn spectrum_bars(pcm: [f32; FFT_LEN]) -> [u8; BARS] {
    let mut real = [0.0_f32; FFT_LEN];
    let mut imaginary = [0.0_f32; FFT_LEN];
    for (index, sample) in pcm.into_iter().enumerate() {
        real[index.reverse_bits() >> (usize::BITS - FFT_LEN.trailing_zeros())] = sample;
    }
    for stage in 1..=FFT_LEN.trailing_zeros() {
        let size = 1 << stage;
        let half = size / 2;
        for offset in 0..half {
            let (sin, cos) = (-std::f32::consts::TAU * offset as f32 / size as f32).sin_cos();
            for left in (offset..FFT_LEN).step_by(size) {
                let right = left + half;
                let re = real[right] * cos - imaginary[right] * sin;
                let im = real[right] * sin + imaginary[right] * cos;
                real[right] = real[left] - re;
                imaginary[right] = imaginary[left] - im;
                real[left] += re;
                imaginary[left] += im;
            }
        }
    }
    let bins: [f32; FFT_LEN / 2] = std::array::from_fn(|bin| {
        let power = (real[bin].powi(2) + imaginary[bin].powi(2)) / (FFT_LEN * FFT_LEN) as f32;
        ((10.0 * power.log10() + 88.0) / 70.0).clamp(0.0, 1.0)
    });
    std::array::from_fn(|band| (band_amount(band, |bin| bins[bin]) * 255.0).round() as u8)
}

// Same band mapping for the live Web Audio meter and the native PCM atlas.
fn band_amount(band: usize, sample: impl Fn(usize) -> f32) -> f32 {
    let position = band as f32 / (BARS - 1) as f32;
    let bin = (position.powf(1.55) * (FFT_LEN / 2) as f32 * 0.68).round() as usize;
    let amount = sample(bin) * 0.62 + sample(bin + 1) * 0.26 + sample(bin.saturating_sub(1)) * 0.12;
    amount.powf(1.22).max(0.045)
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
    _source: Source,
}

/// A visual-only projection between native position notifications (normally
/// every 250 ms). Never feed it back into transport, seek, or displayed time.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default)]
struct SpectrumClock(Option<(Instant, f64)>);

#[cfg(not(target_arch = "wasm32"))]
impl SpectrumClock {
    fn anchor(&mut self, at: Instant, position: f64) {
        self.0 = Some((at, position));
    }

    fn position(self, at: Instant, rate: f32, state: &ViewState) -> f64 {
        let Some((last, position)) = self.0 else {
            return state.position;
        };
        if !state.playing || state.buffering || state.ended {
            return state.position;
        }
        // Don't animate past a missing transport notification. A later
        // authoritative progress update will bring the meter back in sync.
        let elapsed = at
            .saturating_duration_since(last)
            .min(nsh_core::audio::PROGRESS_INTERVAL);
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
    pub state: Signal<ViewState>,
    pub active: Signal<bool>,
    pub desired: Signal<bool>,
    pub volume: Signal<PreviewVolume>,
    pub rate: Signal<f32>,
}

impl Playback {
    pub fn spectrum(self, frame: Instant) -> Option<[f32; BARS]> {
        let at = self.state.with(|state| {
            if !state.playing || state.buffering {
                return None;
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = frame;
                Some(state.position)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some(
                self.spectrum_clock
                    .with(|clock| clock.position(frame, self.rate.get(), state)),
            )
        })?;
        self.engine.with(|slot| {
            let engine = slot.as_ref()?;
            #[cfg(target_arch = "wasm32")]
            if let Some(levels) = engine.player.analyser() {
                return Some(levels);
            }
            Some(engine._source.waveform.as_ref()?.at(at))
        })
    }

    pub fn new(source: Result<Source, String>) -> Self {
        let (engine, error) =
            match source.and_then(|source| create_player(&source).map(|player| (source, player))) {
                Ok((source, player)) => (
                    Some(Engine {
                        player,
                        _source: source,
                    }),
                    None,
                ),
                Err(error) => (None, Some(error)),
            };
        let state = Self {
            active: signal(engine.is_some()),
            engine: stored(engine),
            #[cfg(not(target_arch = "wasm32"))]
            spectrum_clock: stored(SpectrumClock::default()),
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
            AudioEvent::Progress { position, .. } => self.anchor_spectrum(position.as_secs_f64()),
            AudioEvent::Playing if self.desired.get_untracked() => {
                self.anchor_spectrum(self.state.with_untracked(|state| state.position));
            }
            AudioEvent::Buffer { buffering: false }
                if self.state.with_untracked(|state| state.buffering) =>
            {
                self.anchor_spectrum(self.state.with_untracked(|state| state.position));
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
        #[cfg(not(target_arch = "wasm32"))]
        self.anchor_spectrum(seconds);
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
        {
            let at = nsh_core::time::now();
            let position = self.state.with_untracked(|state| {
                self.spectrum_clock
                    .with(|clock| clock.position(at, current, state))
            });
            self.spectrum_clock.with(|clock| clock.anchor(at, position));
        }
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
    fn anchor_spectrum(self, position: f64) {
        let at = nsh_core::time::now();
        self.spectrum_clock.with(|clock| clock.anchor(at, position));
    }
}

#[cfg(test)]
mod tests {
    use super::{BARS, MAX_SPECTRUM_FRAMES, PreviewVolume, Spectrum};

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
        let atlas = Spectrum::from_wav(&wav).expect("PCM spectrum");
        assert!((2..=MAX_SPECTRUM_FRAMES).contains(&atlas.frames.len()));
        let peak = |levels: [f32; BARS]| {
            levels
                .into_iter()
                .enumerate()
                .max_by(|(_, left), (_, right)| left.total_cmp(right))
                .unwrap()
                .0
        };
        let low = atlas.at(0.3);
        let high = atlas.at(1.3);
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
        assert!(Spectrum::from_wav(b"not PCM audio").is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_meter_moves_between_progress_events_and_resyncs_on_seek() {
        use super::{SpectrumClock, ViewState};
        use std::time::{Duration, Instant};

        let atlas = Spectrum::from_wav(&change_pitch_wav(32_000)).unwrap();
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
        let before = atlas.at(clock.position(at + ms(33), 1.0, &state));
        let after = atlas.at(clock.position(at + ms(220), 1.0, &state));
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
            clock.position(at + nsh_core::audio::PROGRESS_INTERVAL, 1.0, &state),
            "meter does not advance indefinitely without real progress"
        );

        clock.anchor(at + ms(250), 0.5);
        assert_eq!(clock.position(at + ms(250), 2.0, &state), 0.5);
        assert_eq!(clock.position(at + ms(500), 2.0, &state), 1.0);
        state.position = 0.75;
        state.buffering = true;
        assert_eq!(clock.position(at + ms(500), 2.0, &state), 0.75);
        state.buffering = false;
        state.playing = false;
        assert_eq!(clock.position(at + ms(500), 2.0, &state), 0.75);
        state.playing = true;
        clock.anchor(at + ms(500), 1.9);
        assert_eq!(clock.position(at + ms(700), 2.0, &state), 2.0);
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
