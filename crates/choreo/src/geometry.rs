//! Boxes and quads: the shapes a frame transforms.

use crate::channel::Axis;

/// A direction on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Towards the left.
    Left,
    /// Towards the right.
    Right,
    /// Towards the top.
    Up,
    /// Towards the bottom.
    Down,
}

impl Direction {
    /// The axis the direction runs along, and the way along it.
    pub fn axis(self) -> (Axis, f32) {
        match self {
            Direction::Left => (Axis::X, -1.0),
            Direction::Right => (Axis::X, 1.0),
            Direction::Up => (Axis::Y, -1.0),
            Direction::Down => (Axis::Y, 1.0),
        }
    }
}

/// A rectangle, held as two corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    /// The smaller corner.
    pub min: [f32; 2],
    /// The larger corner.
    pub max: [f32; 2],
}

impl Box2 {
    /// A box between two corners, in any order.
    pub fn new(a: [f32; 2], b: [f32; 2]) -> Self {
        let low = [
            a.first()
                .copied()
                .unwrap_or(0.0)
                .min(b.first().copied().unwrap_or(0.0)),
            a.get(1)
                .copied()
                .unwrap_or(0.0)
                .min(b.get(1).copied().unwrap_or(0.0)),
        ];
        let high = [
            a.first()
                .copied()
                .unwrap_or(0.0)
                .max(b.first().copied().unwrap_or(0.0)),
            a.get(1)
                .copied()
                .unwrap_or(0.0)
                .max(b.get(1).copied().unwrap_or(0.0)),
        ];
        Box2 {
            min: low,
            max: high,
        }
    }

    /// A box of `size` about `centre`.
    pub fn from_center_size(centre: [f32; 2], size: [f32; 2]) -> Self {
        let half = [
            size.first().copied().unwrap_or(0.0) * 0.5,
            size.get(1).copied().unwrap_or(0.0) * 0.5,
        ];
        Box2 {
            min: [
                centre.first().copied().unwrap_or(0.0) - half.first().copied().unwrap_or(0.0),
                centre.get(1).copied().unwrap_or(0.0) - half.get(1).copied().unwrap_or(0.0),
            ],
            max: [
                centre.first().copied().unwrap_or(0.0) + half.first().copied().unwrap_or(0.0),
                centre.get(1).copied().unwrap_or(0.0) + half.get(1).copied().unwrap_or(0.0),
            ],
        }
    }

    /// The box's width and height.
    pub fn size(&self) -> [f32; 2] {
        [
            self.max.first().copied().unwrap_or(0.0) - self.min.first().copied().unwrap_or(0.0),
            self.max.get(1).copied().unwrap_or(0.0) - self.min.get(1).copied().unwrap_or(0.0),
        ]
    }

    /// The box's middle.
    pub fn centre(&self) -> [f32; 2] {
        let size = self.size();
        [
            self.min.first().copied().unwrap_or(0.0) + size.first().copied().unwrap_or(0.0) * 0.5,
            self.min.get(1).copied().unwrap_or(0.0) + size.get(1).copied().unwrap_or(0.0) * 0.5,
        ]
    }

    /// The box grown by `amount` on every side.
    pub fn expand(&self, amount: f32) -> Box2 {
        Box2 {
            min: [
                self.min.first().copied().unwrap_or(0.0) - amount,
                self.min.get(1).copied().unwrap_or(0.0) - amount,
            ],
            max: [
                self.max.first().copied().unwrap_or(0.0) + amount,
                self.max.get(1).copied().unwrap_or(0.0) + amount,
            ],
        }
    }

    /// Whether the box has room in it.
    pub fn is_positive(&self) -> bool {
        let size = self.size();
        size.first().copied().unwrap_or(0.0) > 0.0 && size.get(1).copied().unwrap_or(0.0) > 0.0
    }
}

/// A shape's four corners, clockwise from the top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    /// The corners: top-left, top-right, bottom-right, bottom-left.
    pub corners: [[f32; 2]; 4],
}

impl Quad {
    /// The quad of a box.
    pub fn from_box(bounds: &Box2) -> Self {
        Quad {
            corners: [
                bounds.min,
                [
                    bounds.max.first().copied().unwrap_or(0.0),
                    bounds.min.get(1).copied().unwrap_or(0.0),
                ],
                bounds.max,
                [
                    bounds.min.first().copied().unwrap_or(0.0),
                    bounds.max.get(1).copied().unwrap_or(0.0),
                ],
            ],
        }
    }

    /// The quad moved by `offset`.
    pub fn translated(self, offset: [f32; 2]) -> Self {
        let mut out = self;
        for corner in &mut out.corners {
            *corner = [
                corner.first().copied().unwrap_or(0.0) + offset.first().copied().unwrap_or(0.0),
                corner.get(1).copied().unwrap_or(0.0) + offset.get(1).copied().unwrap_or(0.0),
            ];
        }
        out
    }

