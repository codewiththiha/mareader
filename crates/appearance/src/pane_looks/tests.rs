use super::*;
use crate::{BaseMode, NoiseMode};

const SPLIT: Routing = Routing {
    themes: true,
    textures: false,
    shared_base: false,
    split: true,
};

fn gap(a: u16, b: u16) -> u16 {
    let d = a.abs_diff(b) % 360;
    d.min(360 - d)
}

fn fixed(r: f64) -> impl FnMut() -> f64 {
    move || r
}

fn split(r: Routing, global: &mut Appearance) -> PaneLooks<u8> {
    let mut looks = PaneLooks::default();
    let one = Routing { split: false, ..r };
    looks.reconcile((one, one), (&[1], 1), global, &mut fixed(0.5));
    looks.reconcile((one, r), (&[1, 2], 2), global, &mut fixed(0.5));
    looks
}

#[test]
fn any_hue_when_nothing_is_taken() {
    assert_eq!(distinct_hue(&[], 0.0), 0);
    assert_eq!(distinct_hue(&[], 0.5), 180);
    assert!(distinct_hue(&[], 1.0) < 360);
}

#[test]
fn a_new_hue_lands_well_away_from_every_taken_one() {
    for r in [0.0, 0.3, 0.7, 1.0] {
        let h = distinct_hue(&[10], r);
        assert!(gap(h, 10) >= 90, "{h} too near 10");
        let taken = [0, 120, 240];
        let h = distinct_hue(&taken, r);
        assert!(taken.iter().all(|t| gap(h, *t) >= 30), "{h} near {taken:?}");
    }
}

#[test]
fn a_new_texture_is_painted_and_unlike_the_taken() {
    let taken = [TextureMode::None, TextureMode::Grid, TextureMode::Paper];
    for r in [0.0, 0.5, 1.0] {
        let t = distinct_texture(&taken, r);
        assert!(!taken.contains(&t), "{t:?} repeats");
    }
    let all = TextureMode::ALL;
    assert_ne!(distinct_texture(&all, 1.0), TextureMode::None);
}

#[test]
fn a_split_born_with_themes_on_colours_the_new_pane_only() {
    let mut global = Appearance::default();
    let looks = split(SPLIT, &mut global);
    assert_eq!(
        looks.shown(1, &global, SPLIT),
        global,
        "the elder keeps the look"
    );
    let two = looks.shown(2, &global, SPLIT);
    assert_eq!(two.tint_strength, PANE_TINT_STRENGTH);
    assert_eq!(two.base, global.base);
}

#[test]
fn grain_and_unowned_families_are_the_window_s() {
    let r = Routing {
        themes: false,
        textures: true,
        ..SPLIT
    };
    let mut global = Appearance::default();
    let mut looks = split(r, &mut global);
    let two = looks.shown(2, &global, r);
    assert_ne!(two.texture, TextureMode::None, "a pattern of its own");
    let mut after = two;
    after.base = BaseMode::Dark;
    after.texture_scale = 200;
    after.noise = NoiseMode::Static;
    looks.edit(2, &mut global, r, after);
    assert_eq!(global.base, BaseMode::Dark, "colour is the window's here");
    assert_eq!(global.noise, NoiseMode::Static, "grain is always shared");
    assert_eq!(global.texture_scale, 100, "the texture stayed the pane's");
    assert_eq!(looks.shown(1, &global, r).noise, NoiseMode::Static);
    assert_eq!(looks.shown(2, &global, r).texture_scale, 200);
}

#[test]
fn a_shared_base_switch_moves_every_pane() {
    let r = Routing {
        shared_base: true,
        ..SPLIT
    };
    let mut global = Appearance::default();
    let mut looks = split(r, &mut global);
    let mut after = looks.shown(2, &global, r);
    after.base = BaseMode::Dim;
    after.tint_hue = 300;
    looks.edit(2, &mut global, r, after);
    assert_eq!(looks.shown(1, &global, r).base, BaseMode::Dim);
    assert_eq!(looks.shown(2, &global, r).tint_hue, 300);
    assert_ne!(global.tint_hue, 300, "the hue stayed the pane's");
}

#[test]
fn closing_to_one_pane_promotes_the_survivor_s_look() {
    let mut global = Appearance::default();
    let mut looks = split(SPLIT, &mut global);
    let two = looks.shown(2, &global, SPLIT);
    let one = Routing {
        split: false,
        ..SPLIT
    };
    looks.reconcile((SPLIT, one), (&[2], 2), &mut global, &mut fixed(0.5));
    assert_eq!(global, two);
    assert_eq!(looks.shown(2, &global, one), two);
}

#[test]
fn the_window_wears_the_first_pane_s_look_as_it_changes() {
    let mut global = Appearance::default();
    let mut looks = split(SPLIT, &mut global);
    assert_eq!(looks.crowned(), Some(1), "the pane split from");
    let mut dark = looks.shown(1, &global, SPLIT);
    dark.base = BaseMode::Dark;
    looks.edit(1, &mut global, SPLIT, dark);
    assert_eq!(global.base, BaseMode::Dark, "the interface follows it");
    let mut light = looks.shown(2, &global, SPLIT);
    light.base = BaseMode::Light;
    looks.edit(2, &mut global, SPLIT, light);
    assert_eq!(global.base, BaseMode::Dark, "not another pane");
    let mut dim = global;
    dim.base = BaseMode::Dim;
    looks.edit_window(&mut global, SPLIT, dim);
    assert_eq!(looks.shown(1, &global, SPLIT).base, BaseMode::Dim);
    assert_eq!(looks.shown(2, &global, SPLIT).base, BaseMode::Light);
}

