//! GTK's NSH player cannot change rate. Use a GStreamer timed segment and
//! `scaletempo` for WEM previews, keeping position in the original sample time.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    task::{Context, Poll},
    time::Duration,
};

use futures_channel::mpsc;
use futures_util::StreamExt as _;
use gstreamer::{self as gst, glib, prelude::*};
use nsh_core::audio::{AudioError, AudioEvent, PROGRESS_INTERVAL, PlayerSettings};

pub(super) struct Player {
    _bus_watch: gst::bus::BusWatchGuard,
    transport: Rc<Transport>,
    events: mpsc::UnboundedReceiver<AudioEvent>,
}

impl Player {
    pub(super) fn new(uri: &str, settings: PlayerSettings) -> Result<Self, String> {
        gst::init().map_err(|error| error.to_string())?;
        Self::build(uri, settings, None)
    }

    fn build(
        uri: &str,
        settings: PlayerSettings,
        audio_sink: Option<&gst::Element>,
    ) -> Result<Self, String> {
        let tempo = gst::ElementFactory::make("scaletempo")
            .build()
            .map_err(|error| error.to_string())?;
        let pipeline = gst::ElementFactory::make("playbin")
            .property("uri", uri)
            .property_from_str("flags", "audio+soft-volume")
            .property("audio-filter", tempo)
            .property("volume", f64::from(settings.volume))
            .build()
            .map_err(|error| error.to_string())?;
        if let Some(audio_sink) = audio_sink {
            pipeline.set_property("audio-sink", audio_sink);
        }
        let bus = pipeline.bus().ok_or("GStreamer audio bus is unavailable")?;
        let (send, events) = mpsc::unbounded();
        let transport = Rc::new(Transport {
            pipeline,
            send,
            phase: Cell::new(Phase::Idle),
            requested_state: Cell::new(gst::State::Null),
            settings: Cell::new(settings),
            wants_play: Cell::new(false),
            playing: Cell::new(false),
            ended: Cell::new(false),
            seeking: Cell::new(false),
            pending_seek: Cell::new(None),
            position: Cell::new(Duration::ZERO),
            applied_rate: Cell::new(1.0),
            progress: RefCell::new(None),
        });
        let weak = Rc::downgrade(&transport);
        let watch = bus
            .add_watch_local(move |_, message| {
                if let Some(transport) = weak.upgrade() {
                    transport.message(message);
                }
                glib::ControlFlow::Continue
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            _bus_watch: watch,
            transport,
            events,
        })
    }

    pub(super) fn preload(&self) {
        self.transport.preload();
    }

    pub(super) fn play(&self) {
        let transport = &self.transport;
        transport.wants_play.set(true);
        if transport.ended.replace(false) && transport.pending_seek.get().is_none() {
            transport.pending_seek.set(Some(Duration::ZERO));
        }
        transport.preload();
        if transport.phase.get() == Phase::Loading {
            transport.event(AudioEvent::Buffer { buffering: true });
        }
        transport.reconcile();
    }

    pub(super) fn pause(&self) {
        let transport = &self.transport;
        transport.wants_play.set(false);
        // Pausing must take effect even during an outstanding seek.
        if transport.phase.get() == Phase::Ready {
            transport.transition(gst::State::Paused);
        }
        transport.stop_progress();
        transport.event(AudioEvent::Paused);
    }

    pub(super) fn seek(&self, position: Duration) {
        self.transport.pending_seek.set(Some(position));
        self.transport.preload();
        self.transport.reconcile();
    }

    pub(super) fn settings(&self) -> PlayerSettings {
        self.transport.settings.get()
    }

    pub(super) fn set_settings(&self, settings: PlayerSettings) {
        self.transport.settings.set(settings);
        self.transport
            .pipeline
            .set_property("volume", f64::from(settings.volume));
        self.transport.reconcile();
    }

    pub(super) fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<AudioEvent>> {
        self.events.poll_next_unpin(cx)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Loading,
    Ready,
    Failed,
}

struct Transport {
    pipeline: gst::Element,
    send: mpsc::UnboundedSender<AudioEvent>,
    phase: Cell<Phase>,
    requested_state: Cell<gst::State>,
    settings: Cell<PlayerSettings>,
    wants_play: Cell<bool>,
    playing: Cell<bool>,
    ended: Cell<bool>,
    seeking: Cell<bool>,
    pending_seek: Cell<Option<Duration>>,
    position: Cell<Duration>,
    applied_rate: Cell<f32>,
    progress: RefCell<Option<glib::SourceId>>,
}

impl Transport {
    fn event(&self, event: AudioEvent) {
        let _ = self.send.unbounded_send(event);
    }

