//! One dedicated Worker per active Hex find panel. A ByteDocument compares
//! by snapshot identity, so edits and undo never reuse the wrong bytes.
use std::{cell::Cell, rc::Rc};

use js_sys::{Array, Object, Promise, Uint8Array};
use lawnforge_worker::{Connection, response};
use rton_editor_core::{ByteDocument, HexSearchResult, WorkerHexSearchResponse};
use wasm_bindgen::JsValue;

use super::{snapshot_bytes, web};

#[derive(Default)]
pub struct HexSearch(Option<Session>);

struct Session {
    document: ByteDocument,
    connection: Connection,
    // A module import failure can arrive as a normal error reply. Only
    // invalidate the session that issued it, even when answers arrive late.
    failed: Rc<Cell<bool>>,
}

impl HexSearch {
    /// Drop the connection immediately on close, tab changes and edits,
    /// including while the new query is debouncing or incomplete.
    pub fn retain(&mut self, document: Option<&ByteDocument>) {
        if self.0.as_ref().is_some_and(|session| {
            Some(&session.document) != document
                || session.failed.get()
                || session.connection.failed()
        }) {
            self.0 = None;
        }
    }

    /// The returned future holds only the reply, so dropping this search
    /// cancels in-flight work without waiting for the Worker to finish.
    pub fn find(
        &mut self,
        document: &ByteDocument,
        pattern: &[u8],
        folded: bool,
    ) -> impl Future<Output = Result<HexSearchResult, String>> + use<> {
        let pending = self.post(document, pattern, folded);
        async move {
            let (promise, failed) = pending?;
            let result = response(promise, "Hex search failed")
                .await
                .and_then(|value| {
                    serde_wasm_bindgen::from_value::<WorkerHexSearchResponse>(value)
                        .map(|response| response.result)
                        .map_err(|error| error.to_string())
                });
            if result.is_err() {
                failed.set(true);
            }
            result
        }
    }

    fn post(
        &mut self,
        document: &ByteDocument,
        pattern: &[u8],
        folded: bool,
    ) -> Result<(Promise, Rc<Cell<bool>>), String> {
        self.retain(Some(document));
        let message = web::message("hex-search")?;
        let request = Object::new();
        web::field(&request, "pattern", Uint8Array::from(pattern).as_ref())?;
        web::field(&request, "ascii_insensitive", &JsValue::from_bool(folded))?;
        web::field(&message, "request", &request)?;
        let transfer = Array::new();
        let session = match &mut self.0 {
            Some(session) => session,
            None => {
                let connection = Connection::open(
                    web::WORKER_URL,
                    "RTON Web Worker could not start",
                    "Hex search closed",
                )?;
                let bytes = snapshot_bytes(document);
                let source = Object::new();
                web::field(&source, "Bytes", &bytes)?;
                web::field(&request, "source", &source)?;
                transfer.push(&bytes.buffer());
                self.0.insert(Session {
                    document: document.clone(),
                    connection,
                    failed: Rc::default(),
                })
            }
        };
        let promise = session
            .connection
            .post(message, transfer)
            .inspect_err(|_| session.failed.set(true))?;
        Ok((promise, session.failed.clone()))
    }
}
