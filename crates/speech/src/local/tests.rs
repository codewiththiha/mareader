use super::*;

const RATE: u32 = 24_000;

#[derive(Default)]
struct Fake {
    fail: bool,
    loaded: bool,
    gate: Option<std::sync::mpsc::Receiver<()>>,
}

impl Synth for Fake {
    fn cold(&self, _: &str) -> bool {
        !self.loaded
    }

    fn load(&mut self, _: &str) -> Result<(), String> {
        self.loaded = !self.fail;
        match self.fail {
            true => Err("no model here".into()),
            false => Ok(()),
        }
    }

    fn unload(&mut self) {
        self.loaded = false;
    }

    fn loaded(&self) -> bool {
        self.loaded
    }

    fn render(&mut self, line: &Line<'_>, out: &mut Out<'_>) -> Result<(), String> {
        let text = line.text;
        let begins = |&(i, c): &(usize, char)| {
            let after = text
                .get(..i)
                .is_none_or(|b| b.is_empty() || b.ends_with(' '));
            !c.is_whitespace() && after
        };
        let starts: Vec<usize> = text.char_indices().filter(begins).map(|(i, _)| i).collect();
        let words = starts.len();
        let level = line.knobs.first().copied().unwrap_or(0.5);
        for (i, &byte) in starts.iter().enumerate() {
            if let Some(gate) = &self.gate {
                let _ = gate.recv();
            }
            let mark = [Mark { at: 0, byte }];
            if !out(&[level; 2_400], RATE, i + 1 == words, &mark) {
                break;
            }
        }
        Ok(())
    }
}

const KNOBS: &[Knob] = &[Knob {
    id: "level",
    name: "Level",
    about: "How loud each word is",
    range: (0.0, 1.0),
}];

fn setup(name: &str) -> Setup {
    Setup {
        name: name.into(),
        voices: vec![Voice {
            id: "one".into(),
            name: "One".into(),
            language: "en-US".into(),
        }],
        speeds: 0.5..=2.0,
        knobs: KNOBS,
    }
}

fn engine_with(fake: Fake) -> Engine {
    let wake: Waker = Arc::new(|| {});
    match Engine::open(fake, setup("Fake"), Studio::default(), wake) {
        Ok(e) => e,
        Err(e) => panic!("{e}"),
    }
}

fn engine() -> Engine {
    engine_with(Fake::default())
}

fn pcm(samples: usize) -> Pcm {
    Pcm::new(&vec![1i16; samples], RATE)
}