    fn transition(&self, next: gst::State) -> Option<gst::StateChangeSuccess> {
        if self.requested_state.replace(next) == next {
            return None;
        }
        match self.pipeline.set_state(next) {
            Ok(result) => Some(result),
            Err(error) => {
                self.fail(AudioError::Failed, &error.to_string());
                None
            }
        }
    }

    fn preload(&self) {
        if matches!(self.phase.get(), Phase::Ready | Phase::Loading) {
            return;
        }
        self.phase.set(Phase::Loading);
        self.position.set(Duration::ZERO);
        self.applied_rate.set(1.0);
        if matches!(
            self.transition(gst::State::Paused),
            Some(gst::StateChangeSuccess::Success | gst::StateChangeSuccess::NoPreroll),
        ) {
            self.async_done();
        }
    }

    // A flushing seek establishes a new rate segment. Coalesce later seeks
    // and settings until that segment has prerolled, including while paused.
    fn reconcile(&self) {
        if self.phase.get() != Phase::Ready || self.seeking.get() {
            return;
        }
        let rate = self.settings.get().rate;
        let target = self.pending_seek.take().or_else(|| {
            (self.applied_rate.get() != rate && !self.ended.get()).then(|| self.current_position())
        });
        if let Some(position) = target {
            let position = self.duration().map_or(position, |end| position.min(end));
            let at = gst::ClockTime::try_from(position).unwrap_or(gst::ClockTime::MAX);
            self.seeking.set(true);
            let result = self.pipeline.seek(
                f64::from(rate),
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::SeekType::Set,
                at,
                gst::SeekType::None,
                gst::ClockTime::NONE,
            );
            if result.is_ok() {
                self.applied_rate.set(rate);
                self.ended.set(false);
                self.position.set(position);
            } else {
                self.fail(
                    AudioError::NotSupported,
                    "GStreamer rejected the audio seek",
                );
            }
        } else if self.wants_play.get() {
            self.transition(gst::State::Playing);
        }
    }

    fn async_done(&self) {
        if self.phase.get() == Phase::Loading {
            self.phase.set(Phase::Ready);
            self.event(AudioEvent::Load {
                duration: self.duration(),
            });
            self.event(AudioEvent::Buffer { buffering: false });
        }
        if self.seeking.replace(false) {
            self.report_progress();
        }
        self.reconcile();
    }

    fn duration(&self) -> Option<Duration> {
        self.pipeline
            .query_duration::<gst::ClockTime>()
            .map(Duration::from)
    }

    fn current_position(&self) -> Duration {
        self.pipeline
            .query_position::<gst::ClockTime>()
            .map_or_else(|| self.position.get(), Duration::from)
    }

    fn report_progress(&self) {
        if self.seeking.get() {
            return;
        }
        let position = self.current_position();
        self.position.set(position);
        self.event(AudioEvent::Progress {
            position,
            duration: self.duration(),
        });
    }

    fn start_progress(self: &Rc<Self>) {
        if self.playing.replace(true) {
            return;
        }
        self.event(AudioEvent::Playing);
        let weak = Rc::downgrade(self);
        *self.progress.borrow_mut() = Some(glib::timeout_add_local(PROGRESS_INTERVAL, move || {
            let Some(transport) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            transport.report_progress();
            glib::ControlFlow::Continue
        }));
    }

    fn stop_progress(&self) {
        self.playing.set(false);
        if let Some(progress) = self.progress.borrow_mut().take() {
            progress.remove();
        }
    }

    fn finish(&self) {
        if self.settings.get().looped && self.wants_play.get() {
            self.pending_seek.set(Some(Duration::ZERO));
            self.reconcile();
        } else if self.phase.get() == Phase::Ready && self.wants_play.replace(false) {
            self.ended.set(true);
            self.stop_progress();
            self.transition(gst::State::Paused);
            self.event(AudioEvent::Ended);
        }
    }

