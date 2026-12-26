//! The WEM meter reads the same preview as the player. Each observation is a
//! trailing FFT window, not an interpolation across an entire file's peaks.
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};
use std::{io::Cursor, ops::Range};

use super::BARS;

pub(super) const FFT_LEN: usize = 256;
pub(super) const MIN_DB: f32 = -88.0;
pub(super) const MAX_DB: f32 = -18.0;
pub(super) const SMOOTHING: f32 = 0.76;
const BINS: usize = FFT_LEN / 2;
const VISUAL_RATE: u32 = 48_000;
const MAX_RATE: u32 = 192_000;
const MAX_WINDOW: usize = FFT_LEN * (MAX_RATE / VISUAL_RATE) as usize;

#[derive(Clone, Copy)]
struct Pcm {
    spec: hound::WavSpec,
    sample_bytes: u16,
    offset: usize,
    frames: usize,
}

impl Pcm {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let wav = hound::WavReader::new(Cursor::new(bytes)).ok()?;
        let spec = wav.spec();
        let frames = wav.duration() as usize;
        if frames == 0
            || !(8_000..=MAX_RATE).contains(&spec.sample_rate)
            || !(1..=8).contains(&spec.channels)
        {
            return None;
        }
        // Hound leaves the cursor immediately after the data chunk's size.
        // Use its actual stride: a 24-bit sample may occupy four bytes.
        let offset = wav.into_inner().position() as usize;
        let size = u32::from_le_bytes(bytes.get(offset.checked_sub(4)?..offset)?.try_into().ok()?)
            as usize;
        let samples = frames.checked_mul(usize::from(spec.channels))?;
        if size > bytes.len().checked_sub(offset)? || !size.is_multiple_of(samples) {
            return None;
        }
        let sample_bytes = u16::try_from(size / samples).ok()?;
        if !matches!(sample_bytes, 1..=4) {
            return None;
        }
        Some(Self {
            spec,
            sample_bytes,
            offset,
            frames,
        })
    }

    fn range(self, seconds: f64) -> Range<usize> {
        let stride = usize::from(self.sample_bytes) * usize::from(self.spec.channels);
        let rate = self.spec.sample_rate;
        let end = ((seconds * f64::from(rate)) as usize).min(self.frames);
        let len = (FFT_LEN as u32 * rate).div_ceil(VISUAL_RATE) as usize;
        let start = end.saturating_sub(len);
        self.offset + start * stride..self.offset + end * stride
    }

    fn magnitudes(self, mut bytes: &[u8]) -> Option<[f32; BINS]> {
        use hound::{Sample, SampleFormat};
        let mut mono = [0.0_f32; MAX_WINDOW];
        let spec = self.spec;
        let channels = usize::from(spec.channels);
        let len = bytes.len() / (usize::from(self.sample_bytes) * channels);
        let frame = mono.get_mut(MAX_WINDOW.checked_sub(len)?..)?;
        let bits = spec.bits_per_sample;
        let scale = (1_u32 << bits.saturating_sub(1).min(31)) as f32;
        for slot in frame {
            for _ in 0..channels {
                let value = match spec.sample_format {
                    SampleFormat::Float => {
                        f32::read(&mut bytes, spec.sample_format, self.sample_bytes, bits).ok()?
                    }
                    SampleFormat::Int => {
                        i32::read(&mut bytes, spec.sample_format, self.sample_bytes, bits).ok()?
                            as f32
                            / scale
                    }
                };
                if value.is_finite() {
                    *slot += value.clamp(-1.0, 1.0) / channels as f32;
                }
            }
        }

        // Left-pad the very first frames with silence. Never read ahead of
        // the playhead, even if a transient is just about to start.
        let step = spec.sample_rate as f32 / VISUAL_RATE as f32;
        let pcm = std::array::from_fn(|n| {
            let at = MAX_WINDOW as f32 - (FFT_LEN - n) as f32 * step;
            let left = at as usize;
            let right = (left + 1).min(MAX_WINDOW - 1);
            let value = mono[left] + (mono[right] - mono[left]) * at.fract();
            let phase = std::f32::consts::TAU * n as f32 / FFT_LEN as f32;
            value * (0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos())
        });
        let mut bins = magnitudes(pcm);
        // Linear upsampling can mirror treble into bins above the original
        // Nyquist limit. Those are not frequencies in the sound we play.
        let cutoff = (BINS as u32 * spec.sample_rate).div_ceil(VISUAL_RATE) as usize;
        bins[cutoff.min(BINS)..].fill(0.0);
        Some(bins)
    }
}

/// Normally Web Audio supplies the live bins. When it isn't available, slice
/// the existing media Blob; don't retain another copy in the Wasm heap.
#[derive(Clone)]
pub(super) struct Spectrum {
    pcm: Pcm,
    #[cfg(target_arch = "wasm32")]
    blob: web_sys::Blob,
    #[cfg(not(target_arch = "wasm32"))]
    file: Arc<Mutex<File>>,
}

