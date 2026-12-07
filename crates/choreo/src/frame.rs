//! The sampled state of every channel, and which of them a timeline drove.

use crate::channel::Channel;

/// Which channels a timeline actually drives.
///
/// A mask lets one timeline sit over another: the outro only replaces the
/// channels it names, and the rest keep the value they had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mask(u32);

impl Mask {
    /// A mask that names nothing.
    pub const EMPTY: Mask = Mask(0);

    /// A mask naming one channel.
    pub fn with(self, channel: Channel) -> Self {
        Mask(self.0 | channel.bit())
    }

    /// Whether the mask names the channel.
    pub fn has(self, channel: Channel) -> bool {
        self.0 & channel.bit() != 0
    }

    /// Every channel either mask names.
    pub fn union(self, other: Mask) -> Self {
        Mask(self.0 | other.0)
    }

    /// Whether the mask names nothing.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// One sampled instant of every channel.
///
/// A frame is plain data: it can be copied, compared and stored. Nothing in
/// it draws; the front end decides what a channel means for its own surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// How solid the subject is, `0..=1`.
    pub opacity: f32,
    /// The offset from the anchor, in points.
    pub offset: [f32; 2],
    /// The scale about the anchor.
    pub scale: [f32; 2],
    /// The turn about the anchor, in radians.
    pub rotation: f32,
    /// The blur radius, in points.
    pub blur: f32,
    /// The brightness, as a multiplier.
    pub brightness: f32,
    /// The colour, as a multiplier per channel.
    pub tint: [f32; 4],
    /// The glow ring's strength, `0..=1`.
    pub ring: f32,
    /// The wipe's progress, `0..=1`.
    pub sweep: f32,
    /// The shape's warp, `0..=1`.
    pub deform: f32,
    /// One corner's radius, in points.
    pub corner: [f32; 4],
}

impl Default for Frame {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Frame {
    /// The frame that changes nothing.
    pub const IDENTITY: Frame = Frame {
        opacity: 1.0,
        offset: [0.0, 0.0],
        scale: [1.0, 1.0],
        rotation: 0.0,
        blur: 0.0,
        brightness: 1.0,
        tint: [1.0, 1.0, 1.0, 1.0],
        ring: 0.0,
        sweep: 1.0,
        deform: 0.0,
        corner: [0.0, 0.0, 0.0, 0.0],
    };

    /// The channel's value.
    pub fn get(self, channel: Channel) -> f32 {
        match channel {
            Channel::Opacity => self.opacity,
            Channel::Offset(axis) => slot(self.offset, Channel::axis_index(axis)),
            Channel::Scale(axis) => slot(self.scale, Channel::axis_index(axis)),
            Channel::Rotation => self.rotation,
            Channel::Blur => self.blur,
            Channel::Brightness => self.brightness,
            Channel::Tint(part) => slot(self.tint, Channel::tint_index(part)),
            Channel::Ring => self.ring,
            Channel::Sweep => self.sweep,
            Channel::Deform => self.deform,
            Channel::Corner(corner) => slot(self.corner, Channel::corner_index(corner)),
        }
    }

    /// Sets the channel's value.
    pub fn set(&mut self, channel: Channel, value: f32) {
        match channel {
            Channel::Opacity => self.opacity = value,
            Channel::Offset(axis) => {
                if let Some(slot) = self.offset.get_mut(Channel::axis_index(axis)) {
                    *slot = value;
                }
            }
            Channel::Scale(axis) => {
                if let Some(slot) = self.scale.get_mut(Channel::axis_index(axis)) {
                    *slot = value;
                }
            }
            Channel::Rotation => self.rotation = value,
            Channel::Blur => self.blur = value,
            Channel::Brightness => self.brightness = value,
            Channel::Tint(part) => {
                if let Some(slot) = self.tint.get_mut(Channel::tint_index(part)) {
                    *slot = value;
                }
            }
            Channel::Ring => self.ring = value,
            Channel::Sweep => self.sweep = value,
            Channel::Deform => self.deform = value,
            Channel::Corner(corner) => {
                if let Some(slot) = self.corner.get_mut(Channel::corner_index(corner)) {
                    *slot = value;
                }
            }
        }
    }

    /// The other frame's values where the mask names them, ours elsewhere.
    pub fn overlay(self, other: Frame, mask: Mask) -> Frame {
        let mut out = self;
        for channel in Channel::ALL {
            if mask.has(channel) {
                out.set(channel, other.get(channel));
            }
        }
        out
    }

    /// This frame's offsets and turn plus the other's.
    ///
    /// Idle drift rides on top of a running entrance, so it adds rather than
    /// replaces.
    pub fn drifted(self, other: Frame) -> Frame {
        let mut out = self;
        for (slot, delta) in out.offset.iter_mut().zip(other.offset.iter()) {
            *slot += delta;
        }
        out.rotation += other.rotation;
        out
    }

