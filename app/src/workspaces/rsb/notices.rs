//! Resolve an edit's outcome after the background transaction commits.
use nsh_core::t;
use rsb_tool::{archive::packet_edit::FileOutcome, archive::packets::PacketOutcome};

pub(super) fn packet(outcome: PacketOutcome) -> String {
    let message = match outcome {
        PacketOutcome::Unchanged => return t!("rsb-edit.packet-unchanged"),
        PacketOutcome::Created(name) => t!("rsb-edit.packet-created", name = name),
        PacketOutcome::Modified(name) => t!("rsb-edit.packet-modified", name = name),
        PacketOutcome::Renamed(name) => t!("rsb-edit.packet-renamed", name = name),
        PacketOutcome::Replaced { name, files } => {
            t!("rsb-edit.packet-replaced", name = name, count = files)
        }
        PacketOutcome::Removed {
            first,
            packets,
            textures,
        } => {
            let name = if packets == 1 {
                format!("RSG {first}")
            } else {
                t!("rsb-edit.packets", count = packets)
            };
            if textures == 0 {
                t!("rsb-edit.deleted", name = name)
            } else {
                t!("rsb-edit.textures-deleted", name = name, count = textures)
            }
        }
    };
    t!("rsb-edit.pending", message = message)
}

pub(super) fn file(outcome: FileOutcome, packed: bool) -> String {
    let message = match outcome {
        FileOutcome::FolderCreated(name) => t!("rsb-edit.folder-created", name = name),
        FileOutcome::Added(count) => t!("rsb-edit.files-added", count = count),
        FileOutcome::Replaced(path) => t!("rsb-edit.replaced", path = path),
        FileOutcome::Renamed(path) => t!("rsb-edit.renamed", path = path),
        FileOutcome::SelectionDeleted { items, files } => {
            t!("rsb-edit.selection-deleted", items = items, files = files)
        }
        FileOutcome::Deleted(path) => t!("rsb-edit.deleted", name = path),
        FileOutcome::FolderRenamed(path) => t!("rsb-edit.folder-renamed", path = path),
        FileOutcome::FolderDeleted { path, files: 0 } => {
            t!("rsb-edit.empty-deleted", path = path)
        }
        FileOutcome::FolderDeleted { path, files } => {
            t!("rsb-edit.folder-deleted", path = path, files = files)
        }
        FileOutcome::TextureAdded(path) => t!("rsb-edit.texture-added", path = path),
        FileOutcome::Unchanged => t!("rsb-edit.unchanged"),
        FileOutcome::Modified(path) => t!("rsb-edit.modified", path = path),
    };
    if packed {
        t!("rsb-edit.pending", message = message)
    } else {
        message
    }
}

pub(super) fn save_issue(issue: rsb_tool::archive::checks::SaveIssue) -> String {
    use rsb_tool::archive::checks::SaveIssue;
    match issue {
        SaveIssue::AmbiguousProfile(profile) => {
            let name = match profile {
                rsb_archive::RsgProfile::Standard => t!("rsb-profile-standard"),
                rsb_archive::RsgProfile::China => t!("rsb-profile-china"),
            };
            t!("rsb-check-profile", name = name)
        }
        SaveIssue::Manifest(diff) => t!(
            "rsb-check-pair",
            name = diff.stem,
            rton = diff.rton_only,
            newton = diff.newton_only,
            slots = diff.changed_slots,
            example = diff.example
        ),
        SaveIssue::MissingManifest(name) => t!("rsb-check-missing", name = name),
        SaveIssue::Unchecked(error) => t!("rsb-check-error", error = error),
    }
}