    fn fail(&self, error: AudioError, message: &str) {
        if self.phase.replace(Phase::Failed) == Phase::Failed {
            return;
        }
        self.stop_progress();
        self.wants_play.set(false);
        self.seeking.set(false);
        self.ended.set(false);
        self.pending_seek.set(None);
        self.requested_state.set(gst::State::Null);
        let _ = self.pipeline.set_state(gst::State::Null);
        self.event(AudioEvent::Failed {
            error,
            message: message.to_owned(),
        });
    }

    fn message(self: &Rc<Self>, message: &gst::Message) {
        let from_pipeline = message.src() == Some(self.pipeline.upcast_ref());
        match message.view() {
            gst::MessageView::Error(error) => {
                self.fail(AudioError::Decode, error.error().message())
            }
            gst::MessageView::AsyncDone(_) if from_pipeline => self.async_done(),
            gst::MessageView::StateChanged(changed)
                if from_pipeline
                    && changed.current() == gst::State::Playing
                    && self.phase.get() == Phase::Ready
                    && self.wants_play.get() =>
            {
                self.start_progress();
            }
            gst::MessageView::Eos(_) if from_pipeline => self.finish(),
            _ => {}
        }
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.stop_progress();
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        f64::consts::TAU,
        sync::{Arc, Mutex},
        thread,
        time::Instant,
    };

    const SAMPLE_RATE: usize = 16_000;
    const LENGTH: Duration = Duration::from_secs(6);

    fn tone() -> tempfile::NamedTempFile {
        let file = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
        let mut wav = hound::WavWriter::create(
            file.path(),
            hound::WavSpec {
                channels: 1,
                sample_rate: SAMPLE_RATE as u32,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..SAMPLE_RATE * LENGTH.as_secs() as usize {
            wav.write_sample(
                (12_000.0 * (TAU * 440.0 * i as f64 / SAMPLE_RATE as f64).sin()) as i16,
            )
            .unwrap();
        }
        wav.finalize().unwrap();
        file
    }

    fn capturing_sink(samples: Arc<Mutex<Vec<i16>>>) -> gst::Bin {
        let sink = gst::ElementFactory::make("fakesink")
            .property("sync", true)
            .build()
            .unwrap();
        let caps = gst::Caps::builder("audio/x-raw")
            .field("format", "S16LE")
            .field("rate", SAMPLE_RATE as i32)
            .field("channels", 1i32)
            .field("layout", "interleaved")
            .build();
        let filter = gst::ElementFactory::make("capsfilter")
            .property("caps", caps)
            .build()
            .unwrap();
        let bin = gst::Bin::new();
        bin.add_many([&filter, &sink]).unwrap();
        filter.link(&sink).unwrap();
        let pad = gst::GhostPad::with_target(&filter.static_pad("sink").unwrap()).unwrap();
        bin.add_pad(&pad).unwrap();
        sink.static_pad("sink")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                if let Some(buffer) = info.buffer()
                    && let Ok(buffer) = buffer.map_readable()
                {
                    samples.lock().unwrap().extend(
                        buffer
                            .as_slice()
                            .chunks_exact(2)
                            .map(|sample| i16::from_le_bytes([sample[0], sample[1]])),
                    );
                }
                gst::PadProbeReturn::Ok
            })
            .unwrap();
        bin
    }

    fn pump(player: &mut Player) -> Vec<AudioEvent> {
        let context = glib::MainContext::default();
        while context.pending() {
            context.iteration(false);
        }
        let mut result = Vec::new();
        let mut cx = Context::from_waker(std::task::Waker::noop());
        while let Poll::Ready(Some(event)) = player.poll_next(&mut cx) {
            if let AudioEvent::Failed { message, .. } = &event {
                panic!("audio pipeline failed: {message}");
            }
            result.push(event);
        }
        result
    }

    fn wait_for(
        player: &mut Player,
        label: &str,
        predicate: impl Fn(&AudioEvent) -> bool,
    ) -> AudioEvent {
        let start = Instant::now();
        loop {
            if let Some(event) = pump(player).into_iter().find(&predicate) {
                return event;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "timed out waiting for {label}"
            );
            thread::sleep(Duration::from_millis(8));
        }
    }

