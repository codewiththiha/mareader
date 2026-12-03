//! Keys on one channel, and how a track is sampled between them.

use crate::ease::Ease;

/// One point on a channel's timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// When the key sits, in seconds from the timeline's start.
    pub at: f64,
    /// The value the channel holds there.
    pub value: f32,
    /// The curve used to arrive here from the key before it.
    pub ease: Ease,
}

impl Key {
    /// A key at `at` holding `value`, arrived at along `ease`.
    pub fn new(at: f64, value: f32, ease: Ease) -> Self {
        Key { at, value, ease }
    }
}

/// The keys of one channel, in time order.
///
/// A track with one key holds that value for ever. A track with none holds
/// nothing and leaves its channel alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    keys: Vec<Key>,
}

impl Track {
    /// A track with no keys.
    pub fn new() -> Self {
        Track { keys: Vec::new() }
    }

    /// Adds a key, keeping the keys in time order.
    pub fn push(&mut self, key: Key) -> &mut Self {
        let at = self
            .keys
            .partition_point(|k| k.at <= key.at);
        self.keys.insert(at, key);
        self
    }

    /// The value at `t`, and whether a curve is still running.
    pub fn sample(&self, t: f64) -> (f32, bool) {
        let Some(first) = self.keys.first() else {
            return (0.0, false);
        };
        if t <= first.at {
            return (first.value, false);
        }
        let Some(last) = self.keys.last() else {
            return (0.0, false);
        };
        if t >= last.at {
            return (last.value, false);
        }
        let index = self.keys.partition_point(|k| k.at <= t).saturating_sub(1);
        let (Some(from), Some(to)) = (self.keys.get(index), self.keys.get(index + 1)) else {
            return (0.0, false);
        };
        let span = to.at - from.at;
        if span <= 0.0 {
            return (to.value, false);
        }
        let u = ((t - from.at) / span) as f32;
        let eased = to.ease.eval(u);
        let value = from.value + (to.value - from.value) * eased;
        (value, u < 1.0)
    }

    /// Whether the track holds anything.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// How many keys the track holds.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// When the track's last key sits.
    pub fn duration(&self) -> f64 {
        self.keys.last().map_or(0.0, |k| k.at)
    }

    /// The track's keys, in time order.
    pub fn keys(&self) -> &[Key] {
        &self.keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        let mut t = Track::new();
        t.push(Key::new(0.0, 0.0, Ease::Linear))
            .push(Key::new(1.0, 10.0, Ease::Linear));
        t
    }

    #[test]
    fn an_empty_track_holds_nothing() {
        let t = Track::new();
        assert!(t.is_empty());
        assert_eq!(t.len(), 0);
        assert_eq!(t.sample(0.5), (0.0, false));
        assert_eq!(t.duration(), 0.0);
    }

    #[test]
    fn a_track_holds_its_first_value_before_it_starts() {
        let t = track();
        assert_eq!(t.sample(-1.0), (0.0, false));
        assert_eq!(t.sample(0.0), (0.0, false));
    }

    #[test]
    fn a_track_holds_its_last_value_after_it_ends() {
        let t = track();
        assert_eq!(t.sample(1.0), (10.0, false));
        assert_eq!(t.sample(9.0), (10.0, false));
    }

    #[test]
    fn a_track_interpolates_between_its_keys() {
        let t = track();
        let (mid, moving) = t.sample(0.5);
        assert!((mid - 5.0).abs() < 1e-5, "midpoint: {mid}");
        assert!(moving, "still running");
    }

    #[test]
    fn the_curve_into_a_key_is_that_key_s_own() {
        let mut t = Track::new();
        t.push(Key::new(0.0, 0.0, Ease::Linear))
            .push(Key::new(1.0, 1.0, Ease::Out));
        let (early, _) = t.sample(0.5);
        let out_at_half = Ease::Out.eval(0.5);
        assert!((early - out_at_half).abs() < 1e-5, "uses the arriving key");
    }

    #[test]
    fn keys_stay_in_time_order_however_they_arrive() {
        let mut t = Track::new();
        t.push(Key::new(2.0, 2.0, Ease::Linear))
            .push(Key::new(0.0, 0.0, Ease::Linear))
            .push(Key::new(1.0, 1.0, Ease::Linear));
        let times: Vec<f64> = t.keys().iter().map(|k| k.at).collect();
        assert_eq!(times, vec![0.0, 1.0, 2.0]);
    }

    #[test]
    fn a_single_key_holds_for_ever() {
        let mut t = Track::new();
        t.push(Key::new(0.5, 7.0, Ease::Linear));
        assert_eq!(t.sample(0.0), (7.0, false));
        assert_eq!(t.sample(5.0), (7.0, false));
        assert_eq!(t.duration(), 0.5);
    }
}
