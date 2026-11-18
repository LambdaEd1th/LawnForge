use std::{
    cell::{Cell, RefCell},
    future::Future,
    rc::Rc,
};

use futures_channel::{mpsc, oneshot};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Document, DragEvent, Element, Event, EventTarget, File, FileList, HtmlInputElement};

pub(crate) enum FileDrag {
    Hovered(bool),
    Dropped(Vec<File>),
}

/// Keep the browser's File handles. Each tool chooses how much of a file to read.
pub(crate) fn pick() -> Result<impl Future<Output = Vec<File>>, String> {
    let document = document()?;
    let input = document
        .create_element("input")
        .map_err(js_error)?
        .dyn_into::<HtmlInputElement>()
        .map_err(|_| "无法创建文件选择器".to_string())?;
    input.set_type("file");
    input.set_multiple(true);
    input.set_hidden(true);

    let (send, receive) = oneshot::channel();
    let send = Rc::new(RefCell::new(Some(send)));
    let change = Listener::new(input.as_ref(), "change", {
        let input = input.clone();
        let send = send.clone();
        move |_| {
            if let Some(send) = send.borrow_mut().take() {
                let _ = send.send(files(input.files()));
            }
        }
    })?;
    let cancel = Listener::new(input.as_ref(), "cancel", move |_| {
        if let Some(send) = send.borrow_mut().take() {
            let _ = send.send(Vec::new());
        }
    })?;
    document
        .body()
        .ok_or("无法访问文件选择器")?
        .append_child(&input)
        .map_err(js_error)?;
    input.click();
    let input = Picker {
        input,
        _change: change,
        _cancel: cancel,
    };
    Ok(async move {
        let answer = receive.await.unwrap_or_default();
        drop(input);
        answer
    })
}

/// Listen only within the visible workspace. The NSH owner removes the
/// DOM listeners when the workspace leaves the page.
pub(crate) fn drops(selector: &'static str) -> Result<mpsc::UnboundedReceiver<FileDrag>, String> {
    let document = document()?;
    let (send, receive) = mpsc::unbounded();
    let hovered = Rc::new(Cell::new(false));
    let over = Listener::new(document.as_ref(), "dragover", {
        let send = send.clone();
        let hovered = hovered.clone();
        move |event| {
            let Some(drag) = event.dyn_ref::<DragEvent>() else {
                return;
            };
            let in_workspace = within(drag.target(), selector);
            let has_files = drag
                .data_transfer()
                .is_some_and(|data| data.types().includes(&JsValue::from_str("Files"), 0));
            let next = in_workspace && has_files;
            if next {
                drag.prevent_default();
            }
            if hovered.replace(next) != next {
                let _ = send.unbounded_send(FileDrag::Hovered(next));
            }
        }
    })?;
    let leave = Listener::new(document.as_ref(), "dragleave", {
        let send = send.clone();
        let hovered = hovered.clone();
        move |event| {
            let Some(drag) = event.dyn_ref::<DragEvent>() else {
                return;
            };
            if !within(drag.related_target(), selector) && hovered.replace(false) {
                let _ = send.unbounded_send(FileDrag::Hovered(false));
            }
        }
    })?;
    let drop_files = Listener::new(document.as_ref(), "drop", move |event| {
        let Some(drag) = event.dyn_ref::<DragEvent>() else {
            return;
        };
        if hovered.replace(false) {
            let _ = send.unbounded_send(FileDrag::Hovered(false));
        }
        if !within(drag.target(), selector) {
            return;
        }
        let selected = files(drag.data_transfer().and_then(|data| data.files()));
        if !selected.is_empty() {
            drag.prevent_default();
            let _ = send.unbounded_send(FileDrag::Dropped(selected));
        }
    })?;
    nsh_core::prelude::cleanup(move || drop((over, leave, drop_files)));
    Ok(receive)
}

fn within(target: Option<EventTarget>, selector: &str) -> bool {
    target
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest(selector).ok().flatten())
        .is_some()
}

fn files(list: Option<FileList>) -> Vec<File> {
    list.map_or_else(Vec::new, |list| {
        (0..list.length())
            .filter_map(|index| list.get(index))
            .collect()
    })
}

fn document() -> Result<Document, String> {
    web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| "无法访问文件选择器".to_string())
}

fn js_error(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

struct Picker {
    input: HtmlInputElement,
    _change: Listener,
    _cancel: Listener,
}

impl Drop for Picker {
    fn drop(&mut self) {
        self.input.remove();
    }
}

struct Listener {
    target: EventTarget,
    event: &'static str,
    handler: Closure<dyn FnMut(Event)>,
}

impl Listener {
    fn new(
        target: &EventTarget,
        event: &'static str,
        handle: impl FnMut(Event) + 'static,
    ) -> Result<Self, String> {
        let handler = Closure::new(handle);
        target
            .add_event_listener_with_callback(event, handler.as_ref().unchecked_ref())
            .map_err(js_error)?;
        Ok(Self {
            target: target.clone(),
            event,
            handler,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.event, self.handler.as_ref().unchecked_ref());
    }
}
