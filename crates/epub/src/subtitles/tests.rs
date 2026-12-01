use super::*;

fn track(language: Option<&str>, default: bool) -> Track {
    Track {
        path: "/t.vtt".to_owned(),
        language: language.map(str::to_owned),
        label: None,
        default,
    }
}

#[test]
fn webvtt_cues_lose_their_tags_and_keep_their_speaker() {
    let vtt = "\u{feff}WEBVTT\n\nNOTE a note\n\nSTYLE\n::cue { color: red }\n\n\
                   one\n00:01.000 --> 00:04.500 align:start\n<v Ann>Hello &amp; <i>welcome</i></v>\n\
                   to the sea\n\n01:02:03.250 --> 01:02:05.000\n<c.loud>Waves</c> &#x263A;\n";
    let got = cues(vtt.as_bytes());
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0].text, "Ann: Hello & welcome to the sea");
    assert_eq!((got[0].start, got[0].end), (1.0, 4.5));
    assert_eq!(got[1].text, "Waves \u{263a}");
    assert_eq!(got[1].start, 3723.25);
}

#[test]
fn subrip_cues_read_with_comma_times() {
    let srt = "1\r\n00:00:02,500 --> 00:00:05,000\r\nFirst line\r\nsecond\r\n\r\n\
                   2\r\n00:00:06,000 --> 00:00:07,000\r\n<b>Bold</b>\r\n";
    let got = cues(srt.as_bytes());
    let texts: Vec<_> = got.iter().map(|c| (c.start, c.text.as_str())).collect();
    assert_eq!(texts, [(2.5, "First line second"), (6.0, "Bold")]);
}

#[test]
fn ttml_paragraphs_read_with_their_times() {
    let xml = r#"<?xml version="1.0"?><tt xmlns="http://www.w3.org/ns/ttml"><body><div>
            <p begin="00:00:01.000" end="00:00:02.000">A <span>quiet</span><br/>sea</p>
            <p begin="3s" dur="1.5s">Tom &amp; Jerry</p>
            <p begin="00:00:10:15" end="00:00:11:00">Frames</p></div></body></tt>"#;
    let got = cues(xml.as_bytes());
    let texts: Vec<_> = got
        .iter()
        .map(|c| (c.start, c.end, c.text.as_str()))
        .collect();
    assert_eq!(
        texts,
        [
            (1.0, 2.0, "A quiet sea"),
            (3.0, 4.5, "Tom & Jerry"),
            (10.5, 11.0, "Frames")
        ]
    );
}

#[test]
fn rolling_repeats_and_broken_blocks_are_dropped() {
    let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000\nSame\n\n00:02.000 --> 00:03.000\nSame\n\n\
                   garbage --> nonsense\nLost\n\n00:05.000 --> 00:06.000\n\n";
    let got = cues(vtt.as_bytes());
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(cues(b"").is_empty() && cues(&[0xff, 0xfe, 0x00]).is_empty());
}

#[test]
fn the_wanted_language_wins_then_the_default_then_the_first() {
    let tracks = [
        track(Some("en"), false),
        track(Some("fr-CA"), true),
        track(Some("my"), false),
    ];
    let want = |tags: &[&str]| -> Vec<String> { tags.iter().map(|t| t.to_string()).collect() };
    assert_eq!(pick(&tracks, &want(&["my"])), Some(2));
    assert_eq!(pick(&tracks, &want(&["fr"])), Some(1));
    assert_eq!(pick(&tracks, &want(&["en_GB", "my"])), Some(0));
    assert_eq!(pick(&tracks, &want(&["de"])), Some(1));
    assert_eq!(pick(&tracks[..1], &want(&["de"])), Some(0));
    assert_eq!(pick(&[], &want(&["de"])), None);
}

#[test]
fn tracks_are_named_by_label_then_language() {
    let name = |t: &str| (t == "fr").then_some("French");
    let mut t = track(Some("fr-CA"), false);
    assert_eq!(track_name(&t, 0, name), "French");
    t.label = Some("Québécois".to_owned());
    assert_eq!(track_name(&t, 0, name), "Québécois");
    assert_eq!(track_name(&track(Some("xx"), false), 0, name), "xx");
    assert_eq!(track_name(&track(None, false), 2, name), "Track 3");
    assert_eq!(stamp(65.9), "1:05");
    assert_eq!(stamp(3725.0), "1:02:05");
}

#[test]
fn formats_are_told_by_their_contents() {
    assert_eq!(Format::of(b"WEBVTT\n").extension(), "vtt");
    assert_eq!(Format::of(b"  <tt xmlns=''/>").extension(), "ttml");
    assert_eq!(
        Format::of(b"1\n00:00:01,000 --> 00:00:02,000").extension(),
        "srt"
    );
}
