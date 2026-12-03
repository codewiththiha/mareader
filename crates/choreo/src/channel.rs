//! What a track drives: one scalar slot of the sampled frame.

/// The two axes of a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// The horizontal axis.
    X,
    /// The vertical axis.
    Y,
}

/// The four channels of a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel4 {
    /// The red channel.
    R,
    /// The green channel.
    G,
    /// The blue channel.
    B,
    /// The alpha channel.
    A,
}

/// The four corners of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    /// The top-left corner.
    TopLeft,
    /// The top-right corner.
    TopRight,
    /// The bottom-right corner.
    BottomRight,
    /// The bottom-left corner.
    BottomLeft,
}

impl Corner {
    /// Every corner, in a fixed order.
    pub const ALL: [Corner; 4] = [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomRight,
        Corner::BottomLeft,
    ];
}

/// One scalar slot a track can drive.
///
/// Every channel is a single number, so a track is a list of keys and the
/// sampling is one interpolation. A channel that reads as a pair, a colour or
/// a set of corners is split into its parts, the way a video editor keeps X
/// and Y on their own tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// How solid the subject is, `0..=1`.
    Opacity,
    /// The offset from the anchor, in points.
    Offset(Axis),
    /// The scale about the anchor.
    Scale(Axis),
    /// The turn about the anchor, in radians.
    Rotation,
    /// The blur radius, in points.
    Blur,
    /// The brightness, as a multiplier.
    Brightness,
    /// The colour, as a multiplier per channel.
    Tint(Channel4),
    /// The glow ring's strength, `0..=1`.
    Ring,
    /// The wipe's progress, `0..=1`.
    Sweep,
    /// The shape's warp, `0..=1`.
    Deform,
    /// One corner's radius, in points.
    Corner(Corner),
}

impl Channel {
    /// Every channel, in a fixed order.
    pub const ALL: [Channel; 19] = [
        Channel::Opacity,
        Channel::Offset(Axis::X),
        Channel::Offset(Axis::Y),
        Channel::Scale(Axis::X),
        Channel::Scale(Axis::Y),
        Channel::Rotation,
        Channel::Blur,
        Channel::Brightness,
        Channel::Tint(Channel4::R),
        Channel::Tint(Channel4::G),
        Channel::Tint(Channel4::B),
        Channel::Tint(Channel4::A),
        Channel::Ring,
        Channel::Sweep,
        Channel::Deform,
        Channel::Corner(Corner::TopLeft),
        Channel::Corner(Corner::TopRight),
        Channel::Corner(Corner::BottomRight),
        Channel::Corner(Corner::BottomLeft),
    ];

    /// The channel's place among all of them.
    pub fn slot_index(self) -> usize {
        match self {
            Channel::Opacity => 0,
            Channel::Offset(Axis::X) => 1,
            Channel::Offset(Axis::Y) => 2,
            Channel::Scale(Axis::X) => 3,
            Channel::Scale(Axis::Y) => 4,
            Channel::Rotation => 5,
            Channel::Blur => 6,
            Channel::Brightness => 7,
            Channel::Tint(Channel4::R) => 8,
            Channel::Tint(Channel4::G) => 9,
            Channel::Tint(Channel4::B) => 10,
            Channel::Tint(Channel4::A) => 11,
            Channel::Ring => 12,
            Channel::Sweep => 13,
            Channel::Deform => 14,
            Channel::Corner(Corner::TopLeft) => 15,
            Channel::Corner(Corner::TopRight) => 16,
            Channel::Corner(Corner::BottomRight) => 17,
            Channel::Corner(Corner::BottomLeft) => 18,
        }
    }

    /// The bit this channel owns in a mask.
    pub fn bit(self) -> u32 {
        1u32 << self.slot_index()
    }

    /// The axis slot of a point.
    pub fn axis_index(axis: Axis) -> usize {
        match axis {
            Axis::X => 0,
            Axis::Y => 1,
        }
    }

    /// The colour slot of a tint.
    pub fn tint_index(channel: Channel4) -> usize {
        match channel {
            Channel4::R => 0,
            Channel4::G => 1,
            Channel4::B => 2,
            Channel4::A => 3,
        }
    }

    /// The corner slot of a shape.
    pub fn corner_index(corner: Corner) -> usize {
        match corner {
            Corner::TopLeft => 0,
            Corner::TopRight => 1,
            Corner::BottomRight => 2,
            Corner::BottomLeft => 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_channel_has_its_own_bit() {
        let mut seen = 0u32;
        for channel in Channel::ALL {
            let bit = channel.bit();
            assert_eq!(bit.count_ones(), 1, "{channel:?} has one bit");
            assert_eq!(seen & bit, 0, "{channel:?} has a fresh bit");
            seen |= bit;
        }
    }

    #[test]
    fn the_channel_count_fits_its_mask() {
        assert!(Channel::ALL.len() <= u32::BITS as usize);
    }

    #[test]
    fn the_slots_line_up_with_their_orders() {
        assert_eq!(Channel::axis_index(Axis::X), 0);
        assert_eq!(Channel::axis_index(Axis::Y), 1);
        assert_eq!(Channel::tint_index(Channel4::A), 3);
        assert_eq!(Channel::corner_index(Corner::BottomLeft), 3);
    }
}
