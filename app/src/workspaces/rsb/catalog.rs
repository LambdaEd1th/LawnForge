use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use rsb_tool::resources::ManifestData;
#[cfg(target_arch = "wasm32")]
use rsb_tool::web::catalog::{ExternalManifest, PreparedScan};

use super::session::{ArchiveSnapshot, CatalogView};

#[cfg(not(target_arch = "wasm32"))]
pub(super) type Imports = Arc<ManifestData>;
#[cfg(target_arch = "wasm32")]
pub(super) type Imports = std::rc::Rc<Vec<ExternalManifest>>;
#[cfg(target_arch = "wasm32")]
pub(super) type Prepared = PreparedScan;
#[cfg(not(target_arch = "wasm32"))]
pub(super) type Prepared = ();

pub(super) struct Import {
    pub imports: Imports,
    pub prepared: Option<Prepared>,
    pub name: String,
    pub count: usize,
}

#[cfg(target_arch = "wasm32")]
pub(super) fn pick_manifest(
    mut imports: Imports,
) -> impl Future<Output = Result<Option<Import>, String>> {
    let pick = crate::platform::files::web::pick_selection(".rton,.newton,.json", false, false);
    async move {
        let Some(file) = pick?.await.into_iter().next() else {
            return Ok(None);
        };
        let file = ExternalManifest::from_file(file).await?;
        let mut prepared = PreparedScan::new(&imports).await?;
        let count = prepared.add_import(&file).await?;
        let name = file.name.clone();
        std::rc::Rc::make_mut(&mut imports).push(file);
        Ok(Some(Import {
            imports,
            prepared: Some(prepared),
            name,
            count,
        }))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn pick_manifest(mut imports: Imports) -> Result<Option<Import>, String> {
    use rsb_tool::resources::{MAX_MANIFEST_BYTES, parse_external_manifest};
    use std::io::Read as _;

    let dialog = FileDialog::new().filter(FileFilter::new(
        nsh_core::t!("rsb.manifest"),
        ["rton", "newton", "json"],
    ));
    let Some(path) = dialog.open_file().await? else {
        return Ok(None);
    };
    blocking(move || {
        let name = path
            .file_name()
            .ok_or(crate::i18n::message!("rsb.unnamed"))?
            .to_string_lossy()
            .into_owned();
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        if file.metadata().map_err(|error| error.to_string())?.len() > MAX_MANIFEST_BYTES as u64 {
            return Err(crate::i18n::message!("rsb.manifest-limit"));
        }
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        let imported = parse_external_manifest(&name, &bytes)?;
        let count = imported.resources.len();
        Arc::make_mut(&mut imports).merge(imported);
        Ok(Some(Import {
            imports,
            prepared: None,
            name,
            count,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(crate::i18n::Message::resolve)
}

pub(super) async fn scan(
    snapshot: ArchiveSnapshot,
    imports: Imports,
    prepared: Option<Prepared>,
) -> Result<CatalogView, String> {
    let ArchiveSnapshot {
        document,
        edits,
        removed,
        ..
    } = snapshot;
    #[cfg(target_arch = "wasm32")]
    let (data, file_count) = {
        let job = match prepared {
            Some(job) => job,
            None => PreparedScan::new(&imports).await?,
        };
        job.finish(document, edits, removed).await?
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (data, file_count) = {
        use rsb_tool::{
            resources,
            resources::catalog::{CatalogData, CatalogInputs},
            resources::sizes,
        };
        let _ = prepared;
        let mut manifest =
            resources::load_manifests(document.clone(), edits.clone(), removed.clone()).await;
        blocking(move || {
            if !imports.sources.is_empty() {
                manifest.merge(imports.as_ref().clone());
            }
            let files = resources::physical_files(&document, &edits, &removed);
            let file_count = files.len();
            let sizes = pollster::block_on(sizes::load_file_sizes(document, edits, removed));
            (
                CatalogData::build(manifest, CatalogInputs { files, sizes }),
                file_count,
            )
        })
        .await
        .map_err(|error| error.to_string())?
    };
    Ok(CatalogView {
        catalog: Arc::new(data.catalog),
        tree: data.tree,
        sources: data.sources,
        warnings: data.warnings,
        file_count,
    })
}
