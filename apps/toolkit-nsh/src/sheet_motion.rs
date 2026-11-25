//! Independent entrance tracks for the legacy workspace sheets.
use nsh_core::prelude::*;

pub(crate) const LEGACY_SPRING: Easing = Easing::Bezier(0.38, 1.21, 0.22, 1.0);

#[derive(Clone, Copy)]
pub(crate) struct SheetMotion {
    pub(crate) backdrop: Motion,
    pub(crate) panel: Motion,
}

#[derive(Clone, Copy)]
pub(crate) enum Edge {
    Left,
    Right,
    Bottom,
}

impl SheetMotion {
    pub(crate) fn open(edge: Edge) -> Self {
        let (offset, distance) = match edge {
            Edge::Left => (MotionChannel::TranslateX, -34.0),
            Edge::Right => (MotionChannel::TranslateX, 34.0),
            Edge::Bottom => (MotionChannel::TranslateY, 28.0),
        };
        let backdrop =
            MotionSpec::new(KeyframeTiming::new(180.0)).values(MotionChannel::Opacity, [0.0, 1.0]);
        let panel = MotionSpec::new(KeyframeTiming::new(260.0).easing(LEGACY_SPRING))
            .values(MotionChannel::Opacity, [0.0, 1.0])
            .values(MotionChannel::Scale, [0.985, 1.0])
            .values(offset, [distance, 0.0]);
        Self {
            backdrop: motion().entering(backdrop),
            panel: motion().entering(panel),
        }
    }
}
