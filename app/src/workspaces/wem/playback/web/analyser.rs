//! Tap the actual browser playback signal before the WEM preview gain.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use js_sys::{Promise, Uint8Array};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AnalyserNode, AudioContext, GainNode, HtmlAudioElement, MediaElementAudioSourceNode,
};

use super::super::{
    BARS,
    spectrum::{self, FFT_LEN, MAX_DB, MIN_DB, SMOOTHING},
};

thread_local! {
    // One context for the played tabs. The last attached preview closes it;
    // just opening a file never creates or unlocks an AudioContext.
    static CONTEXT: RefCell<Weak<SharedContext>> = const { RefCell::new(Weak::new()) };
}

struct SharedContext(AudioContext);

impl SharedContext {
    fn get() -> Option<Rc<Self>> {
        CONTEXT.with(|cell| {
            if let Some(existing) = cell.borrow().upgrade() {
                return Some(existing);
            }
            let new = Rc::new(Self(AudioContext::new().ok()?));
            cell.replace(Rc::downgrade(&new));
            Some(new)
        })
    }
}

impl Drop for SharedContext {
    fn drop(&mut self) {
        if let Ok(closed) = self.0.close() {
            observe(closed);
        }
    }
}

fn observe(promise: Promise) {
    spawn_local(async move {
        // Closing the tab while an unlock is pending can reject this promise.
        let _ = JsFuture::from(promise).await;
    });
}

pub(super) struct Analyser {
    context: Rc<SharedContext>,
    source: MediaElementAudioSourceNode,
    meter: Option<AnalyserNode>,
    gain: GainNode,
    bins: Uint8Array,
}

impl Analyser {
    pub(super) fn start(element: &HtmlAudioElement, volume: f32) -> Option<Self> {
        let context = SharedContext::get()?;
        let audio = &context.0;
        let gain = audio.create_gain().ok()?;
        gain.gain().set_value(volume);
        gain.connect_with_audio_node(&audio.destination()).ok()?;

        // Prepare the output chain before rerouting the element. The meter
        // sees the original signal, including when WEM mutes its output.
        let meter = audio.create_analyser().ok().and_then(|node| {
            node.set_fft_size(FFT_LEN as u32);
            node.set_min_decibels(f64::from(MIN_DB));
            node.set_max_decibels(f64::from(MAX_DB));
            node.set_smoothing_time_constant(f64::from(SMOOTHING));
            node.connect_with_audio_node(&gain).ok()?;
            Some(node)
        });
        let source = audio.create_media_element_source(element).ok()?;
        let meter = meter.filter(|node| source.connect_with_audio_node(node).is_ok());
        if meter.is_none() {
            source.connect_with_audio_node(&gain).ok()?;
        }
        let analyser = Self {
            context,
            source,
            meter,
            gain,
            bins: Uint8Array::new_with_length((FFT_LEN / 2) as u32),
        };
        analyser.resume();
        Some(analyser)
    }

    pub(super) fn resume(&self) {
        // Start the unlock synchronously from the same gesture as play().
        if let Ok(resumed) = self.context.0.resume() {
            observe(resumed);
        }
    }

    pub(super) fn set_volume(&self, volume: f32) {
        self.gain.gain().set_value(volume);
    }

    pub(super) fn levels(&self) -> Option<[f32; BARS]> {
        self.meter
            .as_ref()?
            .get_byte_frequency_data_with_u8_array(&self.bins);
        let mut bins = [0; FFT_LEN / 2];
        self.bins.copy_to(&mut bins);
        Some(spectrum::bands(&bins))
    }
}

impl Drop for Analyser {
    fn drop(&mut self) {
        let _ = self.source.disconnect();
        if let Some(meter) = &self.meter {
            let _ = meter.disconnect();
        }
        let _ = self.gain.disconnect();
    }
}
