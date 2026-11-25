use nsh_core::Cursor;
use pam_editor_core::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BoundaryEdge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

impl BoundaryEdge {
    pub(super) fn cursor(self) -> Cursor {
        match self {
            Self::North | Self::South => Cursor::RowResize,
            Self::East | Self::West => Cursor::ColResize,
            Self::NorthEast | Self::SouthWest => Cursor::NeswResize,
            Self::NorthWest | Self::SouthEast => Cursor::NwseResize,
        }
    }
}

/// Hit-tests the world-space boundary, giving corners precedence over sides.
/// The caller converts the 8-point screen-space tolerance with the camera scale.
pub(super) fn hit_boundary(bounds: Rect, world: [f64; 2], threshold: f64) -> Option<BoundaryEdge> {
    let left = f64::from(bounds.x);
    let right = f64::from(bounds.x + bounds.width);
    let top = f64::from(bounds.y);
    let bottom = f64::from(bounds.y + bounds.height);
    let [x, y] = world;
    let within_x = x >= left - threshold && x <= right + threshold;
    let within_y = y >= top - threshold && y <= bottom + threshold;
    match (
        within_y && (x - left).abs() <= threshold,
        within_y && (x - right).abs() <= threshold,
        within_x && (y - top).abs() <= threshold,
        within_x && (y - bottom).abs() <= threshold,
    ) {
        (true, _, true, _) => Some(BoundaryEdge::NorthWest),
        (_, true, true, _) => Some(BoundaryEdge::NorthEast),
        (true, _, _, true) => Some(BoundaryEdge::SouthWest),
        (_, true, _, true) => Some(BoundaryEdge::SouthEast),
        (true, _, _, _) => Some(BoundaryEdge::West),
        (_, true, _, _) => Some(BoundaryEdge::East),
        (_, _, true, _) => Some(BoundaryEdge::North),
        (_, _, _, true) => Some(BoundaryEdge::South),
        _ => None,
    }
}

/// Returns (PAM position, size). The boundary's world origin is the negative
/// of its PAM position; dragging its west or north edge changes both fields.
pub(super) fn resized_boundary(
    edge: BoundaryEdge,
    original_size: [f64; 2],
    original_position: [f64; 2],
    delta: [f64; 2],
) -> ([f64; 2], [f64; 2]) {
    use BoundaryEdge::*;

    let mut position = original_position;
    let mut size = original_size;
    match edge {
        West | NorthWest | SouthWest => {
            let dx = delta[0].min(original_size[0] - 1.0);
            position[0] -= dx;
            size[0] = (original_size[0] - dx).max(1.0);
        }
        East | NorthEast | SouthEast => size[0] = (original_size[0] + delta[0]).max(1.0),
        North | South => {}
    }
    match edge {
        North | NorthEast | NorthWest => {
            let dy = delta[1].min(original_size[1] - 1.0);
            position[1] -= dy;
            size[1] = (original_size[1] - dy).max(1.0);
        }
        South | SouthEast | SouthWest => size[1] = (original_size[1] + delta[1]).max(1.0),
        East | West => {}
    }
    (position, size)
}

#[cfg(test)]
mod tests {
    use super::{BoundaryEdge::*, *};

    #[test]
    fn hits_each_corner_and_edge_at_a_fixed_screen_tolerance() {
        let bounds = Rect {
            x: -20.0,
            y: -30.0,
            width: 100.0,
            height: 80.0,
        };
        let threshold = 8.0 / 2.0;
        for (point, edge) in [
            ([-24.0, -34.0], NorthWest),
            ([84.0, -34.0], NorthEast),
            ([-24.0, 54.0], SouthWest),
            ([84.0, 54.0], SouthEast),
            ([-24.0, 10.0], West),
            ([84.0, 10.0], East),
            ([30.0, -34.0], North),
            ([30.0, 54.0], South),
        ] {
            assert_eq!(hit_boundary(bounds, point, threshold), Some(edge));
        }
        for point in [[30.0, 10.0], [-24.1, -34.0], [30.0, 54.1], [-20.0, 80.0]] {
            assert_eq!(hit_boundary(bounds, point, threshold), None);
        }
    }

    #[test]
    fn each_edge_moves_only_its_own_sides() {
        let size = [100.0, 80.0];
        let position = [20.0, 30.0];
        for (edge, expected_position, expected_size) in [
            (North, [20.0, 40.0], [100.0, 90.0]),
            (South, [20.0, 30.0], [100.0, 70.0]),
            (East, [20.0, 30.0], [125.0, 80.0]),
            (West, [-5.0, 30.0], [75.0, 80.0]),
            (NorthEast, [20.0, 40.0], [125.0, 90.0]),
            (NorthWest, [-5.0, 40.0], [75.0, 90.0]),
            (SouthEast, [20.0, 30.0], [125.0, 70.0]),
            (SouthWest, [-5.0, 30.0], [75.0, 70.0]),
        ] {
            assert_eq!(
                resized_boundary(edge, size, position, [25.0, -10.0]),
                (expected_position, expected_size),
                "{edge:?}",
            );
        }
    }

    #[test]
    fn corner_resize_clamps_at_one_and_keeps_the_opposite_corner() {
        let size = [100.0, 80.0];
        let position = [20.0, 30.0];
        for (edge, delta, expected_position) in [
            (NorthWest, [500.0, 500.0], [-79.0, -49.0]),
            (NorthEast, [-500.0, 500.0], [20.0, -49.0]),
            (SouthWest, [500.0, -500.0], [-79.0, 30.0]),
            (SouthEast, [-500.0, -500.0], [20.0, 30.0]),
        ] {
            assert_eq!(
                resized_boundary(edge, size, position, delta),
                (expected_position, [1.0, 1.0]),
                "{edge:?}",
            );
        }
    }

    #[test]
    fn cursor_matches_the_moving_axis() {
        assert_eq!(North.cursor(), Cursor::RowResize);
        assert_eq!(South.cursor(), Cursor::RowResize);
        assert_eq!(East.cursor(), Cursor::ColResize);
        assert_eq!(West.cursor(), Cursor::ColResize);
        assert_eq!(NorthEast.cursor(), Cursor::NeswResize);
        assert_eq!(SouthWest.cursor(), Cursor::NeswResize);
        assert_eq!(NorthWest.cursor(), Cursor::NwseResize);
        assert_eq!(SouthEast.cursor(), Cursor::NwseResize);
    }
}
