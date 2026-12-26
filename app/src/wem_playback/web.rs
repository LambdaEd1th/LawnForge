//! A detached HTML audio element is both the streaming transport and the
//! source for the optional live meter. No second decode or NSH loader hook.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    task::{Context, Poll},
    time::Duration,
};

use futures_channel::mpsc;
use futures_util::StreamExt as _;
use nsh_core::audio::{AudioError, AudioEvent, PROGRESS_INTERVAL, PlayerSettings};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{DomException, Event, EventTarget, HtmlAudioElement, HtmlMediaElement, MediaError};

use crate::browser_files::js_error;

mod analyser;
use analyser::Analyser;

pub(super) struct Player {
    uri: String,
    transport: Rc<Transport>,
    settings: Cell<PlayerSettings>,
    analyser: RefCell<Option<Analyser>>,
    listeners: Vec<Listener>,
    events: mpsc::UnboundedReceiver<AudioEvent>,
}

impl Player {
    pub(super) fn new(uri: &str, settings: PlayerSettings) -> Result<Self, String> {
        let element = HtmlAudioElement::new().map_err(js_error)?;
        let (send, events) = mpsc::unbounded();
        let transport = Rc::new(Transport {
            element,
            send,
            started: Cell::new(false),
            wants_play: Cell::new(false),
            play_generation: Cell::new(0),
            buffering: Cell::new(false),
            duration: Cell::new(None),
            progress: RefCell::new(None),
        });
        let listeners = [
            "loadedmetadata",
            "durationchange",
            "playing",
            "waiting",
            "canplay",
            "pause",
            "seeked",
            "ended",
            "error",
        ]
        .into_iter()
        .map(|event| {
            let weak = Rc::downgrade(&transport);
            Listener::new(transport.element.as_ref(), event, move |_| {
                if let Some(transport) = weak.upgrade() {
                    transport.on_event(event);
                }
            })
        })
        .collect::<Result<_, _>>()?;
        let player = Self {
            uri: uri.to_owned(),
            transport,
            settings: Cell::new(settings),
            analyser: RefCell::new(None),
            listeners,
            events,
        };
        player.set_settings(settings);
        Ok(player)
    }

    pub(super) fn preload(&self) {
        if !self.transport.started.replace(true) {
            let element = &self.transport.element;
            element.set_preload("auto");
            element.set_src(&self.uri);
        }
    }

    pub(super) fn play(&self) {
        let transport = &self.transport;
        let element = &transport.element;
        self.preload();
        if element.error().is_some() {
            // A subsequent explicit Play may retry a failed resource, but an
            // autoplay rejection should not discard an already loaded seek.
            transport.duration.set(None);
            element.load();
        }
        if element.ended() {
            element.set_current_time(0.0);
        }
        transport.wants_play.set(true);
        let generation = transport.bump_generation();
        if element.ready_state() < HtmlMediaElement::HAVE_FUTURE_DATA {
            transport.buffering(true);
        }
        {
            let mut analyser = self.analyser.borrow_mut();
            if let Some(graph) = analyser.as_ref() {
                graph.resume();
            } else {
                *analyser = Analyser::start(element, self.settings().volume);
            }
        }
        self.set_settings(self.settings());
        // Both this call and the AudioContext resume above must begin within
        // the user gesture, before awaiting either browser promise.
        match element.play() {
            Ok(promise) => {
                let weak = Rc::downgrade(transport);
                spawn_local(async move {
                    if let Err(error) = JsFuture::from(promise).await
                        && let Some(transport) = weak.upgrade()
                    {
                        transport.failed_play(generation, error);
                    }
                });
            }
            Err(error) => transport.failed_play(generation, error),
        }
    }

    pub(super) fn pause(&self) {
        let transport = &self.transport;
        transport.wants_play.set(false);
        transport.bump_generation();
        transport.progress.borrow_mut().take();
        transport.buffering(false);
        // Transitioning playback emits the native pause event. If a pending
        // play never got started there may not be one.
        if transport.element.paused() {
            transport.send(AudioEvent::Paused);
        } else {
            let _ = transport.element.pause();
        }
    }

    pub(super) fn seek(&self, position: Duration) {
        self.preload();
        let element = &self.transport.element;
        let upper = media_duration(element).unwrap_or(Duration::MAX);
        element.set_current_time(position.min(upper).as_secs_f64());
        // Before metadata the browser remembers the default playback start;
        // its currentTime getter need not report it until the eventual seek.
        if element.ready_state() >= HtmlMediaElement::HAVE_METADATA {
            self.transport.report_progress();
        }
    }

    pub(super) fn settings(&self) -> PlayerSettings {
        self.settings.get()
    }

    pub(super) fn set_settings(&self, mut settings: PlayerSettings) {
        if nsh_core::audio::check_volume(settings.volume).is_err() {
            settings.volume = self.settings().volume;
        }
        if nsh_core::audio::check_rate(settings.rate).is_err() {
            settings.rate = self.settings().rate;
        }
        self.settings.set(settings);
        let element = &self.transport.element;
        if let Some(analyser) = self.analyser.borrow().as_ref() {
            analyser.set_volume(settings.volume);
            element.set_muted(false);
            element.set_volume(1.0);
        } else {
            element.set_volume(f64::from(settings.volume));
            // iOS ignores writes to element.volume; muted still works.
            element.set_muted(settings.volume == 0.0);
        }
        element.set_default_playback_rate(f64::from(settings.rate));
        element.set_playback_rate(f64::from(settings.rate));
        element.set_loop(settings.looped);
    }

    pub(super) fn analyser(&self) -> Option<[f32; super::BARS]> {
        let transport = &self.transport;
        if transport.element.paused() || transport.element.ended() || transport.buffering.get() {
            return None;
        }
        self.analyser.borrow().as_ref()?.levels()
    }

