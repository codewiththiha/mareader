//! Shapes that can be morphed into one another.
//!
//! A shape is a rounded rectangle with a radius on each corner and a
//! warp that bows the edges. That is enough to describe the four
//! shapes the app needs and to move between them without a separate
//! mesh for each: a plain rectangle is a rounded rectangle with no
//! radius, a pill is one with the radius at half the height, and a
//! blob is one with the corners pushed out and the edges bowed.

/// One corner's radius and the bow of the two edges that meet there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rounding {
    /// The corner's radius, in points.
    pub radius: f32,
    /// How far the edges bow outward, as a fraction of the corner radius.
    pub warp: f32,
}

impl Rounding {
    /// A plain corner.
    pub fn plain(radius: f32) -> Self {
        Rounding { radius, warp: 0.0 }
    }

    /// A corner with a radius and a bow.
    pub fn new(radius: f32, warp: f32) -> Self {
        Rounding { radius, warp }
    }
}

/// A shape: a rounded rectangle with a radius and a bow per corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The shape's box.
    pub box: crate::geometry::Box2,
    /// The corners, clockwise from the top-left.
    pub corners: [Rounding; 4],
}

impl Shape {
    /// A shape with no rounding at all.
    pub fn rect(box: crate::geometry::Box2) -> Self {
        Shape {
            box,
            corners: [Rounding::plain(0.0); 4],
        }
    }

    /// A shape with the same radius on every corner.
    pub fn rounded(box: crate::geometry::Box2, radius: f32) -> Self {
        Shape {
            box,
            corners: [Rounding::plain(radius); 4],
        }
    }

    /// A shape whose radius fits the box, so opposite edges meet.
    pub fn pill(box: crate::geometry::Box2) -> Self {
        let size = box.size();
        let radius = 0.5 * size.first().copied().unwrap_or(0.0).min(size.get(1).copied().unwrap_or(0.0));
        Shape::rounded(box, radius)
    }

    /// A shape with all four corners pushed out and the edges bowed.
    pub fn blob(box: crate::geometry::Box2, amount: f32) -> Self {
        let size = box.size();
        let radius = 0.5 * size.first().copied().unwrap_or(0.0).min(size.get(1).copied().unwrap_or(0.0));
        Shape {
            box,
            corners: [Rounding::new(radius + amount, 0.6); 4],
        }
    }

    /// The shape moved halfway towards `other`.
    pub fn lerp(self, other: Shape, t: f32) -> Shape {
        let t = t.clamp(0.0, 1.0);
        let mut corners = [Rounding::plain(0.0); 4];
        for (slot, pair) in corners.iter_mut().zip(self.corners.iter().zip(other.corners.iter())) {
            *slot = Rounding {
                radius: pair.0.radius + (pair.1.radius - pair.0.radius) * t,
                warp: pair.0.warp + (pair.1.warp - pair.0.warp) * t,
            };
        }
        let size = self.box.size();
        let other_size = other.box.size();
        let size = [
            size.first().copied().unwrap_or(0.0)
                + (other_size.first().copied().unwrap_or(0.0)
                    - size.first().copied().unwrap_or(0.0))
                    * t,
            size.get(1).copied().unwrap_or(0.0)
                + (other_size.get(1).copied().unwrap_or(0.0) - size.get(1).copied().unwrap_or(0.0)) * t,
        ];
        let centre = self.box.centre();
        let other_centre = other.box.centre();
        let centre = [
            centre.first().copied().unwrap_or(0.0)
                + (other_centre.first().copied().unwrap_or(0.0)
                    - centre.first().copied().unwrap_or(0.0))
                    * t,
            centre.get(1).copied().unwrap_or(0.0)
                + (other_centre.get(1).copied().unwrap_or(0.0)
                    - centre.get(1).copied().unwrap_or(0.0))
                    * t,
        ];
        Shape {
            box: crate::geometry::Box2::from_center_size(centre, size),
            corners,
        }
    }

    /// The shape with a frame's morph applied.
    ///
    /// The frame's corner channels add to the shape's own radii and its
    /// deform adds to the bow, so an animation can round a rectangle into a
    /// pill without the front end knowing what a pill is.
    pub fn with_frame(self, frame: crate::frame::Frame) -> Shape {
        let mut corners = self.corners;
        for (index, corner) in corners.iter_mut().enumerate() {
            let extra = frame.corner.get(index).copied().unwrap_or(0.0);
            corner.radius = (corner.radius + extra).max(0.0);
            corner.warp = (corner.warp + frame.deform).max(0.0);
        }
        Shape {
            box: self.box,
            corners,
        }
    }

