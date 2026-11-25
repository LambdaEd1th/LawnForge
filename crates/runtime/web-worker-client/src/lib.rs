//! Transport for independent request/response module Workers. Streamed and
//! cancellable jobs with a different wire protocol use their own clients.
#![cfg(target_arch = "wasm32")]

use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use serde::{Serialize, de::DeserializeOwned};
use std::{cell::RefCell, collections::HashMap, rc::Rc, thread::LocalKey};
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
        let (promise, request_error) = client.with(|client| {
            let mut slot = client.connection.borrow_mut();
            let connection = match *slot {
                Some(ref mut connection) => connection,
                None => slot.insert(Connection::open(client.url, client.load_error)?),
            };
            connection
                .request(kind, payload)
                .map(|promise| (promise, client.request_error))
        })?;
        decode_response(promise, request_error).await
    }
}

struct PendingRequest {
    resolve: Function,
    reject: Function,
}

struct Connection {
    worker: Worker,
    next_id: u64,
    pending: Rc<RefCell<HashMap<u64, PendingRequest>>>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(JsValue)>,
}

impl Connection {
    fn open(url: &str, load_error: &'static str) -> Result<Self, String> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options(url, &options).map_err(js_error_string)?;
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
        let onerror = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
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

        Ok(Self {
            worker,
            next_id: 1,
            pending,
            _onmessage: onmessage,
            _onerror: onerror,
        })
    }

    fn request(&mut self, kind: &str, payload: JsValue) -> Result<Promise, String> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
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
            &JsValue::from_str("id"),
            &JsValue::from_f64(id as f64),
        )
        .map_err(js_error_string)?;
        Reflect::set(
            envelope.as_ref(),
            &JsValue::from_str("request"),
            request.as_ref(),
        )
        .map_err(js_error_string)?;

        let transfer = Array::new();
        collect_transferables(request.as_ref(), &transfer);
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
        self.worker.terminate();
    }
}

async fn decode_response<T: DeserializeOwned>(
    promise: Promise,
    failure: &str,
) -> Result<T, String> {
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
    let response =
        Reflect::get(&envelope, &JsValue::from_str("response")).map_err(js_error_string)?;
    serde_wasm_bindgen::from_value(response).map_err(|error| error.to_string())
}

fn message_id(value: &JsValue) -> Option<u64> {
    Reflect::get(value, &JsValue::from_str("id"))
        .ok()?
        .as_f64()
        .map(|value| value as u64)
}

fn collect_transferables(value: &JsValue, transfer: &Array) {
    if value.is_instance_of::<Uint8Array>() {
        transfer.push(Uint8Array::new(value).buffer().as_ref());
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

fn js_error_string(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}
