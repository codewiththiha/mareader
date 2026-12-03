//! Shapes that can be morphed into one another.
//!
//! A shape is a rounded rectangle with a radius and a bow on each corner.
//! That is enough to describe the four shapes the app needs and to move
//! between them without a separate mesh for each: a plain rectangle is a
//! rounded rectangle with no radius, a pill is one with the radius at half
//! the short side, and a blob is one whose corners bow outwards.
//!
//! The box a shape carries is always its bounding box. Two neighbouring
//! corners can never claim more of a side between them than the side has,
//! so a shape never turns inside out when it is morphed.

use crate::geometry::Box2;

/// One corner's radius and the bow of the two edges that meet there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rounding {
    /// The corner's radius, in points.
    pub radius: f32,
    /// How far the corner bows outwards past the plain rounded corner, as a
    /// fraction of its radius.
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
    /// The shape's bounding box.
    pub bounds: Box2,
    /// The corners, clockwise from the top-left.
    pub corners: [Rounding; 4],
}

impl Shape {
    /// A shape with no rounding at all.
    pub fn rect(bounds: Box2) -> Self {
        Shape {
            bounds,
            corners: [Rounding::plain(0.0); 4],
        }
    }

    /// A shape with the same radius on every corner.
    pub fn rounded(bounds: Box2, radius: f32) -> Self {
        Shape {
            bounds,
            corners: [Rounding::plain(radius); 4],
        }
    }

    /// A shape whose radius fits the box, so opposite edges meet.
    pub fn pill(bounds: Box2) -> Self {
        let size = bounds.size();
        let radius = 0.5
            * size
                .first()
                .copied()
                .unwrap_or(0.0)
                .min(size.get(1).copied().unwrap_or(0.0));
        Shape::rounded(bounds, radius)
    }

    /// A shape with all four corners pushed out and bowed.
    pub fn blob(bounds: Box2, amount: f32) -> Self {
        let size = bounds.size();
        let radius = 0.5
            * size
                .first()
                .copied()
                .unwrap_or(0.0)
                .min(size.get(1).copied().unwrap_or(0.0));
        Shape {
            bounds,
            corners: [Rounding::new(radius + amount, 0.6); 4],
        }
    }

