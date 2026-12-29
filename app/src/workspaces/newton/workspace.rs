use std::{
    collections::BTreeMap,
    sync::{Arc, RwLock},
};

use crate::ui::sections::Pane;
use lawnforge_handoff::ToolFile;
use newton_manifest::{
    Resource, ResourceGroup, ResourceManifest, ResourceType, Subgroup, ValidationProfile,
    ValidationReport,
};
use newton_tool::model::{
    GROUP_PAGE_SIZE, MANIFEST_FILE_ACCEPT, ManifestError, ManifestFormat, ManifestSelection,
    RECORD_PAGE_SIZE, append_group, append_record, decode_manifest, encode_manifest,
    manifest_export_name, remove_record,
};
use nsh_core::{
    element::{Stored, create_root, stored},
    prelude::*,
};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    i18n::{Message, message},
    platform::files::{Input, SelectedFile, save_file},
};

impl From<ManifestError> for Message {
    fn from(error: ManifestError) -> Self {
        match error {
            ManifestError::Decode(format, error) => {
                message!(
                    "common.parse-failed",
                    format = format.label(),
                    error = error
                )
            }
            ManifestError::InvalidTomlEncoding(error) => {
                message!("common.invalid-toml-encoding", error = error)
            }
            ManifestError::Encode(format, error) => {
                message!(
                    "common.encode-error",
                    format = format.label(),
                    error = error
                )
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ResourceNumber {
    Slot,
    Width,
    Height,
    X,
    Y,
    AtlasX,
    AtlasY,
    AtlasW,
    AtlasH,
    Columns,
    Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum NumberField {
    Slots,
    Group(usize),
    Subgroup(usize, usize),
    Resource(usize, usize, ResourceNumber),
}

impl NumberField {
    pub const fn required(self) -> bool {
        matches!(
            self,
            Self::Slots | Self::Resource(_, _, ResourceNumber::Slot)
        )
    }

    pub const fn signed(self) -> bool {
        matches!(
            self,
            Self::Resource(_, _, ResourceNumber::X | ResourceNumber::Y)
        )
    }

    fn text(self, manifest: &ResourceManifest) -> String {
        fn optional<T: ToString>(value: Option<T>) -> String {
            value.map(|value| value.to_string()).unwrap_or_default()
        }
        match self {
            Self::Slots => manifest.slot_count.to_string(),
            Self::Group(group) => optional(
                manifest
                    .groups
                    .get(group)
                    .and_then(ResourceGroup::resolution),
            ),
            Self::Subgroup(group, index) => {
                optional(subgroup(manifest.groups.get(group), index).and_then(|s| s.resolution))
            }
            Self::Resource(group, index, field) => {
                let Some(resource) = resource(manifest.groups.get(group), index) else {
                    return String::new();
                };
                match field {
                    ResourceNumber::Slot => resource.slot.to_string(),
                    ResourceNumber::Width => optional(resource.width),
                    ResourceNumber::Height => optional(resource.height),
                    ResourceNumber::X => optional(resource.x),
                    ResourceNumber::Y => optional(resource.y),
                    ResourceNumber::AtlasX => optional(resource.ax),
                    ResourceNumber::AtlasY => optional(resource.ay),
                    ResourceNumber::AtlasW => optional(resource.aw),
                    ResourceNumber::AtlasH => optional(resource.ah),
                    ResourceNumber::Columns => optional(resource.cols),
                    ResourceNumber::Rows => optional(resource.rows),
                }
            }
        }
    }

    fn apply(self, manifest: &mut ResourceManifest, text: &str) -> Result<bool, ()> {
        fn parse<T: std::str::FromStr>(text: &str, required: bool) -> Result<Option<T>, ()> {
            let text = text.trim();
            if text.is_empty() && !required {
                Ok(None)
            } else {
                text.parse().map(Some).map_err(|_| ())
            }
        }
        if self.signed() {
            let value = parse::<i32>(text, false)?;
            let Self::Resource(group, index, field) = self else {
                return Ok(false);
            };
            let Some(resource) = resource_mut(manifest.groups.get_mut(group), index) else {
                return Ok(false);
            };
            return Ok(replace(
                if field == ResourceNumber::X {
                    &mut resource.x
                } else {
                    &mut resource.y
                },
                value,
            ));
        }
        let value = parse::<u32>(text, self.required())?;
        let changed = match self {
            Self::Slots => replace(&mut manifest.slot_count, value.ok_or(())?),
            Self::Group(group) => match manifest.groups.get_mut(group) {
                Some(ResourceGroup::Composite(group)) => replace(&mut group.resolution, value),
                Some(ResourceGroup::Simple(group)) => replace(&mut group.resolution, value),
                None => false,
            },
            Self::Subgroup(group, index) => subgroup_mut(manifest.groups.get_mut(group), index)
                .is_some_and(|subgroup| replace(&mut subgroup.resolution, value)),
            Self::Resource(group, index, field) => {
                let Some(resource) = resource_mut(manifest.groups.get_mut(group), index) else {
                    return Ok(false);
                };
                match field {
                    ResourceNumber::Slot => replace(&mut resource.slot, value.ok_or(())?),
                    ResourceNumber::Width => replace(&mut resource.width, value),
                    ResourceNumber::Height => replace(&mut resource.height, value),
                    ResourceNumber::AtlasX => replace(&mut resource.ax, value),
                    ResourceNumber::AtlasY => replace(&mut resource.ay, value),
                    ResourceNumber::AtlasW => replace(&mut resource.aw, value),
                    ResourceNumber::AtlasH => replace(&mut resource.ah, value),
                    ResourceNumber::Columns => replace(&mut resource.cols, value),
                    ResourceNumber::Rows => replace(&mut resource.rows, value),
                    ResourceNumber::X | ResourceNumber::Y => unreachable!("signed field"),
                }
            }
        };
        Ok(changed)
    }

    fn shifted(self, deleted_group: usize, deleted_record: Option<usize>) -> Option<Self> {
        let shift = |index, deleted| {
            if index == deleted {
                None
            } else if index > deleted {
                Some(index - 1)
            } else {
                Some(index)
            }
        };
        let group = |index| {
            if deleted_record.is_some() {
                Some(index)
            } else {
                shift(index, deleted_group)
            }
        };
        let record = |g, index| {
            if g == deleted_group
                && let Some(deleted) = deleted_record
            {
                shift(index, deleted)
            } else {
                Some(index)
            }
        };
        Some(match self {
            Self::Slots => self,
            Self::Group(g) => Self::Group(group(g)?),
            Self::Subgroup(g, index) => Self::Subgroup(group(g)?, record(g, index)?),
            Self::Resource(g, index, field) => Self::Resource(group(g)?, record(g, index)?, field),
        })
    }
}

fn replace<T: PartialEq>(target: &mut T, next: T) -> bool {
    if *target == next {
        return false;
    }
    *target = next;
    true
}

pub(super) fn resource(group: Option<&ResourceGroup>, index: usize) -> Option<&Resource> {
    let ResourceGroup::Simple(group) = group? else {
        return None;
    };
    group.resources.get(index)
}

fn resource_mut(group: Option<&mut ResourceGroup>, index: usize) -> Option<&mut Resource> {
    let ResourceGroup::Simple(group) = group? else {
        return None;
    };
    group.resources.get_mut(index)
}

pub(super) fn subgroup(group: Option<&ResourceGroup>, index: usize) -> Option<&Subgroup> {
    let ResourceGroup::Composite(group) = group? else {
        return None;
    };
    group.subgroups.get(index)
}

fn subgroup_mut(group: Option<&mut ResourceGroup>, index: usize) -> Option<&mut Subgroup> {
    let ResourceGroup::Composite(group) = group? else {
        return None;
    };
    group.subgroups.get_mut(index)
}

#[derive(Clone, Copy)]
pub(super) struct Tab {
    pub id: u64,
    owner: Owner,
    pub name: Stored<Arc<str>>,
    model: Stored<Arc<RwLock<ResourceManifest>>>,
    revision: Signal<u64>,
    pub structure: Signal<u64>,
    dirty: Signal<bool>,
    pub validation: Signal<Arc<ValidationReport>>,
    pub validation_stale: Signal<bool>,
    pub group: Signal<usize>,
    pub selection: Signal<ManifestSelection>,
    pub composite_filter: Signal<Option<bool>>,
    pub group_query: Signal<String>,
    pub group_page: Signal<usize>,
    pub record_query: Signal<String>,
    pub record_page: Signal<usize>,
    pub invalid: Signal<BTreeMap<NumberField, String>>,
}

impl PartialEq for Tab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Tab {
    fn new(
        id: u64,
        name: String,
        manifest: ResourceManifest,
        validation: ValidationReport,
        dirty: bool,
    ) -> Self {
        Self {
            id,
            name: stored(Arc::from(name)),
            model: stored(Arc::new(RwLock::new(manifest))),
            owner: Owner::current(),
            revision: signal(0),
            structure: signal(0),
            dirty: signal(dirty),
            validation: signal(Arc::new(validation)),
            validation_stale: signal(false),
            group: signal(0),
            selection: signal(ManifestSelection::Group),
            composite_filter: signal(None),
            group_query: signal(String::new()),
            group_page: signal(0),
            record_query: signal(String::new()),
            record_page: signal(0),
            invalid: signal(BTreeMap::new()),
        }
    }

    pub fn read<R>(self, run: impl FnOnce(&ResourceManifest) -> R) -> R {
        self.model.with(|source| {
            run(&source
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner))
        })
    }

    pub fn observe<R>(self, run: impl FnOnce(&ResourceManifest) -> R) -> R {
        self.revision.get();
        self.read(run)
    }

    fn edit<R>(self, run: impl FnOnce(&mut ResourceManifest) -> R) -> R {
        self.model.with(|source| {
            run(&mut source
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner))
        })
    }

    fn changed(self, structural: bool) {
        batch(|| {
            self.revision.update(|value| *value = value.wrapping_add(1));
            if structural {
                self.structure
                    .update(|value| *value = value.wrapping_add(1));
            }
            self.dirty.set(true);
            self.validation_stale.set(true);
        });
    }

    pub fn modified(self) -> bool {
        self.dirty.get() || self.invalid.with(|fields| !fields.is_empty())
    }

    fn has_changes(self) -> bool {
        self.dirty.get_untracked() || self.invalid.with_untracked(|fields| !fields.is_empty())
    }

    pub fn select_group(self, index: usize) {
        batch(|| {
            self.group.set(index);
            self.selection.set(ManifestSelection::Group);
            self.record_query.set(String::new());
            self.record_page.set(0);
        });
    }

    pub fn reveal_group(self, index: usize) {
        batch(|| {
            self.group_query.set(String::new());
            self.composite_filter.set(None);
            self.group_page.set(index / GROUP_PAGE_SIZE);
            self.select_group(index);
        });
    }

    pub fn change_group(self, index: usize, change: impl FnOnce(&mut ResourceGroup)) {
        if self
            .edit(|manifest| manifest.groups.get_mut(index).map(change))
            .is_some()
        {
            self.changed(false);
        }
    }

    pub fn change_subgroup(self, group: usize, index: usize, change: impl FnOnce(&mut Subgroup)) {
        if self
            .edit(|manifest| subgroup_mut(manifest.groups.get_mut(group), index).map(change))
            .is_some()
        {
            self.changed(false);
        }
    }

    pub fn change_resource(self, group: usize, index: usize, change: impl FnOnce(&mut Resource)) {
        if self
            .edit(|manifest| resource_mut(manifest.groups.get_mut(group), index).map(change))
            .is_some()
        {
            self.changed(false);
        }
    }

    pub fn change_type(self, group: usize, index: usize, kind: ResourceType) {
        batch(|| {
            if kind != ResourceType::Image {
                self.invalid.update(|fields| {
                    fields.retain(|key, _| {
                        !matches!(*key, NumberField::Resource(g, r, field)
                        if (g, r) == (group, index) && field != ResourceNumber::Slot)
                    })
                });
            }
            self.change_resource(group, index, |resource| resource.resource_type = kind);
        });
    }

    pub fn number_text(self, field: NumberField) -> String {
        self.invalid
            .with_untracked(|fields| fields.get(&field).cloned())
            .unwrap_or_else(|| self.read(|manifest| field.text(manifest)))
    }

    pub fn change_number(self, field: NumberField, value: &str) {
        let applied = self.edit(|manifest| field.apply(manifest, value));
        batch(|| match applied {
            Ok(changed) => {
                self.invalid.update(|fields| {
                    fields.remove(&field);
                });
                if changed {
                    self.changed(false);
                }
            }
            Err(()) => self.invalid.update(|fields| {
                fields.insert(field, value.to_owned());
            }),
        });
    }

    fn shift_drafts(self, group: usize, record: Option<usize>) {
        self.invalid.update(|fields| {
            *fields = std::mem::take(fields)
                .into_iter()
                .filter_map(|(field, value)| Some((field.shifted(group, record)?, value)))
                .collect();
        });
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(super) io: FileIo,
    pub(super) tabs: Signal<Vec<Tab>>,
    pub(super) active: Signal<Option<Tab>>,
    pub(super) discard: Signal<Option<Tab>>,
    pub(super) export_menu: Signal<bool>,
    pub(super) phone_pane: Signal<Pane>,
    pub(super) show_groups: Signal<bool>,
    pub(super) show_details: Signal<bool>,
    owner: Owner,
    next: Signal<u64>,
}

impl crate::session::Session for Workspace {
    fn handoff_blocked(&self) -> bool {
        self.io.busy.get() || self.discard.with(Option::is_some)
    }

    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get().map(|tab| tab.id), move |tab| {
                let tab = *tab;
                crate::session::Document::new(
                    tab.id,
                    tab.name.with(|name| name.to_string()),
                    tab.modified(),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl Workspace {
    pub fn new() -> Self {
        let tabs = signal(Vec::<Tab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            io: FileIo::new(),
            tabs,
            active: signal(None),
            discard: signal(None),
            phone_pane: signal(Pane::Navigation),
            show_groups: signal(true),
            show_details: signal(true),
            export_menu: signal(false),
            owner: Owner::current(),
            next: signal(1),
        }
    }

    fn install(
        self,
        name: String,
        manifest: ResourceManifest,
        validation: ValidationReport,
        dirty: bool,
    ) {
        let id = self.next.get_untracked();
        self.next.set(id.wrapping_add(1).max(1));
        let (_, tab) = self
            .owner
            .run(|| create_root(move || Tab::new(id, name, manifest, validation, dirty)));
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
    }

    pub(crate) fn dismiss_export(self) {
        self.export_menu.set(false);
    }

    pub fn blank(self) {
        if self.io.busy.get_untracked() || self.discard.get_untracked().is_some() {
            return;
        }
        self.install(
            "RESOURCES.NEWTON".into(),
            ResourceManifest {
                slot_count: 0,
                groups: Vec::new(),
            },
            ValidationReport::default(),
            true,
        );
        self.io.notice(nsh_core::t!("newton.created"), Tone::Normal);
    }

    pub(super) fn choose(self) {
        self.io
            .pick(MANIFEST_FILE_ACCEPT, move |files| self.drop_files(files));
    }

    pub fn drop_files(self, files: Vec<SelectedFile>) {
        self.open(files.into_iter().map(Input::Selected).collect());
    }

    pub fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(files.into_iter().map(Input::Extracted).collect());
    }

    fn open(self, files: Vec<Input>) {
        if files.is_empty()
            || self.discard.get_untracked().is_some()
            || !self.io.begin(nsh_core::t!("newton.opening"))
        {
            return;
        }
        self.io.task(async move {
            let mut total = 0;
            let mut failures = Vec::new();
            let mut success = None;
            for input in files {
                let opened = async {
                    let file = input.bytes().await?;
                    let name = file.name;
                    let format = ManifestFormat::from_file_name(&name);
                    let read = move || {
                        let doc = decode_manifest(format, &file.bytes)?;
                        let validation = doc.validate(ValidationProfile::Canonical);
                        Ok::<_, Message>((doc, validation))
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    let decoded = blocking(read).await.map_err(|error| error.to_string())?;
                    #[cfg(target_arch = "wasm32")]
                    let decoded = read();
                    let (doc, validation) = decoded.map_err(|error| {
                        nsh_core::t!("common.open-failed", name = name, error = error.resolve())
                    })?;
                    let message = nsh_core::t!(
                        if doc.groups.len() == 1 {
                            "newton.opened-one"
                        } else {
                            "newton.opened"
                        },
                        name = name,
                        groups = doc.groups.len()
                    );
                    self.install(name, doc, validation, false);
                    Ok::<_, String>(message)
                }
                .await;
                match opened {
                    Ok(message) => {
                        log(Tone::Normal, "OPEN", &message);
                        success = Some(message);
                        total += 1;
                    }
                    Err(error) => {
                        log(Tone::Error, "OPEN", &error);
                        failures.push(error);
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                if failures.is_empty() {
                    if let Some(message) = success {
                        self.io.notice(message, Tone::Normal);
                    }
                } else if total > 0 {
                    self.io.notice(
                        nsh_core::t!(
                            "newton.batch",
                            total = total,
                            details = failures.join(" · ")
                        ),
                        Tone::Warning,
                    );
                } else {
                    self.io.notice(failures.join(" · "), Tone::Error);
                }
            });
        });
    }

    pub(super) fn activate(self, tab: Tab) {
        batch(|| {
            self.active.set(Some(tab));
            self.export_menu.set(false);
            if !self.io.busy.get_untracked() {
                self.io.status.set(None);
            }
        });
    }

    pub(super) fn close_request(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        if tab.has_changes() {
            batch(|| {
                self.export_menu.set(false);
                self.discard.set(Some(tab));
            });
        } else {
            self.close(tab);
        }
    }

    pub(super) fn close(self, tab: Tab) {
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.discard.set(None);
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    pub(super) fn add_group(self, tab: Tab, composite: bool) {
        if self.io.busy.get_untracked() {
            return;
        }
        let index = tab.edit(|manifest| append_group(manifest, composite));
        batch(|| {
            tab.reveal_group(index);
            tab.changed(true);
        });
        self.io.notice(nsh_core::t!("newton.added"), Tone::Normal);
    }

    pub(super) fn delete_group(self, tab: Tab, group: usize) {
        if self.io.busy.get_untracked() {
            return;
        }
        let remaining = tab.edit(|manifest| {
            if group >= manifest.groups.len() {
                return None;
            }
            manifest.groups.remove(group);
            Some(manifest.groups.len())
        });
        if let Some(remaining) = remaining {
            batch(|| {
                tab.shift_drafts(group, None);
                let next = group.min(remaining.saturating_sub(1));
                tab.select_group(next);
                tab.group_page.set(next / GROUP_PAGE_SIZE);
                tab.changed(true);
            });
            self.io
                .notice(nsh_core::t!("newton.removed"), Tone::Warning);
        }
    }

    pub(super) fn add_record(self, tab: Tab, group: usize) {
        if self.io.busy.get_untracked() {
            return;
        }
        if let Some((index, composite)) = tab.edit(|manifest| append_record(manifest, group)) {
            batch(|| {
                tab.record_query.set(String::new());
                tab.record_page.set(index / RECORD_PAGE_SIZE);
                tab.selection.set(ManifestSelection::Record(index));
                tab.changed(true);
            });
            self.io.notice(
                if composite {
                    nsh_core::t!("newton.linked")
                } else {
                    nsh_core::t!("newton.inserted")
                },
                Tone::Normal,
            );
        }
    }

    pub(super) fn delete_record(self, tab: Tab, group: usize, record: usize) {
        if self.io.busy.get_untracked() {
            return;
        }
        if tab.edit(|manifest| remove_record(manifest, group, record)) {
            batch(|| {
                tab.shift_drafts(group, Some(record));
                tab.selection.set(ManifestSelection::Group);
                tab.changed(true);
            });
            self.io
                .notice(nsh_core::t!("newton.deleted"), Tone::Warning);
        }
    }

    pub(super) fn validate(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        let report = tab.read(|manifest| manifest.validate(ValidationProfile::Canonical));
        let errors = report.errors().count();
        let warnings = report.warnings().count();
        let invalid = tab.invalid.with_untracked(BTreeMap::len);
        batch(|| {
            tab.validation.set(Arc::new(report));
            tab.validation_stale.set(false);
            if invalid > 0 {
                self.io.notice(
                    nsh_core::t!("newton.remaining", invalid = invalid),
                    Tone::Error,
                );
            } else if errors + warnings == 0 {
                self.io.notice(nsh_core::t!("newton.checked"), Tone::Normal);
            } else {
                self.io.notice(
                    nsh_core::t!("newton.results", errors = errors, warnings = warnings),
                    if errors > 0 {
                        Tone::Error
                    } else {
                        Tone::Warning
                    },
                );
            }
        });
    }

    pub(super) fn export(self, tab: Tab, format: ManifestFormat) {
        self.export_menu.set(false);
        if tab.invalid.with_untracked(|fields| !fields.is_empty()) {
            self.io.notice(nsh_core::t!("newton.fix"), Tone::Error);
            return;
        }
        if !self
            .io
            .begin(nsh_core::t!("newton.exporting", format = format.label()))
        {
            return;
        }
        let name = tab.name.with(|name| manifest_export_name(name, format));
        let source = tab.model.get();
        let revision = tab.revision.get_untracked();
        self.io.task(async move {
            let result = async {
                let work = move || {
                    let model = source
                        .read()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let bytes = encode_manifest(format, &model)?;
                    // Only an actual NEWTON save is treated as saving the document.
                    let validation = (format == ManifestFormat::Newton)
                        .then(|| model.validate(ValidationProfile::Canonical));
                    Ok::<_, Message>((bytes, validation))
                };
                #[cfg(not(target_arch = "wasm32"))]
                let encoded = blocking(work).await.map_err(|error| error.to_string())?;
                #[cfg(target_arch = "wasm32")]
                let encoded = work();
                let (bytes, validation) = encoded.map_err(Message::resolve)?;
                let len = bytes.len();
                if !save_file(
                    &name,
                    format.filter_name(),
                    format.filter_extensions(),
                    bytes,
                )
                .await?
                {
                    return Ok::<_, String>(None);
                }
                if let Some(validation) = validation
                    && revision == tab.revision.get_untracked()
                {
                    batch(|| {
                        tab.dirty.set(false);
                        tab.validation.set(Arc::new(validation));
                        tab.validation_stale.set(false);
                    });
                }
                log(
                    Tone::Normal,
                    "EXPORT",
                    &format!("Exported {name} ({len} bytes)"),
                );
                Ok(Some(nsh_core::t!(
                    "newton.exported",
                    format = format.label()
                )))
            }
            .await;
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(Some(message)) => self.io.notice(message, Tone::Normal),
                    Ok(None) => self.io.status.set(None),
                    Err(error) => {
                        log(Tone::Error, "EXPORT", &error);
                        self.io.notice(error, Tone::Error);
                    }
                }
            });
        });
    }
}

fn log(tone: Tone, action: &'static str, message: &str) {
    let level = match tone {
        Tone::Normal => "INFO",
        Tone::Warning => "WARN",
        Tone::Error => "ERROR",
    };
    push_application_log("NEWTON", level, action, message);
}
