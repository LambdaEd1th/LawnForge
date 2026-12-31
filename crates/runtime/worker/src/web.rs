use crate::TaskError;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    thread::LocalKey,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{MessageEvent, Worker, WorkerOptions, WorkerType};

/// One tool's lazy Worker connection. Keep one instance in a thread-local
/// slot per tool, so pending requests and their IDs are never shared across
/// tools.
pub struct WorkerClient {
    url: &'static str,
    load_error: &'static str,
    request_error: &'static str,
    connection: RefCell<Option<Connection>>,
}

impl WorkerClient {
    pub const fn new(
        url: &'static str,
        load_error: &'static str,
        request_error: &'static str,
    ) -> Self {
        Self {
            url,
            load_error,
            request_error,
            connection: RefCell::new(None),
        }
    }

    /// The worker sends a serialized Result inside a successful response.
    /// A load failure or malformed envelope is never a business error.
    pub async fn run<I: Serialize, O: DeserializeOwned, E: DeserializeOwned>(
        client: &'static LocalKey<Self>,
        kind: &str,
        request: I,
    ) -> Result<O, TaskError<E>> {
        Self::request::<_, Result<O, E>>(client, kind, request)
            .await
            .map_err(TaskError::Transport)?
            .map_err(TaskError::Job)
    }

    /// Send a typed request on the tool's existing Worker. Dropping the
    /// future stops waiting; it does not cancel the Worker job.
    pub async fn request<I: Serialize, O: DeserializeOwned>(
        client: &'static LocalKey<Self>,
        kind: &str,
        request: I,
    ) -> Result<O, String> {
        let serializer = serde_wasm_bindgen::Serializer::new();
        let payload = request
            .serialize(&serializer)
            .map_err(|error| error.to_string())?;
        // Serialized typed arrays have their own storage. Release large
        // owned request bodies before waiting for the worker's reply.
        drop(request);
        let (promise, request_error) = client.with(|client| {
            let mut slot = client.connection.borrow_mut();
            let connection = Connection::get_or_open(&mut slot, || {
                Connection::open(client.url, client.load_error, client.request_error)
            })?;
            connection
                .request(kind, payload)
                .map(|promise| (promise, client.request_error))
        })?;
        decode_response(promise, request_error).await
    }
}

/// Worker side of WorkerClient::run. Keep even a failed job on the typed
/// channel. Throwing a JS exception is reserved for transport failures.
pub fn dispatch<I: DeserializeOwned, O: Serialize, E: Serialize>(
    request: JsValue,
    job: fn(I) -> Result<O, E>,
) -> Result<JsValue, JsValue> {
    console_error_panic_hook::set_once();
    let input = serde_wasm_bindgen::from_value(request)?;
    Ok(serde_wasm_bindgen::to_value(&job(input))?)
}

struct PendingRequest {
    resolve: Function,
    reject: Function,
}

/// Low-level connection for tools that manage their own Worker lifetimes.
/// Dropping a connection terminates it and rejects any outstanding requests.
pub struct Connection {
    closed: &'static str,
    worker: Worker,
    next_id: u64,
    failed: Rc<Cell<bool>>,
    pending: Rc<RefCell<HashMap<u64, PendingRequest>>>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(JsValue)>,
}

pub fn module_worker(url: &str) -> Result<Worker, String> {
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    Worker::new_with_options(url, &options).map_err(js_error_string)
}

impl Connection {
    /// A failed entry script can still accept messages without ever replying.
    /// Reconnect on the next independent task, never replay a previous request.
    pub fn get_or_open(
        slot: &mut Option<Self>,
        open: impl FnOnce() -> Result<Self, String>,
    ) -> Result<&mut Self, String> {
        if slot.as_ref().is_some_and(Self::failed) {
            *slot = None;
        }
        match slot {
            Some(connection) => Ok(connection),
            None => Ok(slot.insert(open()?)),
        }
    }

