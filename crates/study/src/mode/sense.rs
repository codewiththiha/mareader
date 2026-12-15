//! The sense a word carries in its sentence, named before any answer.
//!
//! The pass reads the word and the sentence only: a sense shaped by the
//! reader's answer would grade that answer against itself.

use crate::class::Pos;
use crate::pending::Pending;
use crate::{Failure, Why};

/// One word as the sense pass reads it: no answer, no tries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    /// The word as the book prints it.
    pub form: String,
    /// The dictionary form the word is kept under.
    pub lemma: String,
    /// The sentence it was read in.
    pub sentence: String,
    /// The class the recall worked out, when it knows one.
    pub pos: Option<Pos>,
}

/// A sense being named: the gloss, or why none was named.
pub type SenseJob = dyn Pending<String>;

/// A sense job that ends at once, naming `sense` or failing, for tests.
pub fn ready(sense: Option<String>) -> Box<SenseJob> {
    let done = match sense {
        Some(sense) => Ok(sense),
        None => Err(Failure::detailed(Why::Offline, "no sense pass")),
    };
    Box::new(super::cards::Once(Some(done)))
}
