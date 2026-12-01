use super::*;
mod chain;

pub(super) fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.004)
}

#[test]
fn the_ink_dial_lightens_ink_toward_the_paper_in_every_mode() {
    for base in BaseMode::ALL {
        for tint_strength in [0, 100] {
            let tone = Appearance {
                base,
                tint_strength,
                ..Default::default()
            }
            .page_tone();
            let half = tone.inked(0.5);
            assert_eq!(tone.inked(1.0), tone);
            assert!(close(half.blank(), tone.blank()), "{base:?}");
            for c in [[0.0; 3], [0.33, 0.33, 0.33], [0.1, 0.6, 0.3]] {
                let mixed = c.map(|v| 0.5 + 0.5 * v);
                assert!(close(half.apply(c), tone.apply(mixed)), "{base:?} {c:?}");
            }
            assert!(close(tone.inked(0.0).apply([0.0; 3]), tone.blank()));
        }
    }
    assert_eq!(PageTone::NONE.inked(0.5), PageTone::NONE);
}

#[test]
fn the_tint_runs_after_the_inversion() {
    let a = Appearance {
        base: BaseMode::Dark,
        tint_hue: 200,
        tint_strength: 60,
        ..Default::default()
    };
    let ops = a.page_filter();
    assert_eq!(ops.first(), Some(&FilterOp::Invert(0.92)));
    assert!(matches!(ops.last(), Some(FilterOp::HueRotate(_))));
}

#[test]
fn a_tone_runs_the_chain_then_blends_over_the_paper() {
    for base in BaseMode::ALL {
        let a = Appearance {
            base,
            tint_strength: 40,
            ..Default::default()
        };
        let tone = a.page_tone();
        assert!(tone.count <= a.page_filter().len());
        let ink = [0.1, 0.3, 0.2];
        let want = a
            .page_blend()
            .apply(tone.paper, apply_filter(&a.page_filter(), ink));
        assert!(close(tone.apply(ink), want), "{base:?}");
    }
}

#[test]
fn a_backdrop_over_white_is_its_paper_themed() {
    let cream = [0.98, 0.95, 0.88];
    for base in BaseMode::ALL {
        let a = Appearance {
            base,
            ..Appearance::default()
        };
        let tone = a.page_tone();
        let back = tone.backdrop(cream);
        let (want, got) = (tone.apply(cream), back.apply([1.0; 3]));
        for (w, g) in want.iter().zip(got) {
            assert!((w - g).abs() < 1e-5, "{base:?}: {want:?} vs {got:?}");
        }
        assert_eq!(back.pattern, tone.pattern);
    }
}

#[test]
fn a_book_maps_black_to_its_ink_and_white_to_its_paper() {
    for base in BaseMode::ALL {
        let a = Appearance {
            base,
            tint_strength: 60,
            ..Appearance::default()
        };
        let p = a.text_palette();
        let tone = a.text_tone();
        assert!(close(tone.apply([0.0; 3]), p.ink.to_unit()), "{base:?}");
        assert!(close(tone.apply([1.0; 3]), p.paper.to_unit()), "{base:?}");
        assert!(close(tone.blank(), p.paper.to_unit()), "{base:?}");
        let half = tone.inked(0.5).apply([0.0; 3]);
        let mid = mix(p.ink.to_unit(), p.paper.to_unit(), 0.5);
        assert!(close(half, mid), "{base:?}");
        assert!(close(tone.inked(0.0).apply([0.0; 3]), p.paper.to_unit()));
        let pictures = a.page_tone().for_pictures(&tone);
        assert_eq!(pictures.ink, None);
        assert_eq!(pictures.paper, tone.paper);
        assert_eq!(pictures.count, a.page_tone().count);
    }
}