#[test]
fn closing_the_crowned_pane_crowns_the_eldest_left() {
    let mut global = Appearance::default();
    let mut looks = split(SPLIT, &mut global);
    let all = [1, 2, 3];
    looks.reconcile((SPLIT, SPLIT), (&all, 3), &mut global, &mut fixed(0.5));
    let two = looks.shown(2, &global, SPLIT);
    looks.reconcile((SPLIT, SPLIT), (&[2, 3], 3), &mut global, &mut fixed(0.5));
    assert_eq!(looks.crowned(), Some(2));
    assert_eq!(global, two, "the window wears the heir's look");
    assert_eq!(looks.shown(2, &global, SPLIT), two);
    assert_ne!(looks.shown(3, &global, SPLIT), two, "the other keeps its");
}

#[test]
fn enabling_in_a_split_crowns_the_front_pane() {
    let off = Routing {
        themes: false,
        ..SPLIT
    };
    let mut global = Appearance::default();
    let mut looks = PaneLooks::default();
    let placed = [1, 2, 3];
    looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(0.5));
    looks.reconcile((off, SPLIT), (&placed, 2), &mut global, &mut fixed(0.5));
    assert_eq!(looks.crowned(), Some(2));
    assert_eq!(global, Appearance::default(), "its look was the window's");
}

#[test]
fn turning_themes_off_shows_the_window_s_look_again() {
    let mut global = Appearance::default();
    let mut looks = split(SPLIT, &mut global);
    let off = Routing {
        themes: false,
        ..SPLIT
    };
    looks.reconcile((SPLIT, off), (&[1, 2], 2), &mut global, &mut fixed(0.5));
    assert_eq!(looks.shown(2, &global, off), global);
    assert_eq!(global, Appearance::default(), "nothing promoted");
}

#[test]
fn enabling_in_a_split_keeps_the_front_pane_and_spreads_the_rest() {
    let off = Routing {
        themes: false,
        ..SPLIT
    };
    let mut global = Appearance {
        tint_strength: 50,
        tint_hue: 30,
        ..Appearance::default()
    };
    let mut looks = PaneLooks::default();
    let placed = [1, 2, 3];
    looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(0.5));
    looks.reconcile((off, SPLIT), (&placed, 2), &mut global, &mut fixed(0.5));
    assert_eq!(looks.shown(2, &global, SPLIT), global);
    let (one, three) = (
        looks.shown(1, &global, SPLIT),
        looks.shown(3, &global, SPLIT),
    );
    assert_eq!(one.tint_strength, 50, "a tinted window keeps its strength");
    for h in [one.tint_hue, three.tint_hue] {
        assert!(gap(h, 30) >= 30, "{h} near the window's 30");
    }
    assert!(gap(one.tint_hue, three.tint_hue) >= 30);
}

#[test]
fn enabling_textures_paints_every_pane_unlike_the_others() {
    let r = Routing {
        themes: false,
        textures: true,
        ..SPLIT
    };
    let off = Routing {
        textures: false,
        ..r
    };
    let placed = [1, 2, 3];
    for (window, r0) in [(TextureMode::None, 0.0), (TextureMode::Grid, 0.9)] {
        let mut global = Appearance {
            texture: window,
            ..Appearance::default()
        };
        let mut looks = PaneLooks::default();
        looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(r0));
        looks.reconcile((off, r), (&placed, 2), &mut global, &mut fixed(r0));
        let shown = placed.map(|k| looks.shown(k, &global, r).texture);
        assert!(!shown.contains(&TextureMode::None), "{window:?}: {shown:?}");
        let mut unique = shown.to_vec();
        unique.sort_by_key(|m| *m as u8);
        unique.dedup();
        assert_eq!(unique.len(), 3, "{window:?}: {shown:?}");
        if window != TextureMode::None {
            assert_eq!(shown.get(1), Some(&window), "the front pane keeps its");
        }
    }
}

#[test]
fn a_pane_split_later_gets_a_colour_of_its_own() {
    let mut global = Appearance::default();
    let mut looks = split(SPLIT, &mut global);
    looks.reconcile(
        (SPLIT, SPLIT),
        (&[1, 2, 3], 3),
        &mut global,
        &mut fixed(0.5),
    );
    let hues: Vec<u16> = [2, 3]
        .map(|k| looks.shown(k, &global, SPLIT).tint_hue)
        .into();
    assert!(
        hues.windows(2)
            .all(|w| matches!(*w, [a, b] if gap(a, b) >= 30))
    );
    looks.reconcile((SPLIT, SPLIT), (&[1, 3], 3), &mut global, &mut fixed(0.5));
    assert_eq!(
        looks.shown(2, &global, SPLIT),
        global,
        "a closed pane is forgotten"
    );
}