fn settle(e: &mut Engine, until: impl Fn(&Engine) -> bool) -> Vec<Event> {
    let mut heard = Vec::new();
    for _ in 0..1000 {
        heard.extend(e.events());
        if until(e) {
            return heard;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never settled; heard {heard:?}");
}

#[test]
fn a_sentence_is_queued_piece_by_piece_and_kept_whole() {
    let mut e = engine();
    assert_eq!(e.say(1, "One two three."), Ok(()));
    let key = e.key("One two three.");
    settle(&mut e, |e| e.making.is_none() && e.studio.takes().has(&key));
    assert_eq!(e.line.len(), 3, "a piece a word");
    assert!(e.line.back().is_some_and(|p| p.last));
    let kept = e.studio.takes().get(&e.key("One two three."));
    assert_eq!(kept.map(|p| (p.len(), p.rate)), Some((7_200, RATE)));
}

#[test]
fn a_changed_knob_is_a_different_sentence_and_out_of_range_is_held() {
    let mut e = engine();
    let before = e.key("Hello.");
    assert_eq!(before.knobs, [1f32.to_bits()], "unset is 1");
    e.set_knobs(&BTreeMap::from([("level".to_owned(), 0.25)]));
    assert_ne!(e.key("Hello."), before);
    assert_eq!(e.key("Hello.").knobs, [0.25f32.to_bits()]);
    e.set_knobs(&BTreeMap::from([("level".to_owned(), 7.0)]));
    assert_eq!(e.key("Hello.").knobs, [1f32.to_bits()]);
    e.set_tone(Tone {
        rate: 9.0,
        ..Tone::default()
    });
    assert_eq!(e.speed, 2.0, "held to the model's speeds");
}

#[test]
fn a_sentence_said_before_is_queued_at_once() {
    let mut e = engine();
    let key = e.key("Hello.");
    e.studio.takes().put(key, pcm(2400));
    assert_eq!(e.say(1, "Hello."), Ok(()));
    assert!(e.making.is_none(), "nothing to make");
    assert_eq!(e.line.len(), 1);
    assert!(
        e.line
            .front()
            .is_some_and(|p| p.last && (p.seconds - 0.1).abs() < 1e-9)
    );
}

#[test]
fn the_next_sentence_waits_behind_and_is_taken_when_said() {
    let mut e = engine();
    for text in ["One.", "Two."] {
        let key = e.key(text);
        e.studio.takes().put(key, pcm(2400));
    }
    assert_eq!(e.say(1, "One."), Ok(()));
    e.prepare(&["Two.", "Three."]);
    e.queue_next();
    assert_eq!(e.line.len(), 2, "two waits behind one");
    e.pop();
    assert_eq!(e.events, [Event::Started(1), Event::Finished(1)]);
    let two = e.key("Two.");
    assert!(e.adopt(2, &two));
    assert_eq!(e.ahead, ["Three."]);
    assert!(e.line.front().is_some_and(|p| p.owner == Owner::Said(2)));
}

#[test]
fn an_async_synthesis_failure_is_reported_without_a_false_completion() {
    let mut e = engine_with(Fake {
        fail: true,
        ..Fake::default()
    });
    assert_eq!(e.say(4, "Not made yet."), Ok(()));
    assert!(e.making.is_some());
    let heard = settle(&mut e, |e| e.making.is_none());
    assert_eq!(heard, [Event::Failed(4, "no model here".into())]);
    assert_eq!(e.say(5, "Next."), Ok(()));
    let heard = settle(&mut e, |e| e.making.is_none());
    assert_eq!(heard, [Event::Failed(5, "no model here".into())]);
}

#[test]
fn a_sentence_said_while_made_ahead_plays_what_is_made_at_once() {
    let (go, gate) = std::sync::mpsc::channel();
    let mut e = engine_with(Fake {
        gate: Some(gate),
        ..Fake::default()
    });
    let text = "One two three four five six seven eight.";
    e.prepare(&[text]);
    for _ in 0..2 {
        let _ = go.send(());
    }
    let early = |e: &Engine| lock(&e.desk.plan).early.as_ref().map_or(0, |p| p.1.len());
    settle(&mut e, |e| early(e) == 2);
    assert_eq!(e.say(7, text), Ok(()));
    assert!(e.making.is_some(), "not made whole yet");
    let mine = |e: &Engine| e.line.iter().filter(|p| p.owner == Owner::Said(7)).count();
    let queued = |e: &Engine| {
        let said = e.line.iter().filter(|p| p.owner == Owner::Said(7));
        said.map(|p| p.seconds).sum::<f64>()
    };
    assert!(
        (queued(&e) - 0.2).abs() < 1e-6,
        "what is made plays at once"
    );
    let _ = go.send(());
    settle(&mut e, |e| queued(e) > 0.25);
    assert!(!e.studio.takes().has(&e.key(text)), "queued before made");
    drop(go);
    settle(&mut e, |e| e.making.is_none());
    assert!((queued(&e) - 0.8).abs() < 1e-6, "each word once");
    assert_eq!(mine(&e), 8, "two made early, then one by one");
    let lasts = e
        .line
        .iter()
        .filter(|p| p.last && p.owner == Owner::Said(7));
    assert_eq!(lasts.count(), 1);
    settle(&mut e, |e| e.studio.takes().has(&e.key(text)));
}

#[test]
fn a_sentence_made_ahead_in_full_but_not_kept_yet_is_queued_whole() {
    let mut e = engine();
    let text = "Two words.";
    let key = e.key(text);
    let piece = |last| (pcm(2400), last);
    e.plan(|p| p.early = Some((key, vec![piece(false), piece(true)])));
    assert_eq!(e.say(8, text), Ok(()));
    assert!(e.making.is_none(), "nothing left to make");
    assert!(lock(&e.desk.plan).now.is_none());
    assert_eq!(e.line.iter().filter(|p| p.last).count(), 1);
    assert_eq!(e.line.len(), 2);
}

#[test]
fn each_word_is_heard_where_its_piece_says() {
    let mut e = engine();
    assert_eq!(e.say(9, "One two three."), Ok(()));
    settle(&mut e, |e| e.making.is_none());
    let words: Vec<(f64, Vec<(f64, usize)>)> =
        e.line.iter().map(|p| (p.from, p.words.clone())).collect();
    let tenths: Vec<i64> = words.iter().map(|w| (w.0 * 10.0).round() as i64).collect();
    assert_eq!(tenths, [0, 1, 2], "each a tenth on");
    let bytes: Vec<Vec<(f64, usize)>> = words.into_iter().map(|w| w.1).collect();
    assert_eq!(bytes, [vec![(0.0, 0)], vec![(0.0, 4)], vec![(0.0, 8)]]);
    let key = e.key("One two three.");
    let kept = e.studio.takes().get(&key).map(|p| p.marks.to_vec());
    let at: Option<Vec<(usize, usize)>> = kept.map(|m| m.iter().map(|m| (m.at, m.byte)).collect());
    assert_eq!(
        at,
        Some(vec![(0, 0), (2400, 4), (4800, 8)]),
        "kept whole too"
    );
}

#[test]
fn the_word_heard_is_the_last_begun_or_the_one_before() {
    let part = |owner, words| Part {
        tag: 1,
        owner,
        last: false,
        seconds: 1.0,
        from: 2.0,
        words,
    };
    let said = part(Owner::Said(3), vec![(0.2, 10), (0.6, 15)]);
    let at = |time, before| hear(&said, time, before).and_then(|h| h.word);
    assert_eq!(at(0.7, None), Some(15));
    assert_eq!(at(0.3, None), Some(10));
    assert_eq!(
        at(0.1, None),
        Some(10),
        "nothing begun yet: the first is next"
    );
    let before = Heard {
        id: 3,
        seconds: 1.9,
        word: Some(4),
    };
    assert_eq!(at(0.1, Some(before)), Some(4), "begun in the piece before");
    let other = Heard { id: 2, ..before };
    assert_eq!(
        at(0.1, Some(other)),
        Some(10),
        "another sentence's isn't kept"
    );
    let bare = part(Owner::Said(3), vec![]);
    let unmarked = hear(&bare, 0.1, None).map(|h| h.word);
    assert_eq!(unmarked, Some(None), "no marks: the reader guesses");
    assert_eq!(hear(&said, 0.5, None).map(|h| h.seconds), Some(2.5));
    assert!(hear(&part(Owner::Next(e_key()), vec![]), 0.1, None).is_none());
}

fn e_key() -> Key {
    engine().key("Next.")
}

#[test]
fn nothing_to_say_still_ends_the_sentence() {
    let mut e = engine();
    assert_eq!(e.say(6, "   "), Ok(()));
    let heard = settle(&mut e, |e| e.making.is_none());
    assert_eq!(heard, [Event::Started(6), Event::Finished(6)]);
}

pub(crate) fn live(e: Engine, what: &str) {
    let english = (
        "Hello there, this is the first sentence, read aloud.",
        "And this is the one after it.",
    );
    let e = live_saying(e, what, english);
    catch_up(e, what);
}

fn catch_up(mut e: Engine, what: &str) {
    let long = "When the evening came, the travellers, tired from the long \
            road, stopped at a small inn beside the river, where the keeper, an \
            old man with a kind face, gave them bread, cheese and warm soup, and \
            told them stories of the hills until the fire burned low.";
    let asked = Instant::now();
    e.prepare(&[long]);
    std::thread::sleep(Duration::from_millis(300));
    let said = Instant::now();
    assert_eq!(e.say(3, long), Ok(()));
    let mut heard = None;
    while e.making.is_some() && said.elapsed() < Duration::from_secs(600) {
        assert!(e.events().is_empty(), "nothing plays without a device");
        let queued = e.line.iter().any(|p| p.owner == Owner::Said(3));
        heard = heard.or(queued.then(|| said.elapsed()));
        std::thread::sleep(Duration::from_millis(10));
    }
    let (whole, made) = (said.elapsed(), asked.elapsed());
    let heard = heard.unwrap_or(whole);
    println!(
        "{what}: said 0.3 s into making ahead; first sound ready {heard:?} \
             after, whole {whole:?} after (made in {made:?})"
    );
}

pub(crate) fn time_load(mut synth: impl Synth, voice: &str, what: &str) {
    let start = std::time::Instant::now();
    assert_eq!(synth.load(voice), Ok(()));
    println!("{what}: loaded from nothing in {:?}", start.elapsed());
}

pub(crate) fn live_saying(mut e: Engine, what: &str, (first, next): (&str, &str)) -> Engine {
    let start = std::time::Instant::now();
    assert_eq!(e.say(1, first), Ok(()));
    e.prepare(&[next]);
    let (said, ahead) = (e.key(first), e.key(next));
    let mut heard = None;
    while start.elapsed() < Duration::from_secs(600) {
        assert!(e.events().is_empty(), "nothing plays without a device");
        heard = heard.or((!e.line.is_empty()).then(|| start.elapsed()));
        if e.making.is_none() && e.studio.takes().has(&ahead) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let made = start.elapsed();
    assert!(e.events().is_empty());
    assert!(e.making.is_none() && e.studio.takes().has(&ahead));
    let speech = [&said, &ahead].map(|k| e.studio.takes().get(k).map_or(0.0, |p| p.seconds()));
    assert!(speech.iter().all(|s| *s > 1.0), "{speech:?}");
    assert!(e.line.back().is_some_and(|p| p.owner == Owner::Next(ahead)));
    assert!(
        !e.studio.usage().models.is_empty(),
        "the model shows as loaded"
    );
    println!("{what}: first sound ready after {heard:?}; {speech:?} s of speech made in {made:?}");
    e
}

#[test]
fn joins_inside_a_sentence_keep_only_the_pause_owed() {
    let rate = RATE as usize;
    let keep = rate / 50;
    let piece = || [vec![0.0; rate], vec![0.5; 100], vec![0.0; rate]].concat();
    let mut head = piece();
    trim_join(&mut head, RATE, false, Some(0.1));
    assert_eq!(head.len(), rate + 100 + keep + rate / 10);
    let mut tail = piece();
    trim_join(&mut tail, RATE, true, None);
    assert_eq!(tail.len(), keep + 100 + rate);
    let mut quiet = vec![0.0; 10];
    trim_join(&mut quiet, RATE, true, Some(0.0));
    assert!(quiet.len() <= 10);
    trim_join(&mut Vec::new(), RATE, true, Some(5.0));
}

#[test]
fn samples_are_clamped_into_sixteen_bits() {
    assert_eq!(sample(0.0), 0);
    assert_eq!(sample(1.5), i16::MAX);
    assert_eq!(sample(-1.5), -i16::MAX);
}
