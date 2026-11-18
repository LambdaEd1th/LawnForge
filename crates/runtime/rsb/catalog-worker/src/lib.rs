#![cfg(target_arch = "wasm32")]

use rsb_tool::catalog::{self, CatalogJob};
use std::collections::BTreeSet;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
fn init() {
    console_error_panic_hook::set_once();
}

#[derive(Default)]
#[wasm_bindgen]
pub struct Scanner {
    job: CatalogJob,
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

    pub fn packet(&mut self, index: usize, raw: &[u8], selected: JsValue) -> Result<(), JsValue> {
        let selected: BTreeSet<String> =
            serde_wasm_bindgen::from_value(selected).map_err(|error| error.to_string())?;
        self.job.packet(index, raw, &selected);
        Ok(())
    }

    pub fn warning(&mut self, message: String) {
        self.job.warning(message);
    }

    pub fn finish(&mut self, bytes: &[u8]) -> Result<Vec<u8>, JsValue> {
        let inputs = catalog::decode(bytes)?;
        Ok(catalog::encode(&self.job.finish(inputs))?)
    }

    pub fn next_batch(&mut self) -> Result<Vec<u8>, JsValue> {
        Ok(catalog::encode(&self.job.next_batch())?)
    }
}