    /// The other frame's motion added onto this one.
    ///
    /// Offsets and the turn add; the scale multiplies. That is what an idle
    /// needs: a drift rides on top of an entrance, a breath scales it.
    pub fn layered(self, other: Frame) -> Frame {
        let mut out = self.drifted(other);
        let scale_x =
            out.scale.first().copied().unwrap_or(1.0) * other.scale.first().copied().unwrap_or(1.0);
        let scale_y =
            out.scale.get(1).copied().unwrap_or(1.0) * other.scale.get(1).copied().unwrap_or(1.0);
        out.scale = [scale_x, scale_y];
        out
    }

    /// The frame's motion, scaled by `weight`.
    ///
    /// Opacity and colour are left alone: an idle never changes how solid a
    /// subject is, only where it is and how big.
    pub fn scaled_by(self, weight: f32) -> Frame {
        let mut out = self;
        for slot in out.offset.iter_mut() {
            *slot *= weight;
        }
        out.rotation *= weight;
        let scale_x = 1.0 + (out.scale.first().copied().unwrap_or(1.0) - 1.0) * weight;
        let scale_y = 1.0 + (out.scale.get(1).copied().unwrap_or(1.0) - 1.0) * weight;
        out.scale = [scale_x, scale_y];
        out
    }

    /// Adds an idle float, weighted by how far the subject has settled in.
    ///
    /// A subject that is still appearing does not float yet: it waits for
    /// its entrance to finish before it starts to drift.
    pub fn with_drift(self, drift: [f32; 2]) -> Frame {
        let weight = self.opacity.clamp(0.0, 1.0);
        let mut out = self;
        out.offset[0] += drift[0] * weight;
        out.offset[1] += drift[1] * weight;
        out
    }
}

/// The value in a slot, or zero when the slot is out of range.
fn slot<const N: usize>(values: [f32; N], index: usize) -> f32 {
    values.get(index).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::{Axis, Channel4, Corner};

    #[test]
    fn the_identity_frame_is_neutral() {
        let frame = Frame::IDENTITY;
        assert_eq!(frame.opacity, 1.0);
        assert_eq!(frame.scale, [1.0, 1.0]);
        assert_eq!(frame.brightness, 1.0);
        assert_eq!(frame.sweep, 1.0);
        assert_eq!(frame.offset, [0.0, 0.0]);
    }

    #[test]
    fn a_channel_reads_back_what_it_wrote() {
        let mut frame = Frame::IDENTITY;
        frame.set(Channel::Opacity, 0.25);
        frame.set(Channel::Offset(Axis::Y), -8.0);
        frame.set(Channel::Tint(Channel4::B), 0.5);
        frame.set(Channel::Corner(Corner::TopRight), 6.0);
        assert_eq!(frame.get(Channel::Opacity), 0.25);
        assert_eq!(frame.get(Channel::Offset(Axis::Y)), -8.0);
        assert_eq!(frame.get(Channel::Tint(Channel4::B)), 0.5);
        assert_eq!(frame.get(Channel::Corner(Corner::TopRight)), 6.0);
    }

    #[test]
    fn an_overlay_replaces_only_what_its_mask_names() {
        let base = Frame::IDENTITY;
        let mut top = base;
        top.set(Channel::Opacity, 0.0);
        top.set(Channel::Offset(Axis::Y), -12.0);
        let mask = Mask::EMPTY.with(Channel::Opacity);
        let out = base.overlay(top, mask);
        assert_eq!(out.opacity, 0.0, "the masked channel moved");
        assert_eq!(out.offset, [0.0, 0.0], "the rest stayed");
    }

    #[test]
    fn a_drift_adds_to_the_offsets_and_the_turn() {
        let base = Frame::IDENTITY;
        let mut drift = Frame::IDENTITY;
        drift.set(Channel::Offset(Axis::X), 1.5);
        drift.set(Channel::Rotation, 0.25);
        let out = base.drifted(drift);
        assert_eq!(out.offset[0], 1.5);
        assert_eq!(out.rotation, 0.25);
        assert_eq!(out.opacity, 1.0, "drift leaves the rest alone");
    }

    #[test]
    fn a_mask_knows_which_channels_it_names() {
        let mask = Mask::EMPTY.with(Channel::Ring).with(Channel::Sweep);
        assert!(mask.has(Channel::Ring));
        assert!(mask.has(Channel::Sweep));
        assert!(!mask.has(Channel::Opacity));
        assert!(!mask.is_empty());
        assert!(Mask::EMPTY.is_empty());
    }
}
