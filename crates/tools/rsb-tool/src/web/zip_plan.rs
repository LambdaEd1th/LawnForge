//! Seekable stored-ZIP writer that retains only headers, not the payloads.
//!
//! `zip` still owns naming, local-header fixups, CRC32, and ZIP64. The Web
//! worker writes the same payload slices at their virtual archive offsets.
use crate::resources::actions::ResourceZip;
use std::{
    cell::RefCell,
    io::{self, Seek, SeekFrom, Write},
    rc::Rc,
};

pub const ZIP_CHUNK_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum ZipPiece {
    Header { offset: u64, bytes: Vec<u8> },
    Payload(u32),
}

#[derive(Default, Clone)]
struct HeaderWriter(Rc<RefCell<Headers>>);

#[derive(Default)]
struct Headers {
    position: u64,
    length: u64,
    writing_payload: bool,
    chunks: Vec<HeaderChunk>,
}

struct HeaderChunk {
    offset: u64,
    bytes: Vec<u8>,
}

impl Write for HeaderWriter {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        let mut state = self.0.borrow_mut();
        let Headers {
            position,
            length,
            writing_payload,
            chunks,
        } = &mut *state;
        if *position > *length {
            return Err(io::Error::other("ZIP write beyond the end of the archive"));
        }
        if *writing_payload {
            if *position != *length {
                return Err(io::Error::other(
                    "ZIP payload is not at the end of the archive",
                ));
            }
            *position = position
                .checked_add(input.len() as u64)
                .ok_or_else(zip_overflow)?;
            *length = *position;
            return Ok(input.len());
        }

