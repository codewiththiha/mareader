use super::*;

#[test]
fn small_ui_text_reads_on_every_ground_in_every_look() {
    for base in BaseMode::ALL {
        for (hue, strength) in [(0, 0), (30, 35), (40, 100), (120, 60), (220, 100)] {
            let a = Appearance {
                base,
                tint_hue: hue,
                tint_strength: strength,
                ..Appearance::default()
            };
            let t = a.ui_tokens();
            for ground in [t.paper, t.surface, t.accent_soft] {
                for (name, ink) in [("muted", t.muted), ("accent", t.accent)] {
                    let c = ink.contrast(ground);
                    assert!(
                        c >= MIN_CONTRAST,
                        "{base:?} {hue}/{strength} {name}: {c:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn readable_ink_stays_put() {
    let dark = base_tokens(BaseMode::Dark);
    assert_eq!(
        readable(dark, &[]).muted,
        dark.muted,
        "dark muted already reads"
    );
}

#[test]
fn a_stronger_tint_never_whitens_light_paper() {
    let mut last = 0.0;
    for strength in [10, 20, 35, 50, 100] {
        let a = Appearance {
            tint_hue: 4,
            tint_strength: strength,
            ..Appearance::default()
        };
        let c = a.ui_tokens().paper.to_oklch().c;
        assert!(
            c > 0.005 && c >= last - 1e-3,
            "strength {strength}: chroma {c}"
        );
        last = c;
    }
}

#[test]
fn untinted_tokens_are_the_css_values() {
    let a = Appearance::default();
    let base = base_tokens(BaseMode::Light);
    assert_eq!(a.ui_tokens(), readable(base, &[a.ui_marks().selected]));
    assert_eq!(
        (a.ui_tokens().paper, a.ui_tokens().line),
        (base.paper, base.line)
    );
    assert!(a.ui_tokens().muted.luminance() < base.muted.luminance());
    assert_eq!(base_tokens(BaseMode::Dark).accent.to_hex(), "#60a5fa");
    assert_eq!(base_tokens(BaseMode::Dim).paper.to_hex(), "#1a1c1f");
}

#[test]
fn a_tint_keeps_lightness_and_moves_hue() {
    let a = Appearance {
        tint_hue: 104,
        tint_strength: 50,
        ..Default::default()
    };
    let before = base_tokens(BaseMode::Light).accent_soft.to_oklch();
    let after = a.ui_tokens().accent_soft.to_oklch();
    assert!((before.l - after.l).abs() < 0.02, "{before:?} → {after:?}");
    assert!((before.h - after.h).abs() > 20.0, "{before:?} → {after:?}");
}

#[test]
fn sepia_stays_in_its_own_hue() {
    let sepia = Appearance {
        tint_hue: 34,
        tint_strength: 23,
        ..Default::default()
    };
    let target = ui_hue_oklch(34.0);
    let t = sepia.ui_tokens();
    for token in [t.paper, t.surface, t.line, t.accent, t.accent_soft] {
        let Oklch { c, h, .. } = token.to_oklch();
        let off = (h - target + 180.0).rem_euclid(360.0) - 180.0;
        let hex = token.to_hex();
        assert!(c > 0.008, "{hex} lost its tint");
        assert!(off.abs() < 12.0, "{hex} is {h:.0}°, sepia is {target:.0}°");
    }
}

#[test]
fn every_step_of_strength_deepens_the_book_paper() {
    for base in [BaseMode::Light, BaseMode::Dark, BaseMode::Dim] {
        for hue in [14, 34, 104, 160, 200, 240, 290] {
            let chroma = |strength| {
                let a = Appearance {
                    base,
                    tint_hue: hue,
                    tint_strength: strength,
                    ..Appearance::default()
                };
                a.text_palette().paper.to_oklch().c
            };
            let mut last = chroma(0);
            for strength in [10, 20, 30, 40, 50] {
                let c = chroma(strength);
                let at = format!("{base:?} hue {hue} at {strength}");
                assert!(c > last + 0.003, "{at}: {c:.4} after {last:.4}");
                last = c;
            }
            assert!(last > 0.03, "{base:?} hue {hue} tops out at {last:.4}");
        }
    }
}

#[test]
fn black_stays_black_and_its_tint_goes_to_the_ink() {
    let black = Rgb(0, 0, 0);
    let mut last = -1.0;
    for strength in [0, 10, 25, 50] {
        let a = Appearance {
            base: BaseMode::Black,
            tint_hue: 34,
            tint_strength: strength,
            ..Appearance::default()
        };
        let (ui, book) = (a.ui_tokens(), a.text_palette());
        assert_eq!((ui.paper, ui.surface, book.paper), (black, black, black));
        let ink = book.ink.to_oklch();
        assert!((ink.l - 0.86).abs() < 0.02, "{strength}: ink {ink:?}");
        assert!(ink.c > last + 0.005 || strength == 0, "{strength}: {ink:?}");
        last = ink.c;
    }
}

#[test]
fn chrome_stays_off_the_book_page_and_lines_off_the_chrome() {
    let l = |c: Rgb| c.to_oklch().l;
    for base in [BaseMode::Light, BaseMode::Dark, BaseMode::Dim] {
        for (hue, strength) in [(0, 0), (30, 35), (34, 50), (104, 50), (160, 40), (220, 50)] {
            let a = Appearance {
                base,
                tint_hue: hue,
                tint_strength: strength,
                ..Appearance::default()
            };
            let (ui, book) = (a.ui_tokens(), a.text_palette());
            let at = format!("{base:?} {hue}/{strength}");
            let page = (l(ui.surface) - l(book.paper)).abs();
            assert!(page >= SURFACE_GAP - 0.006, "{at}: surface {page:.3}");
            let line = (l(ui.line) - l(ui.surface)).abs();
            assert!(line >= LINE_GAP - 0.006, "{at}: line {line:.3}");
        }
    }
}

#[test]
fn a_light_pick_stands_out_and_hover_stays_quieter() {
    for hue in (0..360).step_by(6) {
        for strength in [0, 5, 10, 18, 25, 35, 50, 100] {
            let a = Appearance {
                tint_hue: hue,
                tint_strength: strength,
                ..Appearance::default()
            };
            let (t, m) = (a.ui_tokens(), a.ui_marks());
            let at = format!("{hue}/{strength}");
            for g in [t.surface, m.card, t.paper] {
                let d = m.selected.distance(g);
                assert!(d >= PICK_GAP - 0.002, "{at}: pick {d:.3} off a ground");
            }
            let d = m.selected.distance(m.hover);
            assert!(d >= PICK_HOVER_GAP - 0.002, "{at}: pick {d:.3} off hover");
            let l = |c: Rgb| c.to_oklch().l;
            assert!(l(t.line) < l(t.surface), "{at}: line over the chrome");
            assert!(l(m.hover) < l(t.surface), "{at}: hover over the chrome");
            let (soft, pick) = (t.accent_soft.to_oklch(), m.selected.to_oklch());
            let off = (pick.h - soft.h + 180.0).rem_euclid(360.0) - 180.0;
            assert!(soft.c < 0.01 || off.abs() < 15.0, "{at}: pick left its hue");
            for ink in [t.ink, t.accent] {
                let c = ink.contrast(m.selected);
                assert!(c >= MIN_CONTRAST, "{at}: {c:.2} on the pick");
            }
        }
    }
}

#[test]
fn srgb_red_maps_near_oklch_29() {
    assert!((ui_hue_oklch(0.0) - 29.2).abs() < 1.0);
    assert!((ui_hue_oklch(360.0) - ui_hue_oklch(0.0)).abs() < 1e-9);
}

#[test]
fn book_pages_keep_mareader_s_paper_and_ink_lightness() {
    for (base, paper, ink) in [
        (BaseMode::Light, 0.98, 0.15),
        (BaseMode::Dark, 0.24, 0.92),
        (BaseMode::Dim, 0.22, 0.12),
    ] {
        for strength in [0, 40, 100] {
            let a = Appearance {
                base,
                tint_hue: 200,
                tint_strength: strength,
                ..Appearance::default()
            };
            let p = a.text_palette();
            let (pl, il) = (p.paper.to_oklch().l, p.ink.to_oklch().l);
            let room = (paper - MAX_DARKEN - 0.02)..(paper + 0.02);
            assert!(room.contains(&pl), "{base:?} {strength}: paper {pl}");
            assert!((il - ink).abs() < 0.02, "{base:?} {strength}: ink {il}");
            let chroma = p.paper.to_oklch().c;
            assert_eq!(
                strength == 0,
                chroma < 0.005,
                "{base:?} {strength}: {chroma}"
            );
        }
    }
}
