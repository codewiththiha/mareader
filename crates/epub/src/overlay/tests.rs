use super::*;

fn phrase(block: usize, path: &str, (begin, end): (f64, f64), skips: Skips) -> Phrase {
    Phrase {
        start: Anchor { block, offset: 0 },
        end: Anchor {
            block: block + 1,
            offset: 0,
        },
        audio: Spoken {
            path: path.into(),
            begin,
            end: Some(end),
        },
        skips,
        escape: None,
    }
}

fn told() -> Narration {
    let note = Skips {
        notes: true,
        ..Skips::default()
    };
    let plain = Skips::default();
    let mut phrases = vec![
        phrase(0, "a", (0.0, 1.0), plain),
        phrase(1, "a", (1.0, 2.0), plain),
        phrase(2, "a", (2.0, 2.5), note),
        phrase(3, "a", (2.5, 3.0), plain),
        phrase(4, "a", (3.0, 4.0), plain),
        phrase(5, "b", (4.0, 5.0), plain),
    ];
    phrases[3].escape = Some(1);
    phrases[4].escape = Some(1);
    Narration {
        phrases,
        ..Narration::default()
    }
}

#[test]
fn touching_clips_read_as_one_run_and_skips_split_them() {
    let n = told();
    let all = n.runs(0, Skips::default());
    let spans: Vec<(&str, f64, Option<f64>)> = (all.iter())
        .map(|r| (r.path.as_str(), r.from, r.until))
        .collect();
    assert_eq!(spans, [("a", 0.0, Some(4.0)), ("b", 4.0, Some(5.0))]);
    assert_eq!(all[0].phrases, [0, 1, 2, 3, 4]);
    let skip = Skips {
        notes: true,
        ..Skips::default()
    };
    let runs = n.runs(1, skip);
    let phrases: Vec<&[usize]> = runs.iter().map(|r| r.phrases.as_slice()).collect();
    assert_eq!(phrases, [&[1][..], &[3, 4], &[5]]);
    assert_eq!(n.phrase_at(&all[0], 2.7), Some(3));
    assert_eq!(n.phrase_at(&all[0], 0.0), Some(0));
    assert_eq!(n.phrase_at(&all[0], 1.0), Some(1));
}

#[test]
fn stepping_skips_what_is_left_out_and_escapes_leave_the_table() {
    let n = told();
    let skip = Skips {
        notes: true,
        ..Skips::default()
    };
    assert_eq!(n.next(1, skip), Some(3));
    assert_eq!(n.next(1, Skips::default()), Some(2));
    assert_eq!(n.previous(3, skip), Some(1));
    assert_eq!(n.next(5, skip), None);
    assert_eq!(n.escape(3, skip), Some(5));
    assert_eq!(n.escape(1, skip), None);
    let at = |block, offset| Anchor { block, offset };
    assert_eq!(n.from_anchor(at(2, 3), skip), Some(3));
    assert_eq!(n.from_anchor(at(0, 0), skip), Some(0));
    assert_eq!(n.from_anchor(at(9, 0), skip), None);
}

#[test]
fn clock_values_read_in_every_form() {
    assert_eq!(clock("0:00:24.500"), Some(24.5));
    assert_eq!(clock("1:02:03"), Some(3723.0));
    assert_eq!(clock("02:30.25"), Some(150.25));
    assert_eq!(clock("3.2s"), Some(3.2));
    assert_eq!(clock("1.5min"), Some(90.0));
    assert_eq!(clock("250ms"), Some(0.25));
    assert_eq!(clock("2h"), Some(7200.0));
    assert_eq!(clock(" 12 "), Some(12.0));
    for bad in ["", "x", "-1s", "1:2:3:4", "1e3", "NaNs", "inf"] {
        assert_eq!(clock(bad), None, "{bad}");
    }
}

#[test]
fn pars_name_their_text_and_audio_from_the_overlay_file() {
    let smil = r#"<smil xmlns="http://www.w3.org/ns/SMIL" xmlns:epub="http://www.idpf.org/2007/ops" version="3.0">
            <body><seq epub:textref="c1.xhtml" epub:type="chapter">
              <par id="p1"><text src="../text/c1.xhtml#s1"/>
                <audio src="../audio/a.mp3" clipBegin="0:00:01.000" clipEnd="0:00:02.500"/></par>
              <par><audio src="../audio/a.mp3" clipBegin="2.5s"/><text src="../text/c1.xhtml#xpointer(id('s2'))"/></par>
              <par><text src="../text/c1.xhtml"/></par>
              <par><audio src="../audio/a.mp3"/></par>
            </seq></body></smil>"#;
    let mut escapes = 0;
    let pars = read(smil.as_bytes(), "/OPS/smil/c1.smil", &mut escapes);
    assert_eq!(pars.len(), 3, "{pars:?}");
    assert_eq!(pars[0].file, "/OPS/text/c1.xhtml");
    assert_eq!(pars[0].id.as_deref(), Some("s1"));
    let a = pars[0].audio.as_ref().unwrap();
    assert_eq!(
        (a.path.as_str(), a.begin, a.end),
        ("/OPS/audio/a.mp3", 1.0, Some(2.5))
    );
    assert_eq!(pars[1].id.as_deref(), Some("s2"));
    assert_eq!(pars[1].audio.as_ref().unwrap().end, None);
    assert_eq!(
        (pars[2].id.as_deref(), pars[2].audio.is_none()),
        (None, true)
    );
}

#[test]
fn notes_and_page_numbers_can_be_skipped_and_tables_left() {
    let smil = r#"<smil><body>
            <par epub:type="pagebreak"><text src="c.xhtml#pg1"/><audio src="a.mp3"/></par>
            <seq epub:type="footnote"><par><text src="c.xhtml#n1"/><audio src="a.mp3"/></par></seq>
            <seq epub:type="table"><seq epub:type="table-row">
              <par><text src="c.xhtml#r1"/><audio src="a.mp3"/></par></seq>
              <par><text src="c.xhtml#r2"/><audio src="a.mp3"/></par></seq>
            <seq epub:type="list"><par><text src="c.xhtml#l1"/><audio src="a.mp3"/></par></seq>
            <par><text src="c.xhtml#after"/><audio src="a.mp3"/></par>
        </body></smil>"#;
    let mut escapes = 0;
    let pars = read(smil.as_bytes(), "/c.smil", &mut escapes);
    let skips: Vec<Skips> = pars.iter().map(|p| p.skips).collect();
    assert!(skips[0].page_numbers && !skips[0].notes);
    assert!(skips[1].notes);
    assert!(!skips[2].any() && !skips[5].any());
    let escape: Vec<Option<u32>> = pars.iter().map(|p| p.escape).collect();
    assert_eq!(escape, [None, None, Some(1), Some(1), Some(2), None]);
    assert_eq!(escapes, 2);
}
