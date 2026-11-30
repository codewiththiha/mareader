use std::sync::Arc;

use super::*;
use crate::decode::tests::wav;

fn feed(rate: u32) -> Feed {
    let fetch: Fetch = Arc::new(|path: &str| match path {
        "a.wav" => Some(wav(8000, 1, 16000)),
        "b.wav" => Some(wav(16000, 2, 16000)),
        _ => None,
    });
    Feed::new(fetch, rate, 2)
}

fn segment(path: &str, from: f64, until: Option<f64>, tag: u64) -> Segment {
    Segment {
        path: path.into(),
        from,
        until,
        tag,
    }
}

#[test]
fn a_segment_plays_from_its_start_to_its_end() {
    let mut f = feed(8000);
    f.play(vec![segment("a.wav", 0.5, Some(1.5), 7)]);
    let (samples, marks) = f.drain();
    // A second of 8 kHz, spread over two channels.
    assert_eq!(samples.len(), 16000);
    assert_eq!(marks[0], (7, 0.5));
    assert!(marks.iter().all(|m| m.0 == 7 && (0.5..1.5).contains(&m.1)));
}

#[test]
fn segments_follow_on_across_files_and_rates() {
    let mut f = feed(8000);
    let segments = vec![
        segment("a.wav", 0.0, Some(0.25), 1),
        segment("b.wav", 0.5, None, 2),
    ];
    f.play(segments);
    let (samples, marks) = f.drain();
    // b is 16 kHz: its last half second comes down to 4000 frames.
    let frames = samples.len() / 2;
    assert!((5990..=6010).contains(&frames), "{frames}");
    let first_b = marks.iter().find(|m| m.0 == 2).unwrap();
    assert!((first_b.1 - 0.5).abs() < 1e-6, "{first_b:?}");
}

#[test]
fn touching_segments_read_on_without_a_seek() {
    let mut f = feed(8000);
    let segments = vec![
        segment("a.wav", 0.0, Some(0.5), 1),
        segment("a.wav", 0.5, Some(1.0), 2),
    ];
    f.play(segments);
    let (samples, marks) = f.drain();
    assert_eq!(samples.len() / 2, 8000);
    let tags: Vec<u64> = marks.iter().map(|m| m.0).collect();
    assert!(tags.contains(&1) && tags.contains(&2), "{tags:?}");
}

#[test]
fn a_missing_file_is_a_fault_and_the_rest_play() {
    let mut f = feed(8000);
    f.play(vec![
        segment("gone.mp3", 0.0, None, 1),
        segment("a.wav", 1.5, None, 2),
    ]);
    let (samples, _) = f.drain();
    assert_eq!(samples.len() / 2, 4000);
    assert_eq!(f.fault, Some(Fault::Unreadable("gone.mp3".into())));
}

#[test]
fn faster_speech_takes_less_time_and_keeps_its_place() {
    let mut f = feed(8000);
    f.set_speed(2.0, None);
    f.play(vec![segment("a.wav", 0.0, None, 3)]);
    let (samples, marks) = f.drain();
    let frames = samples.len() / 2;
    assert!((7800..=8200).contains(&frames), "{frames}");
    let last = marks.last().unwrap().1;
    assert!(last > 1.8 && last <= 2.0, "{last}");
}

#[test]
fn non_finite_speed_keeps_playback_time_finite() {
    let mut f = feed(8000);
    f.set_speed(f32::NAN, None);
    assert_eq!(f.speed, 1.0);
    f.play(vec![segment("a.wav", 0.0, None, 3)]);
    let (_, marks) = f.drain();
    assert!(marks.iter().all(|(_, time)| time.is_finite()));
}

#[test]
fn queued_segments_play_after_the_rest() {
    let made: Fetch = Arc::new(|path: &str| {
        let samples: Arc<[i16]> = Arc::from(vec![100i16; 2400]);
        (path == "made").then_some(Clip::Pcm {
            samples,
            rate: 24_000,
        })
    });
    let mut f = Feed::new(made, 48_000, 2);
    f.play(vec![segment("made", 0.0, None, 1)]);
    f.queue(vec![segment("made", 0.0, None, 2)]);
    let (samples, marks) = f.drain();
    assert!(f.fault.is_none());
    // Two tenths of a second, doubled in rate, two channels each.
    assert!(
        (samples.len() as i64 - 4 * 4800).abs() < 64,
        "{}",
        samples.len()
    );
    assert_eq!(marks.first().map(|m| m.0), Some(1));
    assert_eq!(marks.last().map(|m| m.0), Some(2));
    assert!(f.ended());
}

#[test]
fn the_ring_reports_what_is_heard() {
    let mut f = feed(8000);
    f.play(vec![segment("a.wav", 1.0, None, 9)]);
    let mut ring = Ring::default();
    f.fill(&mut ring, 4000);
    let mut out = vec![0.0; 2 * 800];
    ring.take(&mut out);
    let (tag, time) = ring.now().unwrap();
    assert_eq!(tag, 9);
    assert!((time - 1.1).abs() < 1e-6, "{time}");
    assert!(!ring.done());
}

#[test]
fn muted_sound_is_silent_but_keeps_its_time() {
    let mut f = feed(8000);
    f.play(vec![segment("a.wav", 1.0, None, 9)]);
    let mut shared = crate::Shared {
        muted: true,
        ..Default::default()
    };
    f.fill(&mut shared.ring, 4000);
    let mut out = vec![1.0; 2 * 800];
    shared.take(&mut out);
    assert!(out.iter().all(|s| *s == 0.0));
    let (_, time) = shared.ring.now().unwrap();
    assert!((time - 1.1).abs() < 1e-6, "{time}");
}
