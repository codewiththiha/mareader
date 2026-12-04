//! Tracks for many channels, sampled together into one frame.

use crate::channel::Channel;
use crate::ease::Ease;
use crate::frame::{Frame, Mask};
use crate::track::{Key, Track};

/// The tracks of a timeline, one per channel.
///
/// Sampling a timeline gives one frame and the mask of the channels it drove,
/// so a second timeline can sit over the first without erasing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    tracks: Vec<(Channel, Track)>,
}

impl Timeline {
    /// A timeline with no tracks.
    pub fn new() -> Self {
        Timeline { tracks: Vec::new() }
    }

    /// Adds a key to a channel's track, making the track if it is not there.
    ///
    /// The same channel twice adds to the same track, so a caller may ask for
    /// it again without losing the keys it already holds.
    pub fn key(&mut self, channel: Channel, at: f64, value: f32, ease: Ease) -> &mut Self {
        let at_index = match self.tracks.iter().position(|(c, _)| *c == channel) {
            Some(index) => index,
            None => {
                self.tracks.push((channel, Track::new()));
                self.tracks.len() - 1
            }
        };
        if let Some((_, track)) = self.tracks.get_mut(at_index) {
            track.push(Key::new(at, value, ease));
        }
        self
    }

    /// The track for a channel, if the timeline has one.
    pub fn get(&self, channel: Channel) -> Option<&Track> {
        self.tracks
            .iter()
            .find(|(c, _)| *c == channel)
            .map(|(_, track)| track)
    }

    /// The sampled state at `t`, and the channels that were driven.
    pub fn sample(&self, t: f64) -> (Frame, Mask) {
        let mut frame = Frame::IDENTITY;
        let mut mask = Mask::EMPTY;
        for (channel, track) in &self.tracks {
            if track.is_empty() {
                continue;
            }
            let (value, _) = track.sample(t);
            frame.set(*channel, value);
            mask = mask.with(*channel);
        }
        (frame, mask)
    }

    /// The sampled state at `t`, and whether any curve is still running.
    pub fn running(&self, t: f64) -> (Frame, Mask, bool) {
        let moving = self
            .tracks
            .iter()
            .any(|(_, track)| !track.is_empty() && track.sample(t).1);
        let (frame, mask) = self.sample(t);
        (frame, mask, moving)
    }

    /// This timeline played backwards: `elapsed` into an exit of `duration`.
    ///
    /// `ease` curves the exit's progress; `Linear` mirrors the original,
    /// inheriting its feel. Works for any keys or curves the timeline holds.
    pub fn reverse_sample(&self, elapsed: f64, duration: f64, ease: Ease) -> (Frame, Mask) {
        let span = self.duration();
        let progress = if duration <= 0.0 {
            1.0
        } else {
            (elapsed / duration).clamp(0.0, 1.0)
        };
        let at = span * (1.0 - f64::from(ease.eval(progress as f32)));
        self.sample(at)
    }

    /// How long the timeline runs.
    pub fn duration(&self) -> f64 {
        self.tracks
            .iter()
            .map(|(_, track)| track.duration())
            .fold(0.0, f64::max)
    }

