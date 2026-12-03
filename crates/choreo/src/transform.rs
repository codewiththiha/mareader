//! Applying a frame to a shape.
//!
//! This is where the engine stops describing motion and starts changing
//! it: a [`Frame`] and an [`Anchor`] turn a shape into the shape the user
//! should see. The order is fixed — translate, scale, then rotate — so
//! a grow and a spin compose the same way every time.

use crate::anchor::Anchor;
use crate::frame::Frame;
use crate::geometry::{Box2, Quad};
use crate::shape::Shape;

/// A shape and where it pivots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Subject {
    /// The shape to move.
    pub shape: Shape,
    /// The point the shape turns and grows about.
    pub anchor: Anchor,
}

impl Subject {
    /// A subject with a centred anchor.
    pub fn new(shape: Shape) -> Self {
        Subject {
            shape,
            anchor: Anchor::Center,
        }
    }

    /// A subject that pivots about `anchor`.
    pub fn anchored(shape: Shape, anchor: Anchor) -> Self {
        Subject { shape, anchor }
    }

    /// The point the subject pivots about, in the subject's own space.
    pub fn pivot(&self) -> [f32; 2] {
        self.anchor.point_in(self.shape.bounds)
    }

    /// The subject's shape with the frame's morph applied.
    ///
    /// The frame's corner channels add to the shape's own radii, and its
    /// deform adds to the bow, so an animation can round a rectangle into a
    /// pill without the front end knowing what a pill is.
    pub fn shaped(&self, frame: Frame) -> Shape {
        self.shape.with_frame(frame)
    }

    /// The subject with the frame's motion applied.
    ///
    /// The order is fixed: scale about the pivot, then move, then turn about
    /// the moved pivot. The offset is in the parent's units, so a shape that
    /// grows while it slides keeps the same distance from where it was.
    pub fn posed(&self, frame: Frame) -> Quad {
        let pivot = self.pivot();
        let moved = [
            pivot.first().copied().unwrap_or(0.0) + frame.offset.first().copied().unwrap_or(0.0),
            pivot.get(1).copied().unwrap_or(0.0) + frame.offset.get(1).copied().unwrap_or(0.0),
        ];
        let mut quad = Quad::from_box(&self.shape.bounds);
        quad = quad.scaled_about(pivot, frame.scale);
        quad = quad.translated(frame.offset);
        quad = quad.turned_about(moved, frame.rotation);
        quad
    }

    /// The subject's box after the frame is applied.
    pub fn posed_box(&self, frame: Frame) -> Box2 {
        self.posed(frame).aabb()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Channel;
    use crate::shape::Rounding;

    fn subject() -> Subject {
        Subject::new(Shape::rect(Box2::new([0.0, 0.0], [100.0, 40.0])))
    }

    #[test]
    fn a_still_subject_keeps_its_box() {
        let s = subject();
        assert_eq!(s.posed_box(Frame::default()), s.shape.bounds);
    }

    #[test]
    fn an_offset_moves_the_subject() {
        let s = subject();
        let frame = Frame {
            offset: [10.0, 0.0],
            ..Frame::default()
        };
        assert_eq!(s.posed_box(frame).min, [10.0, 0.0]);
    }

    #[test]
    fn a_scale_grows_about_the_centre() {
        let s = subject();
        let frame = Frame {
            scale: [2.0, 2.0],
            ..Frame::default()
        };
        let box2 = s.posed_box(frame);
        assert_eq!(box2.size(), [200.0, 80.0]);
        assert_eq!(box2.centre(), [50.0, 20.0]);
    }

    #[test]
    fn a_scale_grows_about_the_anchor_instead() {
        let s = Subject::anchored(
            Shape::rect(Box2::new([0.0, 0.0], [100.0, 40.0])),
            Anchor::TopLeft,
        );
        let frame = Frame {
            scale: [2.0, 2.0],
            ..Frame::default()
        };
        let box2 = s.posed_box(frame);
        assert_eq!(box2.min, [0.0, 0.0], "the pivot stays put");
        assert_eq!(box2.size(), [200.0, 80.0]);
    }

    #[test]
    fn a_rotation_turns_the_subject() {
        let s = subject();
        let frame = Frame {
            rotation: std::f32::consts::FRAC_PI_2,
            ..Frame::default()
        };
        let size = s.posed_box(frame).size();
        assert!((size[0] - 40.0).abs() < 1e-4, "{size:?}");
        assert!((size[1] - 100.0).abs() < 1e-4, "{size:?}");
    }

    #[test]
    fn a_slide_keeps_its_distance_while_the_shape_grows() {
        let s = subject();
        let still = s.posed_box(Frame::default());
        let frame = Frame {
            offset: [10.0, 0.0],
            scale: [2.0, 2.0],
            ..Frame::default()
        };
        let box2 = s.posed_box(frame);
        assert_eq!(box2.size(), [200.0, 80.0], "the shape grew");
        let moved = box2.centre().first().copied().unwrap_or(0.0)
            - still.centre().first().copied().unwrap_or(0.0);
        assert_eq!(moved, 10.0, "the slide did not");
    }

    #[test]
    fn a_slide_alone_moves_the_subject() {
        let s = subject();
        let frame = Frame {
            offset: [10.0, 0.0],
            ..Frame::default()
        };
        assert_eq!(s.posed_box(frame).min, [10.0, 0.0]);
    }

    #[test]
    fn a_frame_rounds_the_subject() {
        let s = subject();
        let mut frame = Frame::default();
        frame.set(Channel::Corner(crate::channel::Corner::TopLeft), 8.0);
        let shaped = s.shaped(frame);
        assert_eq!(shaped.corners[0].radius, 8.0);
        assert_eq!(shaped.corners[1].radius, 0.0, "only the named corner moved");
    }

    #[test]
    fn a_frame_bows_the_subject() {
        let s = subject();
        let mut frame = Frame::default();
        frame.set(Channel::Deform, 0.5);
        let shaped = s.shaped(frame);
        assert_eq!(shaped.corners[0].warp, 0.5);
    }

    #[test]
    fn a_shape_keeps_its_own_radius_under_a_frame() {
        let s = Subject::new(Shape::rounded(
            Box2::new([0.0, 0.0], [100.0, 40.0]),
            6.0,
        ));
        let mut frame = Frame::default();
        frame.set(Channel::Corner(crate::channel::Corner::TopLeft), 4.0);
        assert_eq!(s.shaped(frame).corners[0].radius, 10.0);
    }

    #[test]
    fn a_frame_never_shrinks_a_corner_below_nothing() {
        let s = Subject::new(Shape::rect(Box2::new([0.0, 0.0], [100.0, 40.0])));
        let mut frame = Frame::default();
        frame.set(Channel::Corner(crate::channel::Corner::TopLeft), 8.0);
        let shaped = s.shaped(frame);
        assert_eq!(shaped.corners[0], Rounding::plain(8.0));
    }
}
