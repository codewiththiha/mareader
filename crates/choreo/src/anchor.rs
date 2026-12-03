//! Where a transform pivots.

/// The point a transform pivots on.
///
/// A shape's own middle is the usual anchor; a corner or an exact point lets
/// an entrance grow out of one place, the way a video editor's transform
/// origin does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Anchor {
    /// The top-left corner.
    TopLeft,
    /// The middle of the top edge.
    TopCenter,
    /// The top-right corner.
    TopRight,
    /// The middle of the left edge.
    MiddleLeft,
    /// The middle of the shape.
    #[default]
    Center,
    /// The middle of the right edge.
    MiddleRight,
    /// The bottom-left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    BottomCenter,
    /// The bottom-right corner.
    BottomRight,
    /// An exact point in the shape's own space.
    Point([f32; 2]),
}

impl Anchor {
    /// The anchor's share across the shape, `0..=1` on each axis.
    pub fn share(self) -> [f32; 2] {
        match self {
            Self::TopLeft => [0.0, 0.0],
            Self::TopCenter => [0.5, 0.0],
            Self::TopRight => [1.0, 0.0],
            Self::MiddleLeft => [0.0, 0.5],
            Self::Center => [0.5, 0.5],
            Self::MiddleRight => [1.0, 0.5],
            Self::BottomLeft => [0.0, 1.0],
            Self::BottomCenter => [0.5, 1.0],
            Self::BottomRight => [1.0, 1.0],
            Self::Point(_) => [0.5, 0.5],
        }
    }

    /// The anchor's point on a shape of `size`, measured from its corner.
    pub fn at(self, size: [f32; 2]) -> [f32; 2] {
        match self {
            Self::Point(point) => point,
            other => {
                let share = other.share();
                let width = size.first().copied().unwrap_or(0.0);
                let height = size.get(1).copied().unwrap_or(0.0);
                [
                    width * share.first().copied().unwrap_or(0.0),
                    height * share.get(1).copied().unwrap_or(0.0),
                ]
            }
        }
    }

    /// The anchor's point on a box, in the box's own coordinates.
    pub fn point_in(self, bounds: crate::geometry::Box2) -> [f32; 2] {
        let at = self.at(bounds.size());
        [
            bounds.min.first().copied().unwrap_or(0.0) + at.first().copied().unwrap_or(0.0),
            bounds.min.get(1).copied().unwrap_or(0.0) + at.get(1).copied().unwrap_or(0.0),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_named_anchors_sit_where_they_say() {
        let size = [100.0, 40.0];
        assert_eq!(Anchor::TopLeft.at(size), [0.0, 0.0]);
        assert_eq!(Anchor::TopCenter.at(size), [50.0, 0.0]);
        assert_eq!(Anchor::Center.at(size), [50.0, 20.0]);
        assert_eq!(Anchor::MiddleRight.at(size), [100.0, 20.0]);
        assert_eq!(Anchor::BottomRight.at(size), [100.0, 40.0]);
    }

    #[test]
    fn an_exact_point_is_kept_as_it_is() {
        assert_eq!(Anchor::Point([12.0, -3.0]).at([100.0, 40.0]), [12.0, -3.0]);
    }

    #[test]
    fn the_default_anchor_is_the_middle() {
        assert_eq!(Anchor::default(), Anchor::Center);
    }
}
