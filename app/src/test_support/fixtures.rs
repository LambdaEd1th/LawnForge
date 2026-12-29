//! Fixtures for scripts/ui-tests/build-nsh-fixtures.sh. Each write_ test
//! can be enabled independently by setting its destination directory.
mod animation;
pub(crate) mod archives;
mod audio;
mod newton;

use rsb_archive::{RsbArchiveEdit, RsgPacketAddition, RsgPacketGroup, UnpackedFile};

fn file(path: &str, data: Vec<u8>) -> UnpackedFile {
    UnpackedFile {
        path: path.into(),
        data,
        is_part1: false,
        part1_info: None,
    }
}

fn rebuild(base: &[u8], name: &str, files: Vec<UnpackedFile>) -> Vec<u8> {
    rsb_archive::rebuild_rsb(
        base,
        &RsbArchiveEdit {
            added_packets: vec![RsgPacketAddition {
                name: name.into(),
                version: 4,
                compression_flags: 3,
                files,
                group: Some(RsgPacketGroup {
                    name: name.into(),
                    is_composite: false,
                    category: ["0".into(), String::new()],
                }),
            }],
            ..Default::default()
        },
    )
    .unwrap()
}