    /// The quad scaled about `pivot`.
    pub fn scaled_about(self, pivot: [f32; 2], scale: [f32; 2]) -> Self {
        let mut out = self;
        for corner in &mut out.corners {
            *corner = [
                pivot.first().copied().unwrap_or(0.0)
                    + (corner.first().copied().unwrap_or(0.0)
                        - pivot.first().copied().unwrap_or(0.0))
                        * scale.first().copied().unwrap_or(1.0),
                pivot.get(1).copied().unwrap_or(0.0)
                    + (corner.get(1).copied().unwrap_or(0.0)
                        - pivot.get(1).copied().unwrap_or(0.0))
                        * scale.get(1).copied().unwrap_or(1.0),
            ];
        }
        out
    }

    /// The quad turned about `pivot`, in radians.
    pub fn turned_about(self, pivot: [f32; 2], radians: f32) -> Self {
        let (sin, cos) = radians.sin_cos();
        let mut out = self;
        for corner in &mut out.corners {
            let dx = corner.first().copied().unwrap_or(0.0) - pivot.first().copied().unwrap_or(0.0);
            let dy = corner.get(1).copied().unwrap_or(0.0) - pivot.get(1).copied().unwrap_or(0.0);
            *corner = [
                pivot.first().copied().unwrap_or(0.0) + dx * cos - dy * sin,
                pivot.get(1).copied().unwrap_or(0.0) + dx * sin + dy * cos,
            ];
        }
        out
    }

    /// The smallest box holding the quad.
    pub fn aabb(self) -> Box2 {
        let mut min = self.corners.first().copied().unwrap_or([0.0, 0.0]);
        let mut max = min;
        for corner in self.corners.iter().skip(1) {
            min = [
                min.first()
                    .copied()
                    .unwrap_or(0.0)
                    .min(corner.first().copied().unwrap_or(0.0)),
                min.get(1)
                    .copied()
                    .unwrap_or(0.0)
                    .min(corner.get(1).copied().unwrap_or(0.0)),
            ];
            max = [
                max.first()
                    .copied()
                    .unwrap_or(0.0)
                    .max(corner.first().copied().unwrap_or(0.0)),
                max.get(1)
                    .copied()
                    .unwrap_or(0.0)
                    .max(corner.get(1).copied().unwrap_or(0.0)),
            ];
        }
        Box2 { min, max }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_at() -> Box2 {
        Box2::new([0.0, 0.0], [100.0, 40.0])
    }

    #[test]
    fn a_box_takes_its_corners_in_any_order() {
        let a = Box2::new([100.0, 40.0], [0.0, 0.0]);
        assert_eq!(a.min, [0.0, 0.0]);
        assert_eq!(a.max, [100.0, 40.0]);
    }

    #[test]
    fn a_box_measures_itself() {
        let b = box_at();
        assert_eq!(b.size(), [100.0, 40.0]);
        assert_eq!(b.centre(), [50.0, 20.0]);
        assert!(b.is_positive());
        assert!(!Box2::new([0.0, 0.0], [0.0, 10.0]).is_positive());
    }

    #[test]
    fn a_box_grows_on_every_side() {
        let grown = box_at().expand(5.0);
        assert_eq!(grown.min, [-5.0, -5.0]);
        assert_eq!(grown.max, [105.0, 45.0]);
    }

    #[test]
    fn a_box_is_built_about_its_centre() {
        let b = Box2::from_center_size([50.0, 20.0], [100.0, 40.0]);
        assert_eq!(b, box_at());
    }

    #[test]
    fn a_quad_keeps_its_box() {
        let q = Quad::from_box(&box_at());
        assert_eq!(q.aabb(), box_at());
        assert_eq!(q.corners[0], [0.0, 0.0]);
        assert_eq!(q.corners[2], [100.0, 40.0]);
    }

    #[test]
    fn a_quad_scales_about_its_pivot() {
        let q = Quad::from_box(&box_at()).scaled_about([0.0, 0.0], [2.0, 2.0]);
        assert_eq!(q.aabb().size(), [200.0, 80.0]);
    }

    #[test]
    fn a_quad_moves_by_its_offset() {
        let q = Quad::from_box(&box_at()).translated([10.0, -5.0]);
        assert_eq!(q.aabb().min, [10.0, -5.0]);
    }

    #[test]
    fn a_quarter_turn_about_a_pivot_moves_the_corners() {
        let q = Quad::from_box(&box_at()).turned_about([50.0, 20.0], std::f32::consts::FRAC_PI_2);
        let aabb = q.aabb();
        assert!((aabb.size()[0] - 40.0).abs() < 1e-4, "swapped: {aabb:?}");
        assert!((aabb.size()[1] - 100.0).abs() < 1e-4, "swapped: {aabb:?}");
    }

    #[test]
    fn a_quad_turned_by_nothing_stays_put() {
        let q = Quad::from_box(&box_at()).turned_about([50.0, 20.0], 0.0);
        assert_eq!(q.aabb(), box_at());
    }
}