    fn advance(player: &mut Player, duration: Duration) -> f64 {
        let start = Instant::now();
        let position = player.transport.current_position().as_secs_f64();
        while start.elapsed() < duration {
            pump(player);
            thread::sleep(Duration::from_millis(8));
        }
        (player.transport.current_position().as_secs_f64() - position)
            / start.elapsed().as_secs_f64()
    }

    fn near(at: Duration, target: Duration) -> bool {
        at.abs_diff(target) < Duration::from_millis(140)
    }

    #[test]
    fn local_audio_preserves_pitch_position_pause_and_replay_at_variable_rates() {
        gst::init().unwrap();
        let context = glib::MainContext::default();
        let _owned = context.acquire().unwrap();
        let input = tone();
        let uri = url::Url::from_file_path(input.path()).unwrap();
        let samples = Arc::new(Mutex::new(Vec::new()));
        let output = capturing_sink(samples.clone());
        let mut player = Player::build(
            uri.as_str(),
            PlayerSettings::default(),
            Some(output.upcast_ref()),
        )
        .unwrap();
        player.preload();
        wait_for(
            &mut player,
            "duration",
            |event| matches!(event, AudioEvent::Load { duration: Some(length) } if *length == LENGTH),
        );

        let target = Duration::from_millis(1200);
        player.seek(target);
        wait_for(
            &mut player,
            "paused seek",
            |event| matches!(event, AudioEvent::Progress { position, .. } if near(*position, target)),
        );
        player.play();
        wait_for(&mut player, "play", |event| {
            matches!(event, AudioEvent::Playing)
        });
        let normal = advance(&mut player, Duration::from_millis(480));
        assert!(
            (0.80..1.20).contains(&normal),
            "normal playback position advances at {normal}x"
        );

        let before = player.transport.current_position();
        let mut settings = player.settings();
        settings.rate = 2.0;
        player.set_settings(settings);
        wait_for(
            &mut player,
            "rate change without a jump",
            |event| matches!(event, AudioEvent::Progress { position, .. } if near(*position, before)),
        );
        samples.lock().unwrap().clear();
        let fast = advance(&mut player, Duration::from_millis(520));
        assert!(
            (1.65..2.35).contains(&fast),
            "fast playback position advances at {fast}x"
        );
        let rendered = std::mem::take(&mut *samples.lock().unwrap());
        assert!(
            rendered.len() > SAMPLE_RATE / 3,
            "too few audio samples reached the sink"
        );
        let crossings = rendered
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        let pitch = crossings as f64 * SAMPLE_RATE as f64 / rendered.len() as f64;
        assert!(
            (420.0..460.0).contains(&pitch),
            "440 Hz tone changed pitch to {pitch} Hz"
        );
        eprintln!(
            "WEM Linux output: {normal:.2}× normal, {fast:.2}× fast, {pitch:.1} Hz at fast speed"
        );

        player.pause();
        wait_for(&mut player, "pause", |event| {
            matches!(event, AudioEvent::Paused)
        });
        assert!(advance(&mut player, Duration::from_millis(160)).abs() < 0.35);
        settings.rate = 0.75;
        settings.volume = 0.0;
        player.set_settings(settings);
        assert_eq!(player.transport.pipeline.property::<f64>("volume"), 0.0);
        let target = Duration::from_millis(4700);
        player.seek(Duration::from_millis(3400));
        player.seek(target);
        wait_for(
            &mut player,
            "latest seek while paused",
            |event| matches!(event, AudioEvent::Progress { position, .. } if near(*position, target)),
        );
        assert!(!player.transport.playing.get());
        player.play();
        wait_for(&mut player, "resume", |event| {
            matches!(event, AudioEvent::Playing)
        });
        let slow = advance(&mut player, Duration::from_millis(480));
        assert!(
            (0.56..0.94).contains(&slow),
            "slow playback position advances at {slow}x"
        );
        eprintln!("WEM Linux output: {slow:.2}× slow after paused seek");
        wait_for(&mut player, "end of file", |event| {
            matches!(event, AudioEvent::Ended)
        });
        player.play();
        wait_for(&mut player, "replay", |event| {
            matches!(event, AudioEvent::Playing)
        });
        assert!(player.transport.current_position() < Duration::from_millis(250));
    }
}
