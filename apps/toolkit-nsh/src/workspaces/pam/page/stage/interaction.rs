use nsh_core::{element::create_root, prelude::*};

use super::gesture::{BoundaryEdge, hit_boundary, resized_boundary};
use crate::workspaces::pam::workspace::{PamTab, PamWorkspace, camera_scale};

#[derive(Clone, Copy)]
struct Drag {
    tab: PamTab,
    start: [f32; 2],
    kind: DragKind,
}

#[derive(Clone, Copy)]
enum DragKind {
    Pan([f32; 2]),
    Boundary {
        edge: BoundaryEdge,
        scale: f32,
        dimensions: [f64; 2],
        position: [f64; 2],
    },
}

pub(super) fn input(state: PamWorkspace, viewport: Signal<[f32; 2]>) -> View {
    // NSH disposes a view's owned signals before its cleanup. Keep the
    // captured gesture readable until we have finalized it on unmount.
    let (drag_owner, drag) = create_root(|| signal_with(None::<Drag>, SignalEquals::Never));
    let hover = signal(None::<BoundaryEdge>);
    let cursor = computed(move || match drag.get().map(|drag| drag.kind) {
        Some(DragKind::Pan(_)) => Cursor::Grabbing,
        Some(DragKind::Boundary { edge, .. }) => edge.cursor(),
        None if state.boundary.get() => hover.get().map_or(Cursor::Default, BoundaryEdge::cursor),
        None => Cursor::Default,
    });

    // A release belongs to its original tab, even if the workspace switched
    // tabs or rebuilt this overlay while the pointer was down.
    let finish = move || {
        if let Some(current) = drag.get_untracked() {
            if matches!(current.kind, DragKind::Boundary { .. }) {
                state.finish_stage_edit(current.tab);
            }
            drag.set(None);
        }
    };
    effect(move || {
        let active = state.active.get();
        if let Some(current) = drag.get_untracked()
            && active != Some(current.tab)
        {
            finish();
            hover.set(None);
        }
    });
    cleanup(move || {
        let current = drag.get_untracked();
        drag_owner.dispose();
        if let Some(Drag {
            tab,
            kind: DragKind::Boundary { .. },
            ..
        }) = current
        {
            state.finish_stage_edit(tab);
        }
        state.cursor_world.try_set(None);
    });

    let move_pointer = move |position: [f32; 2]| {
        let size = viewport.get_untracked();
        let inside = position
            .into_iter()
            .zip(size)
            .all(|(p, length)| p.is_finite() && p >= 0.0 && p <= length && length > 0.0);
        let tab = if inside {
            state.active.get_untracked()
        } else {
            None
        };
        let (coordinate, edge) =
            tab.map_or((None, None), |tab| screen_point(state, tab, size, position));
        state.cursor_world.set(coordinate);
        hover.set(edge);
    };
    let move_drag = move |event: &ResponderEvent| {
        let Some(current) = drag.get_untracked() else {
            return;
        };
        if state.active.get_untracked() != Some(current.tab) {
            finish();
            return;
        }
        let delta = points(event.gesture.delta);
        let size = viewport.get_untracked();
        if !delta.into_iter().all(f32::is_finite) {
            return;
        }
        // Calculate from the press, not from the last motion. Coalesced
        // updates, returning to the press and leaving the stage stay accurate.
        if delta != [0.0, 0.0] || drag_moved(current) {
            match current.kind {
                DragKind::Pan(pan) => state.pan_stage(current.tab, size, pan, delta),
                DragKind::Boundary {
                    edge,
                    scale,
                    dimensions,
                    position,
                } => {
                    let delta = delta.map(|component| f64::from(component) / f64::from(scale));
                    let (position, dimensions) =
                        resized_boundary(edge, dimensions, position, delta);
                    state.resize_stage(current.tab, position, dimensions, size, scale);
                }
            }
        }
        move_pointer(std::array::from_fn(|axis| {
            current.start[axis] + delta[axis]
        }));
    };

    let mut input = view()
        .absolute()
        .inset_0()
        .test_id("pam-stage-input")
        .cursor(Cursor::Default)
        .on_wheel(move |event: &WheelEvent| {
            let delta = event.delta.points(Points(16.0)).y.0;
            if delta != 0.0 {
                finish();
                let point = points(event.position);
                state.zoom(
                    viewport.get_untracked(),
                    point,
                    (-delta * 0.0015).exp().clamp(0.8, 1.25),
                );
                move_pointer(point);
            }
        })
        .on_mouse_move(move |event: &MouseEvent| {
            if drag.get_untracked().is_none() {
                move_pointer(points(event.position));
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            if drag.get_untracked().is_none() {
                state.cursor_world.set(None);
                hover.set(None);
            }
        })
        .claim_touches(TouchClaim::on_start().ask(move |request: &ClaimRequest| {
            if request.event.gesture.active_touches == 1 && state.active.get_untracked().is_some() {
                request.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |event: &ResponderEvent| {
            finish();
            let Some(tab) = state.active.get_untracked() else {
                return;
            };
            let start = points(event.location);
            let size = viewport.get_untracked();
            let (coordinate, edge) = screen_point(state, tab, size, start);
            state.cursor_world.set(coordinate);
            hover.set(edge);
            let kind = tab.model.with_untracked(|model| match edge {
                Some(edge) => DragKind::Boundary {
                    edge,
                    scale: camera_scale(model, size),
                    dimensions: model.document.pam.size,
                    position: model.document.pam.position,
                },
                None => DragKind::Pan(model.pan),
            });
            drag.set(Some(Drag { tab, start, kind }));
        })
        .on_responder_move(move_drag)
        .on_responder_release(move |event: &ResponderEvent| {
            move_drag(event);
            finish();
        })
        .on_responder_terminate(move |_: &ResponderEvent| {
            finish();
            state.cursor_world.set(None);
            hover.set(None);
        });
    for value in [
        Cursor::Grabbing,
        Cursor::RowResize,
        Cursor::ColResize,
        Cursor::NeswResize,
        Cursor::NwseResize,
    ] {
        input = input.style_when(
            move || cursor.get() == value,
            move |style| style.cursor(value),
        );
    }
    input
}

fn points(point: Point<Points>) -> [f32; 2] {
    [point.x.0, point.y.0]
}

fn drag_moved(drag: Drag) -> bool {
    drag.tab.model.with_untracked(|model| match drag.kind {
        DragKind::Pan(pan) => model.pan != pan,
        DragKind::Boundary {
            dimensions,
            position,
            ..
        } => model.document.pam.size != dimensions || model.document.pam.position != position,
    })
}

fn screen_point(
    state: PamWorkspace,
    tab: PamTab,
    viewport: [f32; 2],
    point: [f32; 2],
) -> (Option<[f64; 2]>, Option<BoundaryEdge>) {
    tab.model.with_untracked(|model| {
        let scale = f64::from(camera_scale(model, viewport));
        if !scale.is_finite() || scale <= 0.0 {
            return (None, None);
        }
        let world = std::array::from_fn(|axis| {
            f64::from(point[axis] - viewport[axis] / 2.0) / scale - f64::from(model.pan[axis])
        });
        let relative = std::array::from_fn(|axis| world[axis] + model.document.pam.position[axis]);
        let edge = (state.boundary.get_untracked() && !state.busy.get_untracked())
            .then(|| hit_boundary(model.document.pam_bounds(), world, 8.0 / scale))
            .flatten();
        (Some(relative), edge)
    })
}
