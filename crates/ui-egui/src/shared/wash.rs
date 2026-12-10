//! The paper wash under something that needs focus: the theme's own ground.
//!
//! A scrim pushes a surface forward by killing the page under it; a wash lifts
//! the ground to the theme's paper, so what stands on it reads as lit.

use egui::{Color32, CornerRadius, Rect, Ui};

use crate::theme::Tokens;

/// How much of the paper the ground shows: a whisper of the page, no words.
pub const DEEP: f32 = 0.95;

/// Lays the wash over `rect`, in the theme's paper at `depth`.
///
/// `depth` is how much of the paper stands: 1 leaves nothing of the page.
pub fn paint(ui: &Ui, rect: Rect, depth: f32) {
    let t = Tokens::get(ui.ctx());
    let ground = colour(&t, depth);
    ui.painter().rect_filled(rect, CornerRadius::ZERO, ground);
}

/// The wash's colour alone, for a caller painting it in a shape of its own.
///
/// A depth that is not a number stands the paper up whole: a caller's bad
/// arithmetic must not blink the ground away under what needs focusing.
pub fn colour(t: &Tokens, depth: f32) -> Color32 {
    let depth = match depth.is_finite() {
        true => depth.clamp(0.0, 1.0),
        false => DEEP,
    };
    t.paper.gamma_multiply(depth)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        Tokens::new(&Default::default())
    }

    #[test]
    fn a_full_wash_is_the_paper_itself() {
        let t = tokens();
        let ground = colour(&t, 1.0);
        assert_eq!(
            (ground.r(), ground.g(), ground.b()),
            (t.paper.r(), t.paper.g(), t.paper.b())
        );
        assert_eq!(ground.a(), 255, "nothing of the page left");
    }

    #[test]
    fn a_shallow_wash_leaves_more_of_the_page() {
        let t = tokens();
        let (shallow, deep) = (colour(&t, 0.5), colour(&t, DEEP));
        assert!(shallow.a() < deep.a(), "less paper, more page");
        assert_eq!(colour(&t, 0.0).a(), 0, "a wash of nothing is no wash");
    }

    #[test]
    fn a_depth_past_the_ends_is_held_to_them() {
        let t = tokens();
        assert_eq!(colour(&t, 2.0).a(), 255);
        assert_eq!(colour(&t, -1.0).a(), 0);
    }

    #[test]
    fn a_depth_that_is_not_a_number_stands_the_paper_up_whole() {
        let t = tokens();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(colour(&t, bad).a(), colour(&t, DEEP).a(), "{bad}");
        }
    }
}
