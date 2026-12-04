//! A hover chain: the first member arrives, the rest are already there.
//!
//! Sweeping a pointer along submenu triggers is not a series of decisions:
//! the first earns its entrance, every handoff after it is instant.

/// How long a chain stays warm after its last member was seen.
///
/// A handoff inside the window skips the entrance; a longer gap means the
/// pointer left and came back, so the next one arrives properly again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chain {
    /// Seconds since the last member within which a new one is instant.
    pub window: f32,
}

impl Chain {
    /// Submenus and side lists: warm a little longer than the hover grace.
    pub const SUBMENU: Self = Self { window: 0.35 };

    /// A chain of a chosen warmth.
    pub const fn new(window: f32) -> Self {
        Self { window }
    }

    /// Whether a member arriving `since` seconds after the last one animates.
    ///
    /// `None` means nothing came before it: the first arrival always plays.
    pub fn animates(self, since: Option<f32>) -> bool {
        match since {
            None => true,
            Some(gap) => gap > self.window,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_member_of_a_chain_arrives_properly() {
        assert!(Chain::SUBMENU.animates(None), "nothing came before it");
    }

    #[test]
    fn an_immediate_handoff_is_instant() {
        let chain = Chain::SUBMENU;
        assert!(!chain.animates(Some(0.0)), "the same instant");
        assert!(!chain.animates(Some(0.016)), "one frame later");
        assert!(
            !chain.animates(Some(chain.window)),
            "still warm at the edge"
        );
    }

    #[test]
    fn a_gap_longer_than_the_window_lets_the_next_one_arrive() {
        let chain = Chain::SUBMENU;
        assert!(chain.animates(Some(chain.window + 0.01)), "it went cold");
        assert!(chain.animates(Some(2.0)), "the pointer left and came back");
    }

    #[test]
    fn a_chain_can_be_warmed_to_any_length() {
        assert!(Chain::new(0.0).animates(Some(0.001)), "no warmth at all");
        assert!(!Chain::new(1.0).animates(Some(0.9)), "a long warm chain");
    }
}
