//! A Web Worker owns one export. Consuming the registered snapshot also
//! releases it on errors. Cancellation terminates the entire Worker.
use std::sync::{Arc, atomic::AtomicBool};

use pam_editor_core::{PamDocument, WorkerRequest, WorkerResponse};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[derive(Default)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct ExportSession {
    document: Option<Arc<PamDocument>>,
}

impl ExportSession {
    pub(super) async fn run(&mut self, request: WorkerRequest) -> Result<WorkerResponse, String> {
        match request {
            WorkerRequest::RegisterDocument { document } => {
                self.document = Some(Arc::new(document.into_document()));
                Ok(WorkerResponse::Registered)
            }
            WorkerRequest::Export(request) => {
                let document = self
                    .document
                    .take()
                    .ok_or("PAM document is not registered")?;
                let bytes =
                    super::export_document(document, request, &AtomicBool::new(false)).await?;
                Ok(WorkerResponse::Exported { bytes })
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl ExportSession {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();
        Self::default()
    }

    pub async fn perform(&mut self, request: JsValue) -> Result<JsValue, JsValue> {
        let request = serde_wasm_bindgen::from_value(request)?;
        let response = self
            .run(request)
            .await
            .map_err(|error| JsValue::from_str(&error))?;
        Ok(serde_wasm_bindgen::to_value(&response)?)
    }
}
