//! Study-card writing and recall judgment through the AI dispatcher.
//!
//! Deck requests respect model capacity; queued recall jobs take priority,
//! and dropping either job releases its queue place.

use std::sync::Arc;

use mareader_settings::TaskId;
use mareader_study::mode::{
    About, Attempt, CardJob, CardWriter, Judge, JudgeJob, Judged, PER_REQUEST, PER_REQUEST_MAX,
    SenseJob, Wanted, Written,
};

use super::Assist;
use crate::backend::Backend;
use crate::dispatch::{Dispatcher, Followed};
use crate::retry;
use crate::running::{Running, Say};
use crate::study_judge::StudyJudge;
use crate::study_mode::StudyCards;
use crate::study_sense::StudySense;

impl Assist {
    /// The writer of study mode's cards, on the cards' model.
    pub fn cards(&self) -> Arc<dyn CardWriter> {
        Arc::new(AiCards(self.jobs_on.clone(), None))
    }

    /// The judge of Reactive mode's recalls, on the judge's model; it names a
    /// word's sense too, on that model and no other.
    pub fn judge(&self) -> Arc<dyn Judge> {
        Arc::new(AiCards(self.jobs_on.clone(), None))
    }
}

/// Study's models, as both the card writer and the judge; each job reads
/// the settings followed when it starts.
struct AiCards(Dispatcher, Option<Arc<Followed>>);

impl AiCards {
    fn now(&self) -> Arc<Followed> {
        self.1.clone().unwrap_or_else(|| self.0.followed())
    }
}

impl CardWriter for AiCards {
    fn snapshot(&self) -> Option<Arc<dyn CardWriter>> {
        Some(Arc::new(Self(self.0.clone(), Some(self.now()))))
    }

    fn compatible_snapshot(&self) -> Option<Arc<dyn CardWriter>> {
        let now = self.now();
        let next = self.0.compatible(&now, TaskId::StudyCards)?;
        Some(Arc::new(Self(self.0.clone(), Some(next))))
    }

    fn by(&self) -> String {
        self.now().by(TaskId::StudyCards)
    }

    fn id(&self) -> String {
        let now = self.now();
        let language = now.ai.study_language().unwrap_or("English");
        format!("{}|{language}", now.by(TaskId::StudyCards))
    }

    fn per_request(&self) -> usize {
        let route = self.now().route(TaskId::StudyCards);
        let set = route
            .first()
            .map_or(PER_REQUEST, |s| s.preset.cards_per_request);
        usize::from(set.clamp(1, PER_REQUEST_MAX))
    }

    fn write(&self, words: Vec<Wanted>) -> Box<CardJob> {
        let now = self.now();
        let one = words.len() == 1;
        let (words, language) = (Arc::new(words), now.ai.study_language());
        let tag = now.ai.tasks.study.language.clone();
        // Each card comes as it is written, so a waiting deck fills.
        let step = move |backend: Arc<dyn Backend>, retry, say: Say<_, _>| {
            let words = Arc::clone(&words);
            async move {
                let task = StudyCards {
                    words: &words,
                    language,
                };
                retry::attempt(backend.as_ref(), &task, &|b| say.partial(b), retry).await
            }
        };
        let id = TaskId::StudyCards;
        let (mut who, route) = (now.asker(id), now.route(id));
        who.one = one;
        let job: Running<Vec<Option<Written>>> = self.0.dispatch().ask_in(who, route, tag, step);
        Box::new(job)
    }

    fn language(&self) -> Option<&'static str> {
        let now = self.now();
        Some(now.ai.study_language().unwrap_or("English"))
    }
}

impl Judge for AiCards {
    fn by(&self) -> String {
        self.0.followed().by(TaskId::StudyJudge)
    }

    fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
        let now = self.now();
        // Feedback falls back to a language the model speaks.
        let now = self.0.compatible(&now, TaskId::StudyJudge).unwrap_or(now);
        let (attempt, language) = (Arc::new(attempt), now.ai.study_language());
        let tag = now.ai.tasks.study.language.clone();
        let step = move |backend: Arc<dyn Backend>, retry, _: Say<_, _>| {
            let attempt = Arc::clone(&attempt);
            async move {
                let task = StudyJudge {
                    attempt: &attempt,
                    language,
                };
                retry::attempt(backend.as_ref(), &task, &|_| {}, retry).await
            }
        };
        let id = TaskId::StudyJudge;
        let (who, route) = (now.asker(id), now.route(id));
        let job: Running<Judged> = self.0.dispatch().ask_in(who, route, tag, step);
        Box::new(job)
    }

    fn sense(&self, about: About) -> Option<Box<SenseJob>> {
        let now = self.now();
        let about = Arc::new(about);
        // A sense and a grade are written in English, whatever is studied.
        let tag = None;
        let step = move |backend: Arc<dyn Backend>, retry, _: Say<_, _>| {
            let about = Arc::clone(&about);
            async move {
                let task = StudySense { about: &about };
                retry::attempt(backend.as_ref(), &task, &|_| {}, retry).await
            }
        };
        let id = TaskId::StudyJudge;
        let (who, route) = (now.asker(id), now.route(id));
        let job: Running<String> = self.0.dispatch().ask_in(who, route, tag, step);
        Some(Box::new(job))
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod language_tests {
    use super::*;
    use crate::backend::{BoxFuture, Partial};
    use crate::dispatch::Seat;
    use crate::prompt::Prompt;
    use mareader_settings::{AiSettings, Provider};
    use mareader_study::Failure;
    use mareader_study::pending::Pending;
    use serde_json::{Value, json};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// An Apple backend that keeps what it was asked and answers in `reply`.
    struct Apple {
        seen: Mutex<Vec<String>>,
        reply: Value,
    }

    impl Backend for Apple {
        fn ask<'a>(
            &'a self,
            prompt: &'a Prompt,
            _: Partial<'a>,
        ) -> BoxFuture<'a, Result<Value, Failure>> {
            if let Ok(mut seen) = self.seen.lock() {
                seen.push(prompt.system.clone());
            }
            let reply = self.reply.clone();
            Box::pin(async move { Ok(reply) })
        }
    }

    /// The end of a job, waited for on this thread.
    fn done<O, P>(job: &mut dyn Pending<O, P>) -> Result<O, Failure> {
        let started = Instant::now();
        loop {
            if let Some(done) = job.take() {
                return done;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the job never finished"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Study set to Burmese, which Apple Intelligence does not speak.
    fn burmese(reply: Value) -> (Arc<Apple>, AiCards) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let jobs = Dispatcher::new(rt, Arc::new(|| {}));
        let mut ai = AiSettings::default();
        ai.presets.clear();
        let apple = ai.add_preset(Provider::Apple, "");
        ai.tasks.choose(TaskId::StudyCards, Some(apple));
        ai.tasks.study.language = Some("my".into());
        let backend = Arc::new(Apple {
            seen: Mutex::new(Vec::new()),
            reply,
        });
        jobs.follow(&ai, |p| Seat {
            preset: p.clone(),
            backend: backend.clone(),
        });
        jobs.apple_languages(Some(vec!["en-US".into()]));
        (backend, AiCards(jobs, None))
    }

    fn about() -> About {
        About {
            form: "string".to_owned(),
            lemma: "string".to_owned(),
            sentence: "Pass me the string.".to_owned(),
            pos: None,
        }
    }

    #[test]
    fn a_sense_is_asked_whatever_language_is_studied() {
        let (backend, cards) = burmese(json!({ "sense": "short for string" }));
        let mut job = cards.sense(about()).expect("a job");
        let said = done(job.as_mut()).expect("the sense is named");
        assert_eq!(said, "short for string");
        let seen = backend.seen.lock().expect("what was sent");
        assert_eq!(seen.len(), 1, "Apple did not turn the English sense away");
    }

    #[test]
    fn a_judge_writes_in_a_language_the_model_speaks() {
        let verdict = json!({
            "check": "It says what the word shortens.",
            "verdict": "correct",
            "feedback": "That is the sense here."
        });
        let (backend, cards) = burmese(verdict);
        let attempt = Attempt {
            form: "string".to_owned(),
            lemma: "string".to_owned(),
            sentence: "Pass me the string.".to_owned(),
            answer: "a short form of string".to_owned(),
            pos: None,
            sense: Some("short for string".to_owned()),
            prior: Vec::new(),
        };
        let mut job = cards.judge(attempt);
        let judged = done(job.as_mut()).expect("the answer is judged");
        assert_eq!(judged.verdict, mareader_study::mode::Verdict::Correct);
        let seen = backend.seen.lock().expect("what was sent");
        assert_eq!(seen.len(), 1, "Apple did not turn the request away");
        assert!(
            seen[0].contains("in English"),
            "the fallback language is the one it speaks: {}",
            seen[0]
        );
        assert!(!seen[0].contains("Burmese"), "{}", seen[0]);
    }
}
