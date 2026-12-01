//! Kitten as a local model: a build's weights, its voices, and the G2P.

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;

use mareader_g2p::{Dialect, G2p};
use mareader_kokoro::{Kokoro as Model, SAMPLE_RATE, Voice, kitten};
use mareader_vits::{Style, espeak_like};

use crate::local::{Line, Out, Synth, both, trim_join};
use crate::piper::pieces;
use crate::studio::Engine;
use crate::timing::{Words, offsets, place, shift, spell};

/// The speeds offered, as shares of each voice's own pace.
pub(crate) const SPEEDS: RangeInclusive<f32> = 0.5..=3.0;
/// The pause owed at a clause split, in seconds at normal speed.
const CLAUSE: f64 = 0.12;

/// Where a Kitten build is kept, and how it speaks.
#[derive(Clone)]
pub(crate) struct Source {
    /// Where the G2P's files are.
    pub folder: PathBuf,
    pub weights: PathBuf,
    pub voices: PathBuf,
    /// The model's name with its build's, as `Kitten (Nano)`.
    pub name: Arc<str>,
    /// Nano was tuned to be slowed a little, as its own settings say.
    pub nano: bool,
}

/// A build's weights and voices, held as one.
struct Build {
    model: Model,
    voices: HashMap<String, Voice>,
}

/// What a voice needs once loaded.
pub(crate) struct Loaded {
    build: Arc<Build>,
    g2p: Arc<G2p>,
    voice: String,
}

/// Kitten's build from `source`, speaking a voice at a time.
pub(crate) type Kitten = Engine<Source, Loaded>;

impl Kitten {
    fn load_fresh(&self, voice: &str) -> Result<Loaded, String> {
        let source = &self.source;
        let build = || {
            (self.studio).model(&source.name, || {
                let model = Model::from_onnx(&source.weights).map_err(|e| e.to_string())?;
                let voices = kitten::read_voices(&source.voices).map_err(|e| e.to_string())?;
                Ok(Build {
                    model,
                    voices: voices.into_iter().collect(),
                })
            })
        };
        let g2p = || {
            (self.studio).g2p(Dialect::American, || {
                G2p::load(&source.folder, Dialect::American).map_err(|e| e.to_string())
            })
        };
        let (build, g2p) = both(build, g2p)?;
        if !build.voices.contains_key(voice) {
            return Err(format!("{} has no voice {voice}", source.name));
        }
        Ok(Loaded {
            build,
            g2p,
            voice: voice.to_owned(),
        })
    }
}

impl Synth for Kitten {
    fn cold(&self, _voice: &str) -> bool {
        !self.studio.has_model(&self.source.name)
    }

    fn load(&mut self, voice: &str) -> Result<(), String> {
        if !self.loaded.as_ref().is_some_and(|l| l.voice == voice) {
            self.loaded = Some(self.load_fresh(voice)?);
        }
        Ok(())
    }

    fn unload(&mut self) {
        self.loaded = None;
    }

    fn loaded(&self) -> bool {
        self.loaded.is_some()
    }

    fn render(&mut self, line: &Line<'_>, out: &mut Out<'_>) -> Result<(), String> {
        let loaded = self.loaded.as_ref().ok_or("Kitten was let go")?;
        let voice = (loaded.build.voices.get(&loaded.voice)).ok_or("Kitten lost its voice")?;
        let speed =
            line.speed.clamp(*SPEEDS.start(), *SPEEDS.end()) * prior(&self.source, &loaded.voice);
        let tokens = loaded.g2p.spelt(line.text);
        let spelt = spell(
            line.text,
            tokens
                .iter()
                .map(|t| (&*t.text, &*t.phonemes, &*t.whitespace)),
        );
        let phonemes = espeak_like(&spelt.phonemes, Style::American);
        let words = Words::new(&phonemes, &spelt);
        let pieces = pieces(&phonemes, line.lead);
        let starts = offsets(&phonemes, &pieces);
        for ((i, piece), from) in pieces.iter().enumerate().zip(starts) {
            let here = words.within(from, from + piece.chars().count());
            let piece = closed(piece);
            let style = kitten::style(voice, &piece).map_err(|e| e.to_string())?;
            let ids = kitten::ids(&piece);
            let trace =
                (loaded.build.model.trace(&ids, &style, speed)).map_err(|e| e.to_string())?;
            let mut audio = trace.audio;
            let id_at = kitten::ids_at(&piece);
            let mut marks = place(&here, &id_at, &trace.durations, audio.len());
            trim(&mut audio);
            let last = i + 1 == pieces.len();
            let owed = CLAUSE / f64::from(line.speed);
            let cut = trim_join(&mut audio, SAMPLE_RATE, i > 0, (!last).then_some(owed));
            shift(&mut marks, cut, audio.len());
            if !out(&audio, SAMPLE_RATE, last, &marks) {
                break;
            }
        }
        Ok(())
    }
}

/// The pace a voice was tuned for in this build, as its settings give it.
fn prior(source: &Source, voice: &str) -> f32 {
    match (source.nano, voice) {
        (true, "expr-voice-4-m") => 0.9,
        (true, _) => 0.8,
        (false, _) => 1.0,
    }
}

/// A piece ending in a mark, as Kitten closes every run it is given.
fn closed(piece: &str) -> String {
    let marked = piece.ends_with(['.', ',', '!', '?', ';', ':', '…']);
    match marked {
        true => piece.to_owned(),
        false => format!("{piece},"),
    }
}

/// Cuts the tail Kitten leaves after each run; a short run keeps half.
fn trim(audio: &mut Vec<f32>) {
    let keep = audio
        .len()
        .saturating_sub(kitten::TRIM)
        .max(audio.len() / 2);
    audio.truncate(keep);
}

#[cfg(test)]
mod tests;
