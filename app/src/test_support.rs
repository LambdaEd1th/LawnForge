//! Test-only input builders. Desktop fixture writers run only when requested.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod fixtures;

pub(crate) fn change_pitch_wav(frames: u32) -> Vec<u8> {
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