    pub fn open(url: &str, load_error: &'static str, closed: &'static str) -> Result<Self, String> {
        let worker = module_worker(url)?;
        let pending = Rc::new(RefCell::new(HashMap::<u64, PendingRequest>::new()));

        let message_pending = Rc::clone(&pending);
        let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            let envelope = event.data();
            let Some(id) = message_id(&envelope) else {
                return;
            };
            if let Some(request) = message_pending.borrow_mut().remove(&id) {
                let _ = request.resolve.call1(&JsValue::UNDEFINED, &envelope);
            }
        });
        worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

        let error_pending = Rc::clone(&pending);
        let failed = Rc::new(Cell::new(false));
        let worker_failed = Rc::clone(&failed);
        let onerror = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
            worker_failed.set(true);
            let message = Reflect::get(&event, &JsValue::from_str("message"))
                .ok()
                .and_then(|value| value.as_string())
                .filter(|value| !value.is_empty());
            let error = JsValue::from_str(message.as_deref().unwrap_or(load_error));
            for (_, request) in error_pending.borrow_mut().drain() {
                let _ = request.reject.call1(&JsValue::UNDEFINED, &error);
            }
        });
        worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        worker.set_onmessageerror(Some(onerror.as_ref().unchecked_ref()));

        Ok(Self {
            worker,
            closed,
            failed,
            next_id: 1,
            pending,
            _onmessage: onmessage,
            _onerror: onerror,
        })
    }

    pub fn failed(&self) -> bool {
        self.failed.get()
    }

    pub fn request(&mut self, kind: &str, payload: JsValue) -> Result<Promise, String> {
        let request = Object::new();
        Reflect::set(
            request.as_ref(),
            &JsValue::from_str("kind"),
            &JsValue::from_str(kind),
        )
        .map_err(js_error_string)?;
        Reflect::set(request.as_ref(), &JsValue::from_str("payload"), &payload)
            .map_err(js_error_string)?;
        let envelope = Object::new();
        Reflect::set(
            envelope.as_ref(),
            &JsValue::from_str("request"),
            request.as_ref(),
        )
        .map_err(js_error_string)?;

        let transfer = Array::new();
        collect_transferables(request.as_ref(), &transfer);
        self.post(envelope, transfer)
    }

    /// Attach a unique reply ID to a tool-specific message. Only transfer
    /// buffers owned by this request, never a view into Wasm memory.
    pub fn post(&mut self, envelope: Object, transfer: Array) -> Result<Promise, String> {
        // Stateful jobs (ZIP, manifest edits) must fail the whole session
        // instead of silently restarting with the next chunk.
        if self.failed.get() {
            return Err(self.closed.to_string());
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        Reflect::set(
            envelope.as_ref(),
            &JsValue::from_str("id"),
            &JsValue::from_f64(id as f64),
        )
        .map_err(js_error_string)?;
        let worker = self.worker.clone();
        let pending = Rc::clone(&self.pending);
        Ok(Promise::new(
            &mut move |resolve: Function, reject: Function| {
                pending.borrow_mut().insert(
                    id,
                    PendingRequest {
                        resolve,
                        reject: reject.clone(),
                    },
                );
                let posted = if transfer.length() == 0 {
                    worker.post_message(envelope.as_ref())
                } else {
                    worker.post_message_with_transfer(envelope.as_ref(), transfer.as_ref())
                };
                if let Err(error) = posted {
                    pending.borrow_mut().remove(&id);
                    let _ = reject.call1(&JsValue::UNDEFINED, &error);
                }
            },
        ))
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.set_onmessageerror(None);
        self.worker.terminate();
        // terminate() alone never settles the request promises.
        let error = JsValue::from_str(self.closed);
        for (_, request) in self.pending.borrow_mut().drain() {
            let _ = request.reject.call1(&JsValue::UNDEFINED, &error);
        }
    }
}

async fn decode_response<T: DeserializeOwned>(
    promise: Promise,
    failure: &str,
) -> Result<T, String> {
    let value = response(promise, failure).await?;
    serde_wasm_bindgen::from_value(value).map_err(|error| error.to_string())
}

/// Decode the common envelope without copying raw JS responses such as a ZIP Blob.
pub async fn response(promise: Promise, failure: &str) -> Result<JsValue, String> {
    let envelope = JsFuture::from(promise).await.map_err(js_error_string)?;
    let ok = Reflect::get(&envelope, &JsValue::from_str("ok"))
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if !ok {
        return Err(Reflect::get(&envelope, &JsValue::from_str("error"))
            .ok()
            .and_then(|value| value.as_string())
            .unwrap_or_else(|| failure.to_string()));
    }
    Reflect::get(&envelope, &JsValue::from_str("response")).map_err(js_error_string)
}

fn message_id(value: &JsValue) -> Option<u64> {
    Reflect::get(value, &JsValue::from_str("id"))
        .ok()?
        .as_f64()
        .map(|value| value as u64)
}

fn collect_transferables(value: &JsValue, transfer: &Array) {
    if let Some(bytes) = value.dyn_ref::<Uint8Array>() {
        // Transfer the actual serialized payload. new Uint8Array(view)
        // would copy it and transfer an unrelated buffer.
        transfer.push(bytes.buffer().as_ref());
        return;
    }
    if Array::is_array(value) {
        for item in Array::from(value) {
            collect_transferables(&item, transfer);
        }
        return;
    }
    if !value.is_object() {
        return;
    }
    for key in Object::keys(&Object::from(value.clone())) {
        if let Ok(item) = Reflect::get(value, &key) {
            collect_transferables(&item, transfer);
        }
    }
}

pub fn js_error_string(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}