    /// The shape's outline, as a ring of points.
    ///
    /// The corner radius is clamped so two neighbouring corners can never
    /// overlap: a shape never turns inside out when it is morphed.
    pub fn outline(&self, steps: usize) -> Vec<[f32; 2]> {
        let steps = steps.max(4);
        let size = self.box.size();
        let width = size.first().copied().unwrap_or(0.0);
        let height = size.get(1).copied().unwrap_or(0.0);
        let half_w = width * 0.5;
        let half_h = height * 0.5;
        // No two corners may claim more than half of the side they share.
        let limit = 0.5 * width.min(height);
        let mut out = Vec::with_capacity(steps * 4);
        let per_corner = (steps / 4).max(1);
        for (index, corner) in self.corners.iter().enumerate() {
            let radius = corner.radius.clamp(0.0, limit);
            let (cx, cy, start) = match index {
                0 => (half_w - radius, half_h - radius, 180.0_f32),
                1 => (-half_w + radius, half_h - radius, 270.0_f32),
                2 => (-half_w + radius, -half_h + radius, 0.0_f32),
                _ => (half_w - radius, -half_h + radius, 90.0_f32),
            };
            for step in 0..per_corner {
                let t = step as f32 / per_corner as f32;
                let angle = (start + t * 90.0).to_radians();
                let (sin, cos) = angle.sin_cos();
                let bow = corner.warp * radius;
                let x = cx + radius * cos + bow * cos;
                let y = cy + radius * sin + bow * sin;
                out.push([
                    self.box.centre().first().copied().unwrap_or(0.0) + x,
                    self.box.centre().get(1).copied().unwrap_or(0.0) + y,
                ]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Box2;

    fn box_at() -> Box2 {
        Box2::new([0.0, 0.0], [100.0, 40.0])
    }

    #[test]
    fn a_rect_has_no_rounding() {
        let shape = Shape::rect(box_at());
        assert!(shape.corners.iter().all(|c| c.radius == 0.0));
        assert_eq!(shape.box, box_at());
    }

    #[test]
    fn a_pill_rounds_to_half_its_short_side() {
        let shape = Shape::pill(box_at());
        assert_eq!(shape.corners[0].radius, 20.0);
    }

    #[test]
    fn a_blob_bows_its_edges() {
        let shape = Shape::blob(box_at(), 6.0);
        assert!(shape.corners.iter().all(|c| c.warp > 0.0));
        assert!(shape.corners[0].radius > 20.0);
    }

    #[test]
    fn a_morph_between_two_shapes_lands_on_the_second() {
        let a = Shape::rect(box_at());
        let b = Shape::blob(box_at(), 6.0);
        let mid = a.lerp(b, 0.5);
        assert!((mid.corners[0].radius - b.corners[0].radius * 0.5).abs() < 1e-5);
        let end = a.lerp(b, 1.0);
        assert_eq!(end.corners, b.corners);
    }

    #[test]
    fn a_morph_past_its_end_stays_at_the_end() {
        let a = Shape::rect(box_at());
        let b = Shape::pill(box_at());
        assert_eq!(a.lerp(b, 2.0).corners, b.corners);
        assert_eq!(a.lerp(b, -1.0).corners, a.corners);
    }

    #[test]
    fn a_morph_moves_the_shape_towards_the_other() {
        let a = Shape::rect(Box2::new([0.0, 0.0], [10.0, 10.0]));
        let b = Shape::rect(Box2::new([100.0, 0.0], [110.0, 10.0]));
        let mid = a.lerp(b, 0.5);
        assert!((mid.box.min[0] - 50.0).abs() < 1e-4, "{:?}", mid.box);
    }

    #[test]
    fn an_outline_has_the_asked_number_of_points() {
        let outline = Shape::rounded(box_at(), 8.0).outline(16);
        assert_eq!(outline.len(), 16);
    }

    #[test]
    fn an_outline_stays_inside_its_box() {
        let outline = Shape::blob(box_at(), 6.0).outline(32);
        for point in outline {
            assert!(point[0] >= -1.0 && point[0] <= 101.0, "x out: {point:?}");
            assert!(point[1] >= -1.0 && point[1] <= 41.0, "y out: {point:?}");
        }
    }

    #[test]
    fn an_oversized_radius_is_clamped_so_the_shape_does_not_turn_inside_out() {
        let shape = Shape::rounded(box_at(), 500.0);
        let outline = shape.outline(32);
        for point in outline {
            assert!(point[0] >= -1.0 && point[0] <= 101.0, "x out: {point:?}");
            assert!(point[1] >= -1.0 && point[1] <= 41.0, "y out: {point:?}");
        }
    }
}