    /// The shape moved halfway towards `other`.
    pub fn lerp(self, other: Shape, t: f32) -> Shape {
        let t = t.clamp(0.0, 1.0);
        let mut corners = [Rounding::plain(0.0); 4];
        for (slot, pair) in corners
            .iter_mut()
            .zip(self.corners.iter().zip(other.corners.iter()))
        {
            *slot = Rounding {
                radius: pair.0.radius + (pair.1.radius - pair.0.radius) * t,
                warp: pair.0.warp + (pair.1.warp - pair.0.warp) * t,
            };
        }
        let size = self.bounds.size();
        let other_size = other.bounds.size();
        let size = [
            size.first().copied().unwrap_or(0.0)
                + (other_size.first().copied().unwrap_or(0.0)
                    - size.first().copied().unwrap_or(0.0))
                    * t,
            size.get(1).copied().unwrap_or(0.0)
                + (other_size.get(1).copied().unwrap_or(0.0) - size.get(1).copied().unwrap_or(0.0))
                    * t,
        ];
        let centre = self.bounds.centre();
        let other_centre = other.bounds.centre();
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
            bounds: Box2::from_center_size(centre, size),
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
            bounds: self.bounds,
            corners,
        }
    }

    /// The corner radii, shrunk where two of them would not fit.
    ///
    /// The top two corners share the top edge and the left two share the
    /// left edge, so neither pair may claim more than the edge between them.
    fn fitted_radii(&self) -> [f32; 4] {
        let size = self.bounds.size();
        let width = size.first().copied().unwrap_or(0.0);
        let height = size.get(1).copied().unwrap_or(0.0);
        let mut radii = [
            self.corners
                .first()
                .copied()
                .unwrap_or_default()
                .radius
                .max(0.0),
            self.corners
                .get(1)
                .copied()
                .unwrap_or_default()
                .radius
                .max(0.0),
            self.corners
                .get(2)
                .copied()
                .unwrap_or_default()
                .radius
                .max(0.0),
            self.corners
                .get(3)
                .copied()
                .unwrap_or_default()
                .radius
                .max(0.0),
        ];
        // (first, second, the side they share)
        let pairs = [
            (0usize, 1usize, width),
            (2, 3, width),
            (0, 3, height),
            (1, 2, height),
        ];
        for (a, b, side) in pairs {
            let sum = radii.get(a).copied().unwrap_or(0.0) + radii.get(b).copied().unwrap_or(0.0);
            if sum > side && sum > 0.0 {
                let share = side / sum;
                if let Some(slot) = radii.get_mut(a) {
                    *slot *= share;
                }
                if let Some(slot) = radii.get_mut(b) {
                    *slot *= share;
                }
            }
        }
        radii
    }

    /// The shape's outline, as a ring of points.
    ///
    /// The bounds are the shape's reference box. A plain rounded corner
    /// stays inside it; a bowed one reaches up to `warp * radius` past it,
    /// which is how a blob bulges out of its rectangle.
    pub fn outline(&self, steps: usize) -> Vec<[f32; 2]> {
        let steps = steps.max(4);
        let size = self.bounds.size();
        let half_w = size.first().copied().unwrap_or(0.0) * 0.5;
        let half_h = size.get(1).copied().unwrap_or(0.0) * 0.5;
        let centre = self.bounds.centre();
        let radii = self.fitted_radii();
        let per_corner = (steps / 4).max(1);
        let mut out = Vec::with_capacity(per_corner * 4);
        for index in 0..4 {
            let radius = radii.get(index).copied().unwrap_or(0.0);
            let warp = self.corners.get(index).copied().unwrap_or_default().warp;
            // The corner's centre, and the angle its arc starts at.
            let (cx, cy, start) = match index {
                0 => (-half_w + radius, -half_h + radius, 180.0_f32),
                1 => (half_w - radius, -half_h + radius, 270.0_f32),
                2 => (half_w - radius, half_h - radius, 0.0_f32),
                _ => (-half_w + radius, half_h - radius, 90.0_f32),
            };
            for step in 0..per_corner {
                let t = step as f32 / per_corner as f32;
                let angle = (start + t * 90.0).to_radians();
                let (sin, cos) = angle.sin_cos();
                let mut x = cx + radius * cos;
                let mut y = cy + radius * sin;
                // The bow is nothing where the edges meet and most in the
                // middle of the corner, so the two ends still meet the edges.
                let bow = warp * radius * (std::f32::consts::PI * t).sin();
                let reach = (x * x + y * y).sqrt();
                if reach > 0.0 {
                    x += bow * x / reach;
                    y += bow * y / reach;
                }
                out.push([
                    centre.first().copied().unwrap_or(0.0) + x,
                    centre.get(1).copied().unwrap_or(0.0) + y,
                ]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_at() -> Box2 {
        Box2::new([0.0, 0.0], [100.0, 40.0])
    }

    #[test]
    fn a_rect_has_no_rounding() {
        let shape = Shape::rect(box_at());
        assert!(shape.corners.iter().all(|c| c.radius == 0.0));
        assert_eq!(shape.bounds, box_at());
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
        assert!((mid.bounds.min[0] - 50.0).abs() < 1e-4, "{:?}", mid.bounds);
    }

    #[test]
    fn an_outline_has_the_asked_number_of_points() {
        let outline = Shape::rounded(box_at(), 8.0).outline(16);
        assert_eq!(outline.len(), 16);
    }

    #[test]
    fn a_plain_outline_stays_inside_its_box() {
        let outline = Shape::rounded(box_at(), 8.0).outline(32);
        for point in outline {
            assert!(point[0] >= -0.5 && point[0] <= 100.5, "x out: {point:?}");
            assert!(point[1] >= -0.5 && point[1] <= 40.5, "y out: {point:?}");
        }
    }

    #[test]
    fn a_bowed_shape_reaches_out_of_its_box() {
        let plain = Shape::rounded(box_at(), 8.0).outline(32);
        let bowed = Shape {
            bounds: box_at(),
            corners: [Rounding::new(8.0, 0.8); 4],
        }
        .outline(32);
        let outside = |outline: &[[f32; 2]]| {
            outline
                .iter()
                .any(|p| p[0] < -0.5 || p[0] > 100.5 || p[1] < -0.5 || p[1] > 40.5)
        };
        assert!(!outside(&plain), "a plain corner stays in");
        assert!(outside(&bowed), "a bowed corner reaches out");
    }

    #[test]
    fn an_oversized_radius_is_clamped_so_the_shape_does_not_turn_inside_out() {
        let shape = Shape::rounded(box_at(), 500.0);
        let outline = shape.outline(32);
        for point in outline {
            assert!(point[0] >= -0.5 && point[0] <= 100.5, "x out: {point:?}");
            assert!(point[1] >= -0.5 && point[1] <= 40.5, "y out: {point:?}");
        }
    }

    #[test]
    fn a_rect_outline_hugs_its_corners() {
        let outline = Shape::rect(box_at()).outline(8);
        for point in outline {
            assert!(
                point[0] == 0.0 || point[0] == 100.0,
                "a square corner is on the edge: {point:?}"
            );
            assert!(
                point[1] == 0.0 || point[1] == 40.0,
                "a square corner is on the edge: {point:?}"
            );
        }
    }

    #[test]
    fn a_bow_pushes_the_middle_of_a_corner_outwards() {
        let plain = Shape::rounded(box_at(), 8.0).outline(32);
        let bowed = Shape {
            bounds: box_at(),
            corners: [Rounding::new(8.0, 0.8); 4],
        }
        .outline(32);
        let plain_reach = plain
            .iter()
            .map(|p| (p[0] - 50.0).abs() + (p[1] - 20.0).abs())
            .fold(0.0_f32, f32::max);
        let bowed_reach = bowed
            .iter()
            .map(|p| (p[0] - 50.0).abs() + (p[1] - 20.0).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            bowed_reach > plain_reach,
            "the bow should reach further: {bowed_reach} vs {plain_reach}"
        );
    }

    #[test]
    fn two_neighbouring_corners_never_claim_more_than_the_side_they_share() {
        let shape = Shape::rounded(box_at(), 30.0);
        let radii = shape.fitted_radii();
        assert!(radii[0] + radii[1] <= 100.0 + 1e-4, "the top edge fits");
        assert!(radii[0] + radii[3] <= 40.0 + 1e-4, "the left edge fits");
    }
}