impl Spectrum {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn from_file(bytes: &[u8], file: &tempfile::NamedTempFile) -> Option<Self> {
        Some(Self {
            pcm: Pcm::parse(bytes)?,
            file: Arc::new(Mutex::new(file.reopen().ok()?)),
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn from_blob(bytes: &[u8], blob: web_sys::Blob) -> Option<Self> {
        Some(Self {
            pcm: Pcm::parse(bytes)?,
            blob,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) async fn at(self, seconds: f64) -> Option<[f32; BINS]> {
        // One small read per displayed sample. Both I/O and the FFT run
        // outside the UI thread, and the animation never queues a second read.
        nsh_core::element::blocking(move || self.read_at(seconds))
            .await
            .ok()?
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_at(&self, seconds: f64) -> Option<[f32; BINS]> {
        let range = self.pcm.range(seconds);
        let mut bytes = vec![0; range.len()];
        let mut file = self.file.lock().ok()?;
        file.seek(SeekFrom::Start(range.start as u64)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        drop(file);
        self.pcm.magnitudes(&bytes)
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) async fn at(self, seconds: f64) -> Option<[f32; BINS]> {
        use wasm_bindgen_futures::JsFuture;

        let range = self.pcm.range(seconds);
        let chunk = self
            .blob
            .slice_with_f64_and_f64(range.start as f64, range.end as f64)
            .ok()?;
        let buffer = JsFuture::from(chunk.array_buffer()).await.ok()?;
        self.pcm
            .magnitudes(&js_sys::Uint8Array::new(&buffer).to_vec())
    }
}

fn magnitudes(pcm: [f32; FFT_LEN]) -> [f32; BINS] {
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
    std::array::from_fn(|bin| real[bin].hypot(imaginary[bin]) / FFT_LEN as f32)
}

/// AnalyserNode smooths linear magnitudes *before* converting to dB and
/// quantising. This is separate from the 56 bars' attack/release envelope.
pub(super) struct History([f32; BINS]);

impl Default for History {
    fn default() -> Self {
        Self([0.0; BINS])
    }
}

impl History {
    pub(super) fn update(&mut self, frame: [f32; BINS]) -> [f32; BARS] {
        let bytes = std::array::from_fn(|i| {
            let magnitude = self.0[i] * SMOOTHING + frame[i] * (1.0 - SMOOTHING);
            self.0[i] = magnitude;
            let db = 20.0 * magnitude.log10();
            ((db - MIN_DB) * 255.0 / (MAX_DB - MIN_DB)).clamp(0.0, 255.0) as u8
        });
        bands(&bytes)
    }
}

pub(super) fn bands(bins: &[u8; BINS]) -> [f32; BARS] {
    std::array::from_fn(|band| {
        let position = band as f32 / (BARS - 1) as f32;
        let bin = (position.powf(1.55) * BINS as f32 * 0.68).round() as usize;
        let amount = f32::from(bins[bin]) * 0.62
            + f32::from(bins[bin + 1]) * 0.26
            + f32::from(bins[bin.saturating_sub(1)]) * 0.12;
        (amount / 255.0).powf(1.22).max(0.045)
    })
}

#[cfg(test)]
pub(super) fn probe(bytes: &[u8], seconds: f64) -> Option<[f32; BARS]> {
    let pcm = Pcm::parse(bytes)?;
    Some(History::default().update(pcm.magnitudes(&bytes[pcm.range(seconds)])?))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn wem_meter_catches_an_isolated_hit_in_a_long_preview_without_anticipating_it() {
    use std::io::Write;

    // A 40 ms burst halfway through a minute falls between the nearest
    // two points of a 384-snapshot overview. Read the actual backing file.
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut wav, spec).unwrap();
    let start = 30 * spec.sample_rate;
    for i in 0..2 * start {
        let sample = if (start..start + 640).contains(&i) {
            let phase =
                std::f32::consts::TAU * (i - start) as f32 * 2250.0 / spec.sample_rate as f32;
            (phase.sin() * 16_000.0) as i16
        } else {
            0
        };
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(wav.get_ref()).unwrap();
    let meter = Spectrum::from_file(wav.get_ref(), &file).unwrap();
    drop(wav);
    assert_eq!(meter.pcm.range(30.01).len(), 86 * 2);
    assert_eq!(meter.read_at(30.0).unwrap(), [0.0; BINS]);
    let hit = meter.read_at(30.01).unwrap();
    assert!(hit[12] > 0.08, "missing 2250 Hz peak: {}", hit[12]);
    assert!(hit[43..].iter().all(|v| *v == 0.0));
    let silence = meter.read_at(30.05).unwrap();
    assert_eq!(silence, [0.0; BINS]);

    let mut history = History::default();
    let peak = |bars: [f32; BARS]| bars.into_iter().fold(0.0, f32::max);
    let attack = peak(history.update(hit));
    let release = peak(history.update(silence));
    assert!(attack > 0.5 && release < attack && release > attack * 0.8);
    for _ in 0..24 {
        history.update(silence);
    }
    assert_eq!(history.update(silence), [0.045; BARS]);
    assert_eq!(meter.read_at(30.01).unwrap(), hit, "seek back to the hit");
}
