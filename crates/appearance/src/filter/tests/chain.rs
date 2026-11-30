use super::*;

#[test]
fn plain_light_has_no_filter() {
    assert!(Appearance::default().page_filter().is_empty());
}

#[test]
fn the_chain_never_exceeds_the_shader_slots() {
    for base in BaseMode::ALL {
        let a = Appearance {
            base,
            tint_strength: 100,
            ..Default::default()
        };
        assert!(a.page_filter().len() <= MAX_FILTER_OPS);
    }
}

#[test]
fn black_turns_paper_pitch_black_and_text_white() {
    let a = Appearance {
        base: BaseMode::Black,
        ..Default::default()
    };
    let tone = a.page_tone();
    assert_eq!(tone.paper, [0.0; 3]);
    for paper in [[1.0; 3], [0.93, 0.92, 0.88]] {
        assert_eq!(tone.apply(paper), [0.0; 3], "{paper:?}");
    }
    assert!(
        close(tone.apply([0.0; 3]), [1.0; 3]),
        "black text turns white"
    );
    let [r, g, b] = tone.apply([0.8, 0.1, 0.1]);
    assert!(r > g + 0.2 && r > b + 0.2, "red stays red: {r} {g} {b}");
}

#[test]
fn folding_the_chain_changes_no_colour() {
    let colours = [
        [0.0; 3],
        [1.0; 3],
        [0.5; 3],
        [0.8, 0.1, 0.1],
        [0.1, 0.6, 0.9],
    ];
    for base in BaseMode::ALL {
        for tint_strength in [0, 25, 100] {
            let a = Appearance {
                base,
                tint_strength,
                tint_hue: 200,
                ..Default::default()
            };
            let (tone, ops) = (a.page_tone(), a.page_filter());
            for c in colours {
                let want = a.page_blend().apply(tone.paper, apply_filter(&ops, c));
                let got = tone.apply(c);
                assert!(close(got, want), "{base:?} {tint_strength} {c:?}");
            }
        }
    }
    let count = |base| {
        let a = Appearance {
            base,
            ..Default::default()
        };
        a.page_tone().count
    };
    assert_eq!(count(BaseMode::Dim), 1, "three range-keeping steps fold");
    assert_eq!(count(BaseMode::Black), 2);
}

#[test]
fn dark_turns_white_paper_near_black() {
    let a = Appearance {
        base: BaseMode::Dark,
        ..Default::default()
    };
    let out = apply_filter(&a.page_filter(), [1.0, 1.0, 1.0]);
    assert!(out.iter().all(|c| *c < 0.1), "{out:?}");
}

#[test]
fn identity_amounts_are_identity_and_sepia_caps() {
    let c = [0.2, 0.5, 0.9];
    for op in [
        FilterOp::Invert(0.0),
        FilterOp::HueRotate(0.0),
        FilterOp::Saturate(1.0),
        FilterOp::Sepia(0.0),
    ] {
        assert!(close(op.matrix().apply(c), c), "{op:?}");
    }
    let a = Appearance {
        tint_strength: 100,
        ..Default::default()
    };
    assert!(a.page_filter().contains(&FilterOp::Sepia(0.55)));
}

#[test]
fn book_colours_keep_their_hue_in_every_theme() {
    let red = [0.8, 0.1, 0.1];
    for base in BaseMode::ALL {
        let tone = Appearance {
            base,
            ..Default::default()
        }
        .text_tone();
        let Some(ink) = tone.ink else {
            continue;
        };
        assert!(
            close(tone.apply([0.4; 3]), mix(ink, tone.paper, 0.4)),
            "{base:?}"
        );
        let [r, g, b] = tone.apply(red);
        assert!(r > g + 0.1 && (g - b).abs() < 0.05, "{base:?}");
        let l = luma([r, g, b]);
        assert!(
            (l - luma(ink)).abs() < (l - luma(tone.paper)).abs(),
            "{base:?}"
        );
    }
    let spread = |base| {
        let [r, g, _] = Appearance {
            base,
            ..Default::default()
        }
        .text_tone()
        .apply(red);
        r - g
    };
    assert!(spread(BaseMode::Dim) < spread(BaseMode::Light) / 2.0);
}

#[test]
fn blank_pages_untinted_backdrops_and_blends_match_formulas() {
    let tone = Appearance::default().page_tone();
    assert!(close(tone.blank(), tone.paper));
    assert_eq!(PageTone::NONE.apply([0.2; 3]), [0.2; 3]);
    let back = PageTone::NONE.backdrop([0.5, 0.6, 0.7]);
    assert_eq!(back.paper, [0.5, 0.6, 0.7]);
    assert_eq!(back.apply([1.0; 3]), [0.5, 0.6, 0.7]);
    assert_eq!(back.pattern, Pattern::NONE);
    let (b, s) = ([0.5, 0.2, 1.0], [0.5, 1.0, 0.0]);
    assert!(close(Blend::Multiply.apply(b, s), [0.25, 0.2, 0.0]));
    assert!(close(Blend::Screen.apply(b, s), [0.75, 1.0, 1.0]));
    assert!(close(Blend::SoftLight.apply(b, [0.5; 3]), b));
}