    pub(super) fn position(&self) -> f64 {
        self.transport.element.current_time()
    }

    pub(super) fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<AudioEvent>> {
        self.events.poll_next_unpin(cx)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.listeners.clear();
        self.transport.progress.borrow_mut().take();
        let element = &self.transport.element;
        let _ = element.pause();
        self.analyser.get_mut().take();
        let _ = element.remove_attribute("src");
        element.load();
    }
}

struct Transport {
    element: HtmlAudioElement,
    send: mpsc::UnboundedSender<AudioEvent>,
    started: Cell<bool>,
    wants_play: Cell<bool>,
    play_generation: Cell<u32>,
    buffering: Cell<bool>,
    duration: Cell<Option<Option<Duration>>>,
    progress: RefCell<Option<ProgressTimer>>,
}

impl Transport {
    fn send(&self, event: AudioEvent) {
        let _ = self.send.unbounded_send(event);
    }

    fn bump_generation(&self) -> u32 {
        let next = self.play_generation.get().wrapping_add(1);
        self.play_generation.set(next);
        next
    }

    fn buffering(&self, buffering: bool) {
        if self.buffering.replace(buffering) != buffering {
            self.send(AudioEvent::Buffer { buffering });
        }
    }

    fn report_progress(&self) {
        let position = Duration::try_from_secs_f64(self.element.current_time()).unwrap_or_default();
        let duration = media_duration(&self.element);
        self.send(AudioEvent::Progress { position, duration });
    }

    fn on_event(self: &Rc<Self>, event: &str) {
        match event {
            "loadedmetadata" | "durationchange"
                if self.element.ready_state() >= HtmlMediaElement::HAVE_METADATA =>
            {
                let duration = media_duration(&self.element);
                if self.duration.replace(Some(duration)) != Some(duration) {
                    self.send(AudioEvent::Load { duration });
                }
            }
            "playing" if self.wants_play.get() && !self.element.paused() => {
                self.buffering(false);
                self.send(AudioEvent::Playing);
                self.report_progress();
                let mut progress = self.progress.borrow_mut();
                if progress.is_none() {
                    let weak = Rc::downgrade(self);
                    *progress = ProgressTimer::new(move || {
                        if let Some(transport) = weak.upgrade() {
                            transport.report_progress();
                        }
                    });
                }
            }
            "waiting" if self.wants_play.get() => self.buffering(true),
            "canplay" => self.buffering(false),
            "pause" if self.element.paused() && !self.element.ended() => {
                self.progress.borrow_mut().take();
                self.buffering(false);
                self.report_progress();
                self.send(AudioEvent::Paused);
            }
            "seeked" => self.report_progress(),
            "ended" if self.element.ended() => {
                self.wants_play.set(false);
                self.progress.borrow_mut().take();
                self.buffering(false);
                self.report_progress();
                self.send(AudioEvent::Ended);
            }
            "error" => {
                if let Some(error) = self.element.error() {
                    let kind = match error.code() {
                        MediaError::MEDIA_ERR_NETWORK => AudioError::Network,
                        MediaError::MEDIA_ERR_SRC_NOT_SUPPORTED => AudioError::NotSupported,
                        _ => AudioError::Decode,
                    };
                    let message = error.message();
                    self.fail(
                        kind,
                        if message.is_empty() {
                            format!("media error {}", error.code())
                        } else {
                            message
                        },
                    );
                }
            }
            _ => {}
        }
    }

    fn failed_play(&self, generation: u32, error: JsValue) {
        if generation != self.play_generation.get() || !self.wants_play.get() {
            return;
        }
        let exception = error.dyn_ref::<DomException>();
        let kind = match exception.map(DomException::name).as_deref() {
            Some("AbortError") => return,
            Some("NotAllowedError") => AudioError::NotAllowed,
            Some("NotSupportedError") => AudioError::NotSupported,
            _ => AudioError::Failed,
        };
        self.fail(
            kind,
            exception.map_or_else(|| js_error(error.clone()), DomException::message),
        );
    }

    fn fail(&self, error: AudioError, message: String) {
        self.wants_play.set(false);
        self.progress.borrow_mut().take();
        self.buffering(false);
        self.send(AudioEvent::Failed { error, message });
    }
}

fn media_duration(element: &HtmlMediaElement) -> Option<Duration> {
    Duration::try_from_secs_f64(element.duration()).ok()
}

struct Listener {
    target: EventTarget,
    event: &'static str,
    callback: Closure<dyn FnMut(Event)>,
}

impl Listener {
    fn new(
        target: &EventTarget,
        event: &'static str,
        callback: impl FnMut(Event) + 'static,
    ) -> Result<Self, String> {
        let callback = Closure::new(callback);
        target
            .add_event_listener_with_callback(event, callback.as_ref().unchecked_ref())
            .map_err(js_error)?;
        Ok(Self {
            target: target.clone(),
            event,
            callback,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback(
            self.event,
            self.callback.as_ref().unchecked_ref(),
        );
    }
}

struct ProgressTimer {
    window: web_sys::Window,
    id: i32,
    _callback: Closure<dyn FnMut()>,
}

impl ProgressTimer {
    fn new(callback: impl FnMut() + 'static) -> Option<Self> {
        let window = web_sys::window()?;
        let callback = Closure::new(callback);
        let id = window
            .set_interval_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                PROGRESS_INTERVAL.as_millis() as i32,
            )
            .ok()?;
        Some(Self {
            window,
            id,
            _callback: callback,
        })
    }
}

impl Drop for ProgressTimer {
    fn drop(&mut self) {
        self.window.clear_interval_with_handle(self.id);
    }
}