        let mut rest = input;
        while !rest.is_empty() {
            if *position < *length {
                // The zip library revisits the local header to patch CRC and
                // sizes. A seek into discarded payload bytes is never legal.
                let index = chunks.partition_point(|chunk| chunk.offset <= *position);
                let header = index.checked_sub(1).and_then(|index| chunks.get_mut(index));
                let header = header.ok_or_else(payload_overlap)?;
                let offset = *position - header.offset;
                if offset >= header.bytes.len() as u64 {
                    return Err(payload_overlap());
                }
                let offset = offset as usize;
                let count = rest.len().min(header.bytes.len() - offset);
                header.bytes[offset..offset + count].copy_from_slice(&rest[..count]);
                *position += count as u64;
                rest = &rest[count..];
            } else {
                let can_extend = chunks.last().is_some_and(|last| {
                    last.offset + last.bytes.len() as u64 == *position
                        && last.bytes.len() < ZIP_CHUNK_BYTES
                });
                if !can_extend {
                    chunks.push(HeaderChunk {
                        offset: *position,
                        bytes: Vec::new(),
                    });
                }
                let header = chunks.last_mut().expect("ZIP header chunk created");
                let count = rest.len().min(ZIP_CHUNK_BYTES - header.bytes.len());
                *position = position
                    .checked_add(count as u64)
                    .ok_or_else(zip_overflow)?;
                *length = *position;
                header.bytes.extend_from_slice(&rest[..count]);
                rest = &rest[count..];
            }
        }
        Ok(input.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn zip_overflow() -> io::Error {
    io::Error::other("ZIP offset overflow")
}

fn payload_overlap() -> io::Error {
    io::Error::other("ZIP header overlaps file payload")
}

impl Seek for HeaderWriter {
    fn seek(&mut self, seek: SeekFrom) -> io::Result<u64> {
        let mut state = self.0.borrow_mut();
        state.position = match seek {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(delta) => state.length.checked_add_signed(delta),
            SeekFrom::Current(delta) => state.position.checked_add_signed(delta),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid ZIP seek"))?;
        Ok(state.position)
    }
}

struct Payload {
    offset: u64,
    size: u64,
    index: u32,
}

pub struct ZipPlan {
    zip: ResourceZip<HeaderWriter>,
    writer: HeaderWriter,
    payloads: Vec<Payload>,
    remaining: u64,
    next: u32,
}

impl Default for ZipPlan {
    fn default() -> Self {
        let writer = HeaderWriter::default();
        Self {
            zip: ResourceZip::new(writer.clone()),
            writer,
            payloads: Vec::new(),
            remaining: 0,
            next: 0,
        }
    }
}

impl ZipPlan {
    pub fn begin_file(&mut self, path: &str, size: u64) -> Result<(), String> {
        if self.remaining != 0 {
            return Err("ZIP 中的上一个文件尚未写完".into());
        }
        let index = self.next;
        self.next = index.checked_add(1).ok_or("ZIP 文件数量超出限制")?;
        self.zip.start_entry(path, size)?;
        if size != 0 {
            let offset = self.writer.0.borrow().position;
            self.payloads.push(Payload {
                offset,
                size,
                index,
            });
        }
        self.remaining = size;
        Ok(())
    }

    pub fn write_chunk(&mut self, data: &[u8]) -> Result<u64, String> {
        let size = data.len() as u64;
        if size > self.remaining || data.len() > ZIP_CHUNK_BYTES {
            return Err("ZIP 分片超出文件范围或 4 MiB 限制".into());
        }
        let offset = {
            let mut writer = self.writer.0.borrow_mut();
            writer.writing_payload = true;
            writer.position
        };
        let result = self.zip.write_entry(data);
        self.writer.0.borrow_mut().writing_payload = false;
        result?;
        self.remaining -= size;
        Ok(offset)
    }

    pub fn finish(self) -> Result<Vec<ZipPiece>, String> {
        if self.remaining != 0 {
            return Err("ZIP 中存在未写完的文件".into());
        }
        let state = self.zip.finish()?;
        let mut state = state.0.borrow_mut();
        let mut headers = std::mem::take(&mut state.chunks).into_iter().peekable();
        let mut parts = Vec::with_capacity(headers.len() + self.payloads.len());
        let mut end = 0;
        let mut append = |offset: u64, size: u64, part: ZipPiece| -> Result<(), String> {
            if offset != end {
                return Err("ZIP 元数据与文件分片不连续".into());
            }
            end = end.checked_add(size).ok_or("ZIP 长度溢出")?;
            parts.push(part);
            Ok(())
        };
        for payload in self.payloads {
            while headers
                .peek()
                .is_some_and(|header| header.offset < payload.offset)
            {
                let header = headers.next().expect("header inspected");
                append(
                    header.offset,
                    header.bytes.len() as u64,
                    ZipPiece::Header {
                        offset: header.offset,
                        bytes: header.bytes,
                    },
                )?;
            }
            append(
                payload.offset,
                payload.size,
                ZipPiece::Payload(payload.index),
            )?;
        }
        for header in headers {
            append(
                header.offset,
                header.bytes.len() as u64,
                ZipPiece::Header {
                    offset: header.offset,
                    bytes: header.bytes,
                },
            )?;
        }
        if end != state.length {
            return Err("ZIP 输出长度不匹配".into());
        }
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn split_headers_and_payloads_reproduce_the_seekable_zip_byte_for_byte() {
        let large: Vec<u8> = (0..ZIP_CHUNK_BYTES + 53).map(|i| (i % 251) as u8).collect();
        let files: [(&str, &[u8]); 6] = [
            ("../data/空.txt", b""),
            ("../data/large.bin", &large),
            (r"data\LARGE.bin", b"duplicate path"),
            ("images/图集.png", b"\x89PNG"),
            ("note.txt", b"stored text"),
            ("last", b""),
        ];
        let mut legacy = ResourceZip::memory();
        let mut plan = ZipPlan::default();
        for (path, bytes) in files {
            legacy.add(path, bytes).unwrap();
            plan.begin_file(path, bytes.len() as u64).unwrap();
            for chunk in bytes.chunks(ZIP_CHUNK_BYTES) {
                plan.write_chunk(chunk).unwrap();
            }
        }

        let mut actual = Vec::new();
        let mut header_bytes = 0;
        let mut file_indexes = Vec::new();
        for piece in plan.finish().unwrap() {
            match piece {
                ZipPiece::Header { offset, bytes } => {
                    assert_eq!(offset, actual.len() as u64);
                    assert!(bytes.len() <= ZIP_CHUNK_BYTES);
                    header_bytes += bytes.len();
                    actual.extend(bytes);
                }
                ZipPiece::Payload(index) => {
                    file_indexes.push(index);
                    actual.extend_from_slice(files[index as usize].1);
                }
            }
        }
        assert_eq!(file_indexes, [1, 2, 3, 4], "empty entries store no payload");
        assert!(
            header_bytes < 4096,
            "payload cannot grow the metadata buffer"
        );
        assert_eq!(actual, legacy.into_bytes().unwrap());
        let mut reader = zip::ZipArchive::new(Cursor::new(actual)).unwrap();
        assert_eq!(reader.len(), files.len());
        assert_eq!(
            reader.by_index(2).unwrap().name().unwrap().as_ref(),
            "data/LARGE (2).bin"
        );
    }

    #[test]
    fn incomplete_sources_and_oversize_chunks_are_rejected() {
        let mut incomplete = ZipPlan::default();
        incomplete.begin_file("a", 2).unwrap();
        incomplete.write_chunk(b"a").unwrap();
        assert!(incomplete.begin_file("b", 0).is_err());
        assert!(incomplete.write_chunk(b"ab").is_err());
        assert!(incomplete.finish().is_err());

        let mut plan = ZipPlan::default();
        let bytes = vec![7; ZIP_CHUNK_BYTES + 1];
        plan.begin_file("large", bytes.len() as u64).unwrap();
        assert!(plan.write_chunk(&bytes).is_err());
        for slice in bytes.chunks(ZIP_CHUNK_BYTES) {
            plan.write_chunk(slice).unwrap();
        }
        assert!(plan.finish().is_ok());
    }

    #[test]
    fn zip64_entry_count_and_its_metadata_still_use_bounded_pieces() {
        let count = usize::from(u16::MAX) + 1;
        let mut plan = ZipPlan::default();
        for i in 0..count {
            plan.begin_file(&format!("entry-{i:05}"), 0).unwrap();
        }
        let parts = plan.finish().unwrap();
        assert!(parts.len() > 1);
        let mut bytes = Vec::new();
        for part in parts {
            let ZipPiece::Header {
                offset,
                bytes: part,
            } = part
            else {
                panic!("empty entry has a payload");
            };
            assert_eq!(offset, bytes.len() as u64);
            assert!(part.len() <= ZIP_CHUNK_BYTES);
            bytes.extend(part);
        }
        let mut reader = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(reader.len(), count);
        assert_eq!(
            reader.by_index(count - 1).unwrap().name().unwrap().as_ref(),
            "entry-65535"
        );
    }
}
