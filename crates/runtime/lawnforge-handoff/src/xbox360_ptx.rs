//! PvZ Xbox 360 textures carry their description after the BC3 data. The
//! browser and the image worker must agree on what counts as a texture.

#[derive(Debug, Clone, Copy)]
pub struct Xbox360Ptx<'a> {
    width: u32,
    height: u32,
    pitch: usize,
    data: &'a [u8],
}

impl<'a> Xbox360Ptx<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        let (data, footer) = bytes.split_last_chunk::<16>()?;
        // Linear DXT5 with the GPU's 8-in-16 byte swap.
        if footer[12..] != 0x1a20_0054u32.to_le_bytes() {
            return None;
        }
        let width = u32::from_be_bytes(footer[0..4].try_into().ok()?);
        let height = u32::from_be_bytes(footer[4..8].try_into().ok()?);
        let pitch = u32::from_be_bytes(footer[8..12].try_into().ok()?);
        // The encoder advances to the next 128-pixel boundary even for
        // exact multiples. Storage also includes four extra pixel rows.
        if width == 0
            || height == 0
            || u64::from(pitch) != (u64::from(width) / 128 + 1) * 512
            || data.len() as u64 != (u64::from(height) + 4) * u64::from(pitch / 4)
        {
            return None;
        }
        Some(Self {
            width,
            height,
            pitch: pitch as usize,
            data,
        })
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Visible blocks in each four-pixel row, still in Xbox byte order.
    pub fn block_rows(&self) -> impl Iterator<Item = &'a [u8]> {
        let row_bytes = self.width.div_ceil(4) as usize * 16;
        self.data
            .chunks_exact(self.pitch)
            .take(self.height.div_ceil(4) as usize)
            .map(move |row| &row[..row_bytes])
    }
}
