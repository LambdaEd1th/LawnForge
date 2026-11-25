#![cfg(target_arch = "wasm32")]

use js_sys::{Array, Uint8Array};
use rsb_tool::{
    catalog::{self, CatalogJob},
    manifest_edit::{DefinitionJob, ManifestPatch},
    web_resource_edit::{pack_wire_files, plan_wire},
    zip_plan::{ZipPiece, ZipPlan},
};
use std::{collections::BTreeSet, mem, vec::IntoIter};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
fn init() {
    console_error_panic_hook::set_once();
}

#[derive(Default)]
#[wasm_bindgen]
pub struct ExportZip(ZipPlan);

#[wasm_bindgen]
impl ExportZip {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_file(&mut self, path: &str, size: u32) -> Result<(), JsValue> {
        Ok(self.0.begin_file(path, u64::from(size))?)
    }

    pub fn write_chunk(&mut self, bytes: &[u8]) -> Result<f64, JsValue> {
        Ok(self.0.write_chunk(bytes)? as f64)
    }

    pub fn finish(self) -> Result<Array, JsValue> {
        let parts = Array::new();
        for piece in self.0.finish()? {
            parts.push(&match piece {
                ZipPiece::Header { offset, bytes } => Array::of2(
                    &JsValue::from_f64(offset as f64),
                    Uint8Array::from(bytes.as_slice()).as_ref(),
                )
                .into(),
                ZipPiece::Payload(index) => JsValue::from(index),
            });
        }
        Ok(parts)
    }
}

#[derive(Default)]
#[wasm_bindgen]
pub struct Scanner {
    job: CatalogJob,
    definitions: DefinitionJob,
    patches: IntoIter<ManifestPatch>,
}

#[wasm_bindgen]
impl Scanner {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn embedded(&mut self, metadata: &[u8]) {
        self.job.embedded(metadata);
    }

    pub fn manifest(&mut self, name: &str, bytes: &[u8]) {
        self.job.manifest(name, bytes);
    }

    pub fn external_manifest(&mut self, name: &str, bytes: &[u8]) -> Result<usize, JsValue> {
        Ok(self.job.external_manifest(name, bytes)?)
    }

    pub fn packet(&mut self, index: usize, raw: &[u8], selected: JsValue) -> Result<(), JsValue> {
        let selected: BTreeSet<String> =
            serde_wasm_bindgen::from_value(selected).map_err(|error| error.to_string())?;
        self.job.packet(index, raw, &selected);
        Ok(())
    }

    pub fn warning(&mut self, message: String) {
        self.job.warning(message);
    }

    pub fn finish(&mut self, bytes: Uint8Array) -> Result<Vec<u8>, JsValue> {
        if bytes.length() as usize > catalog::MAX_WIRE_BYTES {
            return Err("资源目录消息超过 128 MiB".into());
        }
        let inputs = catalog::decode(&bytes.to_vec())?;
        Ok(catalog::encode(&self.job.finish(inputs))?)
    }

    pub fn next_batch(&mut self) -> Result<Vec<u8>, JsValue> {
        Ok(catalog::encode(&self.job.next_batch())?)
    }

    pub fn definition_add(
        &mut self,
        packet: usize,
        file: usize,
        path: &str,
        bytes: &[u8],
    ) -> Result<(), JsValue> {
        Ok(self.definitions.add(packet, file, path, bytes)?)
    }

    pub fn definition_apply(&mut self, change: JsValue, metadata: &[u8]) -> Result<Array, JsValue> {
        let change = serde_wasm_bindgen::from_value(change).map_err(|error| error.to_string())?;
        let result = mem::take(&mut self.definitions).apply(&change, metadata)?;
        let message = Array::new();
        message.push(&JsValue::from(result.files.len() as u32));
        message.push(&result.metadata.map_or(JsValue::NULL, |bytes| {
            Uint8Array::from(bytes.as_slice()).into()
        }));
        self.patches = result.files.into_iter();
        Ok(message)
    }

    pub fn definition_next(&mut self) -> Result<Array, JsValue> {
        let patch = self.patches.next().ok_or("资源清单修改已全部返回")?;
        let message = Array::new();
        message.push(&JsValue::from(patch.packet as u32));
        message.push(&JsValue::from(patch.file as u32));
        message.push(Uint8Array::from(patch.data.as_slice()).as_ref());
        Ok(message)
    }

    pub fn repack(&self, version: u32, flags: u32, files: JsValue) -> Result<Vec<u8>, JsValue> {
        Ok(pack_wire_files(version, flags, files)?)
    }

    pub fn save_plan(
        &self,
        metadata: Vec<u8>,
        headers: Array,
        edit: JsValue,
    ) -> Result<Array, JsValue> {
        Ok(plan_wire(metadata, headers, edit)?)
    }
}
