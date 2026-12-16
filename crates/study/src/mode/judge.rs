//! Recall-judgment requests and scripted verdicts.
//!
//! The engine polls cancellable [`Judge`] jobs; [`Practice`] supplies test
//! and shot behavior.

use super::cards::Once;
use super::sense::{About, SenseJob};
use super::{Practice, Verdict};
use crate::class::Pos;
use crate::pending::Pending;
use crate::{Failure, Why};

/// An answer already judged in this recall, kept so a retry can read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriorAttempt {
    pub answer: String,
    pub verdict: Verdict,
    pub feedback: String,
}

/// One answer to judge: the word, its sentence, and what came before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub form: String,
    pub lemma: String,
    pub sentence: String,
    pub answer: String,
    /// The part of speech the recall worked out, when it knows one.
    pub pos: Option<Pos>,
    /// The sense the word has here, named from the word and its sentence
    /// alone before the answer was read. The judge grades against it and never
    /// re-decides it; none when no pass named one.
    pub sense: Option<String>,
    /// Earlier tries in this recall, oldest first; empty on the first.
    pub prior: Vec<PriorAttempt>,
}

/// What the judge made of an answer, and why, in a sentence or two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    pub verdict: Verdict,
    pub feedback: String,
    /// The meaning the judge read the word as in this sentence, when it said
    /// one: the card the reader is shown is written for this sense.
    pub sense: Option<String>,
}

pub type Judgement = Result<Judged, Failure>;

/// Judges recalls off the UI thread.
pub trait Judge: Send + Sync {
    /// Who judges, as the popover names them while it waits.
    fn by(&self) -> String;

    /// Starts on `attempt`; dropping the job cancels it.
    fn judge(&self, attempt: Attempt) -> Box<JudgeJob>;

    /// Starts on the sense the word has in `about`, read from the word and
    /// the sentence alone; none when this judge names no senses.
    ///
    /// The card and the grade both come from it, never from an answer.
    fn sense(&self, _about: About) -> Option<Box<SenseJob>> {
        None
    }
}

/// An answer being judged.
pub type JudgeJob = dyn Pending<Judged>;

/// The scripted verdict: "right" in the answer is correct, "close" is close.
pub fn practice_verdict(answer: &str) -> Verdict {
    let answer = answer.to_lowercase();
    if answer.contains("right") {
        Verdict::Correct
    } else if answer.contains("close") {
        Verdict::Close
    } else {
        Verdict::Wrong
    }
}

impl Judge for Practice {
    fn by(&self) -> String {
        "Sample answers".to_owned()
    }

    /// The sense a scripted judge names: [`Practice::Naming`] never finishes,
    /// so a test can watch its line in the corner and stop it.
    fn sense(&self, _about: About) -> Option<Box<SenseJob>> {
        match self {
            Self::Naming => {
                let never: Once<Result<String, Failure>> = Once(None);
                Some(Box::new(never))
            }
            _ => None,
        }
    }

    fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
        let verdict = practice_verdict(&attempt.answer);
        let word = &attempt.lemma;
        let feedback = match verdict {
            Verdict::Correct => format!("Yes, that is what “{word}” means here."),
            Verdict::Close => format!("Close, but say what “{word}” means more exactly."),
            Verdict::Wrong => format!("That doesn’t fit “{word}” in this sentence."),
        };
        let judged = match self {
            Self::Ready | Self::Bare => Some(Ok(Judged {
                verdict,
                feedback,
                sense: None,
            })),
            Self::Silent | Self::Naming => None,
            Self::Failing => Some(Err(Failure::detailed(Why::Offline, "scripted failure"))),
            Self::Keyless => Some(Err(Failure::detailed(Why::NoKey, "scripted failure"))),
            Self::Slow => Some(Ok(Judged {
                verdict,
                feedback,
                sense: None,
            })),
        };
        match self {
            Self::Slow => Box::new(super::cards::After::of(judged)),
            _ => Box::new(Once(judged)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt(answer: &str) -> Attempt {
        Attempt {
            form: "brisk".to_owned(),
            lemma: "brisk".to_owned(),
            sentence: "A brisk walk.".to_owned(),
            answer: answer.to_owned(),
            pos: None,
            sense: None,
            prior: Vec::new(),
        }
    }

    #[test]
    fn practice_judges_by_its_script_once() {
        assert_eq!(practice_verdict("Right: quick"), Verdict::Correct);
        assert_eq!(practice_verdict("close to fast"), Verdict::Close);
        assert_eq!(practice_verdict("slow"), Verdict::Wrong);
        let mut job = Practice::Ready.judge(attempt("right"));
        let judged = job.take().and_then(Result::ok).map(|j| j.verdict);
        assert_eq!(judged, Some(Verdict::Correct));
        assert!(job.take().is_none(), "a judgement comes once");
        assert!(Practice::Silent.judge(attempt("right")).take().is_none());
        let failed = Practice::Failing.judge(attempt("right")).take();
        assert!(matches!(failed, Some(Err(f)) if f.why == Why::Offline));
    }
}
