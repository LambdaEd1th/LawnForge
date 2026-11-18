//! GTK owns the widget, while WGPU renders into a bounded frame mailbox.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
};

use futures_channel::mpsc::{Sender, channel};
use futures_util::StreamExt;
use nsh_platform_linux::{
    ComponentContext, Components, NativeComponent,
    gtk4::{self as gtk, gdk, glib, prelude::*},
};
use pam_editor_renderer::{StagePixels, StageReadback, StageScene};
use serde_json::Value;

pub(super) use super::desktop::surface;
use super::desktop::{COMPONENT, Paint};

pub(crate) fn register(components: &Components) {
    components.register(COMPONENT, Rc::new(|ctx| Box::new(Host::new(ctx))));
}

type Frame = Result<StagePixels, String>;

struct Request {
    scene: StageScene,
    points: [f32; 2],
    scale: f32,
}

#[derive(Default)]
struct Pending {
    request: Option<Request>,
    frame: Option<Frame>,
    closed: bool,
}

#[derive(Default)]
struct Mailbox {
    pending: Mutex<Pending>,
    wake: Condvar,
}

impl Mailbox {
    fn request(&self, request: Request) {
        let mut pending = self.pending.lock().expect("PAM frame mailbox");
        if !pending.closed {
            pending.request = Some(request);
            self.wake.notify_one();
        }
    }

    fn next(&self) -> Option<Request> {
        let pending = self.pending.lock().expect("PAM frame mailbox");
        let mut pending = self
            .wake
            .wait_while(pending, |pending| {
                !pending.closed && pending.request.is_none()
            })
            .expect("PAM frame mailbox");
        if pending.closed {
            None
        } else {
            pending.request.take()
        }
    }

    fn take(&self) -> Option<Frame> {
        self.pending.lock().expect("PAM frame mailbox").frame.take()
    }

    fn publish(&self, result: Frame, notifications: &mut Sender<()>) -> bool {
        let mut pending = self.pending.lock().expect("PAM frame mailbox");
        if pending.closed {
            return false;
        }
        // Only retain the newest completed frame even if GTK is still busy
        // arranging its next layout. A full channel already has a wakeup.
        if result.is_err() {
            pending.closed = true;
            pending.request = None;
        }
        pending.frame = Some(result);
        drop(pending);
        match notifications.try_send(()) {
            Ok(()) => true,
            Err(error) => error.is_full(),
        }
    }

    fn close(&self) {
        *self.pending.lock().expect("PAM frame mailbox") = Pending {
            closed: true,
            ..Default::default()
        };
        self.wake.notify_one();
    }
}

struct Host {
    picture: gtk::Picture,
    mailbox: Arc<Mailbox>,
    last: Rc<RefCell<Option<Paint>>>,
}

impl Host {
    fn new(ctx: ComponentContext) -> Self {
        let picture = gtk::Picture::new();
        picture.set_can_target(false);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Fill);
        let mailbox = Arc::new(Mailbox::default());
        let last = Rc::new(RefCell::new(None::<Paint>));
        let (notifications, mut frames) = channel(1);
        {
            let mailbox = mailbox.clone();
            let picture = picture.downgrade();
            let ctx = ctx.clone();
            glib::MainContext::default().spawn_local(async move {
                let mut ready = false;
                while frames.next().await.is_some() {
                    let Some(picture) = picture.upgrade() else {
                        break;
                    };
                    match mailbox.take() {
                        Some(Ok(frame)) => {
                            let [width, height] = frame.size;
                            let bytes = glib::Bytes::from_owned(frame.rgba);
                            let texture = gdk::MemoryTexture::new(
                                width as i32,
                                height as i32,
                                gdk::MemoryFormat::R8g8b8a8,
                                &bytes,
                                width as usize * 4,
                            );
                            picture.set_paintable(Some(&texture));
                            if !ready {
                                ready = true;
                                ctx.emit("ready", Value::Null);
                            }
                        }
                        Some(Err(error)) => ctx.emit("error", Value::String(error)),
                        None => {}
                    }
                }
            });
        }
        {
            let mailbox = mailbox.clone();
            if let Err(error) = std::thread::Builder::new()
                .name("pam-wgpu-preview".into())
                .spawn(move || render_frames(mailbox, notifications))
            {
                ctx.emit(
                    "error",
                    Value::String(format!("WGPU preview thread: {error}")),
                );
            }
        }
        let request = {
            let mailbox = mailbox.clone();
            let last = last.clone();
            move |picture: &gtk::Picture| {
                if let Some(paint) = last.borrow().as_ref() {
                    enqueue(&mailbox, picture, paint);
                }
            }
        };
        picture.connect_map(request.clone());
        picture.connect_scale_factor_notify(request);
        Self {
            picture,
            mailbox,
            last,
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.mailbox.close();
    }
}

impl NativeComponent for Host {
    fn widget(&self) -> gtk::Widget {
        self.picture.clone().upcast()
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        if let Some(paint) = Paint::read(name, value) {
            if self.picture.is_mapped() {
                enqueue(&self.mailbox, &self.picture, &paint);
            }
            self.last.replace(Some(paint));
        }
    }
}

fn enqueue(mailbox: &Mailbox, picture: &gtk::Picture, paint: &Paint) {
    mailbox.request(Request {
        scene: paint.stage.snapshot(),
        points: paint.points,
        scale: picture.scale_factor().max(1) as f32,
    });
}

fn render_frames(mailbox: Arc<Mailbox>, mut notifications: Sender<()>) {
    let Some(first) = mailbox.next() else {
        return;
    };
    let mut renderer = match StageReadback::new() {
        Ok(renderer) => renderer,
        Err(error) => {
            mailbox.publish(Err(error.to_string()), &mut notifications);
            return;
        }
    };
    for request in std::iter::once(first).chain(std::iter::from_fn(|| mailbox.next())) {
        let frame = renderer
            .frame(&request.scene, request.points, request.scale)
            .map_err(|error| error.to_string());
        let failed = frame.is_err();
        if !mailbox.publish(frame, &mut notifications) || failed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_mailbox_coalesces_requests_and_closes_without_drawing_more() {
        let mailbox = Mailbox::default();
        for frame in [0, 1, 2] {
            mailbox.request(Request {
                scene: StageScene {
                    frame,
                    ..Default::default()
                },
                points: [200.0, 100.0],
                scale: 1.0,
            });
        }
        assert_eq!(mailbox.next().unwrap().scene.frame, 2);
        mailbox.close();
        assert!(mailbox.next().is_none());
        assert!(mailbox.take().is_none());
    }
}