    /// Whether the timeline drives anything.
    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|(_, track)| track.is_empty())
    }

    /// The channels the timeline drives.
    pub fn channels(&self) -> impl Iterator<Item = Channel> + '_ {
        self.tracks.iter().map(|(channel, _)| *channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Axis;

    fn ramp() -> Timeline {
        let mut tl = Timeline::new();
        tl.key(Channel::Opacity, 0.0, 0.0, Ease::Linear)
            .key(Channel::Opacity, 1.0, 1.0, Ease::Linear)
            .key(Channel::Offset(Axis::Y), 0.0, 8.0, Ease::Linear)
            .key(Channel::Offset(Axis::Y), 1.0, 0.0, Ease::Linear);
        tl
    }

    #[test]
    fn the_same_channel_keeps_one_track() {
        let mut tl = Timeline::new();
        tl.key(Channel::Opacity, 0.0, 0.0, Ease::Linear).key(
            Channel::Opacity,
            1.0,
            1.0,
            Ease::Linear,
        );
        assert_eq!(tl.channels().count(), 1, "one track for the channel");
        let (frame, _) = tl.sample(0.5);
        assert!((frame.opacity - 0.5).abs() < 1e-5);
    }

    #[test]
    fn sampling_gives_the_values_and_the_channels_driven() {
        let (frame, mask) = ramp().sample(0.0);
        assert_eq!(frame.opacity, 0.0);
        assert_eq!(frame.offset[1], 8.0);
        assert_eq!(frame.offset[0], 0.0, "the other axis stayed");
        assert!(mask.has(Channel::Opacity));
        assert!(mask.has(Channel::Offset(Axis::Y)));
        assert!(!mask.has(Channel::Rotation));
    }

    #[test]
    fn a_timeline_says_whether_a_curve_is_still_running() {
        let tl = ramp();
        let (_, _, running) = tl.running(0.5);
        assert!(running, "mid-flight");
        let (_, _, done) = tl.running(1.5);
        assert!(!done, "settled");
    }

    #[test]
    fn an_empty_timeline_drives_nothing() {
        let tl = Timeline::new();
        assert!(tl.is_empty());
        let (frame, mask) = tl.sample(0.5);
        assert_eq!(frame, Frame::IDENTITY);
        assert!(mask.is_empty());
        assert_eq!(tl.duration(), 0.0);
    }

    #[test]
    fn the_duration_is_the_last_key_of_the_longest_track() {
        let mut tl = ramp();
        tl.key(Channel::Blur, 2.5, 4.0, Ease::Linear);
        assert_eq!(tl.duration(), 2.5);
    }

    #[test]
    fn a_channel_with_no_keys_leaves_its_value_alone() {
        let mut tl = Timeline::new();
        tl.key(Channel::Opacity, 0.0, 0.25, Ease::Linear);
        let (frame, mask) = tl.sample(0.5);
        assert_eq!(frame.opacity, 0.25);
        assert!(
            !mask.has(Channel::Blur),
            "an untouched channel is not driven"
        );
    }

    #[test]
    fn a_track_can_be_read_back() {
        let tl = ramp();
        let track = tl.get(Channel::Opacity);
        assert!(track.is_some_and(|t| t.len() == 2));
        assert!(tl.get(Channel::Ring).is_none());
    }

    #[test]
    fn a_reverse_mirrors_the_original_at_every_instant() {
        let tl = ramp();
        let dur = tl.duration();
        for i in 0..=20 {
            let e = dur * f64::from(i) / 20.0;
            let (back, mask) = tl.reverse_sample(e, dur, Ease::Linear);
            let (forward, _) = tl.sample(dur - e);
            assert!(
                (back.opacity - forward.opacity).abs() < 1e-5
                    && (back.offset[1] - forward.offset[1]).abs() < 1e-4,
                "the reverse mirrors at {e}"
            );
            assert!(mask.has(Channel::Opacity), "it drives the same channels");
        }
    }

    #[test]
    fn a_reverse_leaves_from_the_end_and_lands_at_the_start() {
        let tl = ramp();
        let dur = tl.duration();
        let (start, _) = tl.reverse_sample(0.0, dur, Ease::Linear);
        assert_eq!(start.opacity, 1.0, "it leaves from rest");
        assert_eq!(start.offset[1], 0.0);
        let (end, _) = tl.reverse_sample(dur, dur, Ease::Linear);
        assert_eq!(end.opacity, 0.0, "it lands where the intro began");
        assert_eq!(end.offset[1], 8.0);
    }

    #[test]
    fn a_reverse_can_run_at_its_own_pace() {
        let tl = ramp();
        let dur = tl.duration();
        let (mid, _) = tl.reverse_sample(dur, dur * 2.0, Ease::Linear);
        let (half, _) = tl.sample(dur * 0.5);
        assert_eq!(mid, half, "half reversed at the original span");
    }
}
