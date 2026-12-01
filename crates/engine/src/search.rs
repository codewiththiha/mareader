//! Document search: each index builds on the first query, off the frame.

use std::sync::Arc;

use mareader_search::{Glyph, Hit, MAX_HITS, Needle, Page, hits};
use mareader_session::{DocId, Document, TextLayer};

use crate::session::Waker;

/// Documents whose indexes are kept; the least recently searched goes.
const KEEP: usize = 3;

/// What a document's search has found for the query it last asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The query these hits answer.
    pub query: String,
    pub case_sensitive: bool,
    /// In page order; shared with the pages that paint them.
    pub hits: Arc<Vec<Hit>>,
    /// More hits than `MAX_HITS` turned up; the rest aren't kept.
    pub more: bool,
    pub indexed: usize,
    pub pages: usize,
}

impl Found {
    /// Every page is in: what isn't found isn't there.
    pub fn done(&self) -> bool {
        self.indexed >= self.pages
    }
}

/// A page's text layer, made searchable.
pub fn page_of(layer: &TextLayer) -> Page {
    Page::new(layer.text.chars().iter().map(|c| Glyph {
        ch: c.ch,
        line: c.line,
        space_before: c.space_before,
    }))
}

/// The hits a pane shows, and which is current.
#[derive(Clone, Debug, PartialEq)]
pub struct Lit {
    pub hits: Arc<Vec<Hit>>,
    pub active: Option<usize>,
}

/// One document's search, keyed by the very document it reads.
struct Job {
    doc: DocId,
    /// The `Document` it was built from: a re-typeset book is another.
    key: usize,
    asked: String,
    case_sensitive: bool,
    asks: u64,
    found: Found,
    work: Work,
}

/// Every open document's search; the last few searched are kept.
#[derive(Default)]
pub struct Search {
    jobs: Vec<Job>,
    inline: bool,
}

impl Search {
    /// Builds and answers on this thread, as tests need.
    pub fn set_inline(&mut self, inline: bool) {
        self.inline = inline;
    }

    /// `document`'s hits for `query`, as far as it has read.
    pub fn found(&self, doc: DocId, document: &Arc<Document>) -> Option<&Found> {
        let key = Arc::as_ptr(document).addr();
        let job = self.jobs.iter().find(|j| j.doc == doc && j.key == key)?;
        Some(&job.found)
    }

    /// Asks `document` for `query`; the index starts on the first ask.
    pub fn ask(&mut self, wake: Waker, doc: DocId, document: &Arc<Document>, query: &str) {
        self.ask_case(wake, doc, document, query, false);
    }

    pub fn ask_case(
        &mut self,
        wake: Waker,
        doc: DocId,
        document: &Arc<Document>,
        query: &str,
        case_sensitive: bool,
    ) {
        let key = Arc::as_ptr(document).addr();
        let at = self.jobs.iter().position(|j| j.doc == doc && j.key == key);
        let mut job = match at {
            Some(i) => self.jobs.remove(i),
            None => Job {
                doc,
                key,
                asked: String::new(),
                case_sensitive: false,
                asks: 0,
                found: Found {
                    pages: document.page_count(),
                    ..Found::default()
                },
                work: Work::start(wake, document, self.inline),
            },
        };
        if job.asked != query || job.case_sensitive != case_sensitive || job.asks == 0 {
            job.asked = query.to_owned();
            job.case_sensitive = case_sensitive;
            job.asks += 1;
            job.work
                .ask(job.asks, query, case_sensitive, &mut job.found);
        }
        self.jobs.push(job);
        if self.jobs.len() > KEEP {
            self.jobs.remove(0);
        }
    }

    /// Drops searches of documents closed or set again, and their threads.
    pub(crate) fn forget_closed<'a>(&mut self, open: impl Fn(DocId) -> Option<&'a Arc<Document>>) {
        let live = |j: &Job| open(j.doc).is_some_and(|d| Arc::as_ptr(d).addr() == j.key);
        self.jobs.retain(live);
    }

    /// Searches kept, each holding its document's text; for meters.
    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Whether any search index is still catching up with its pages.
    pub fn busy(&self) -> bool {
        self.jobs.iter().any(|j| !j.found.done())
    }

    /// Takes in what the indexes found; true if anything changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        for job in &mut self.jobs {
            changed |= job.work.poll(job.asks, &mut job.found);
        }
        changed
    }
}

/// What the search thread is told: the latest query, numbered.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct Ask(u64, String, bool);

/// What it tells back.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
enum Told {
    /// The query's hits over the pages read so far, replacing any.
    Answer(u64, String, bool, Vec<Hit>, bool),
    /// Hits on pages read since, for the latest query.
    More(u64, Vec<Hit>, bool),
    Indexed(usize),
}

/// The pages read so far and the query they answer.
struct Index {
    document: Arc<Document>,
    pages: Vec<Page>,
    needle: Option<Needle>,
    kept: usize,
}

impl Index {
    fn new(document: Arc<Document>) -> Self {
        Self {
            pages: Vec::with_capacity(document.page_count()),
            document,
            needle: None,
            kept: 0,
        }
    }

    fn done(&self) -> bool {
        self.pages.len() >= self.document.page_count()
    }

    /// A new query over every page read; true if hits were cut.
    fn answer(&mut self, query: &str, case_sensitive: bool) -> (Vec<Hit>, bool) {
        self.needle = Needle::with_case(query, case_sensitive);
        self.kept = 0;
        let mut out = Vec::new();
        let mut more = false;
        for n in 0..self.pages.len() {
            let (found, cut) = self.hits_on(n);
            out.extend(found);
            more |= cut;
        }
        (out, more)
    }

    /// Reads the next page; its hits for the query asked.
    fn read_next(&mut self) -> (Vec<Hit>, bool) {
        let n = self.pages.len();
        // A page that can't be read has nothing to find.
        let page = self.document.text_layer(n).map(|l| page_of(&l));
        self.pages.push(page.unwrap_or_default());
        self.hits_on(n)
    }

    fn hits_on(&mut self, n: usize) -> (Vec<Hit>, bool) {
        let (Some(needle), Some(page)) = (&self.needle, self.pages.get(n)) else {
            return (Vec::new(), false);
        };
        let room = MAX_HITS.saturating_sub(self.kept);
        let mut found = hits(n, page, needle, room + 1);
        let cut = found.len() > room;
        found.truncate(room);
        self.kept += found.len();
        (found, cut)
    }
}

/// The index, on its own thread or here.
enum Work {
    Here(Box<Index>),
    #[cfg(not(target_arch = "wasm32"))]
    Thread {
        ask: std::sync::mpsc::Sender<Ask>,
        told: std::sync::mpsc::Receiver<Told>,
    },
}

impl Work {
    fn start(wake: Waker, document: &Arc<Document>, inline: bool) -> Self {
        let index = Index::new(Arc::clone(document));
        #[cfg(not(target_arch = "wasm32"))]
        if !inline {
            let (ask, asks) = std::sync::mpsc::channel();
            let (tell, told) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("search".into())
                .spawn(move || work(index, &asks, &tell, &wake));
            if spawned.is_ok() {
                return Self::Thread { ask, told };
            }
            return Self::Here(Box::new(Index::new(Arc::clone(document))));
        }
        let _ = (wake, inline);
        Self::Here(Box::new(index))
    }

    fn ask(&mut self, asks: u64, query: &str, case_sensitive: bool, found: &mut Found) {
        match self {
            // Here every page is read at once: tests and the browser.
            Self::Here(index) => {
                while !index.done() {
                    index.read_next();
                }
                let (hits, more) = index.answer(query, case_sensitive);
                *found = Found {
                    query: query.to_owned(),
                    case_sensitive,
                    hits: Arc::new(hits),
                    more,
                    indexed: index.pages.len(),
                    pages: found.pages,
                };
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Thread { ask, .. } => {
                let _ = ask.send(Ask(asks, query.to_owned(), case_sensitive));
            }
        }
        let _ = asks;
    }

    fn poll(&mut self, asks: u64, found: &mut Found) -> bool {
        let _ = (asks, &found);
        #[cfg(not(target_arch = "wasm32"))]
        if let Self::Thread { told, .. } = self {
            let mut changed = false;
            while let Ok(t) = told.try_recv() {
                changed = true;
                match t {
                    Told::Answer(n, query, case_sensitive, hits, more) if n == asks => {
                        found.query = query;
                        found.case_sensitive = case_sensitive;
                        found.hits = Arc::new(hits);
                        found.more = more;
                    }
                    Told::More(n, hits, more) if n == asks => {
                        Arc::make_mut(&mut found.hits).extend(hits);
                        found.more |= more;
                    }
                    Told::Indexed(pages) => found.indexed = pages,
                    Told::Answer(..) | Told::More(..) => {}
                }
            }
            return changed;
        }
        false
    }
}

/// Pages told about at once while reading, so the frame isn't woken for each.
#[cfg(not(target_arch = "wasm32"))]
const TELL_EVERY: usize = 16;

/// The search thread: reads pages until done, answering the latest query.
#[cfg(not(target_arch = "wasm32"))]
fn work(
    mut index: Index,
    asks: &std::sync::mpsc::Receiver<Ask>,
    tell: &std::sync::mpsc::Sender<Told>,
    wake: &Waker,
) {
    use std::sync::mpsc::TryRecvError;
    let mut asked = 0;
    loop {
        // Waits only once every page is read.
        let next = if index.done() {
            asks.recv().ok()
        } else {
            match asks.try_recv() {
                Ok(a) => Some(a),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        };
        if index.done() && next.is_none() {
            return;
        }
        if let Some(mut latest) = next {
            // Only the newest of several queued queries is answered.
            while let Ok(newer) = asks.try_recv() {
                latest = newer;
            }
            let Ask(n, query, case_sensitive) = latest;
            asked = n;
            let (hits, more) = index.answer(&query, case_sensitive);
            let _ = tell.send(Told::Answer(n, query, case_sensitive, hits, more));
            wake();
            continue;
        }
        let (hits, more) = index.read_next();
        let read = index.pages.len();
        let found = !hits.is_empty() || more;
        if found {
            let _ = tell.send(Told::More(asked, hits, more));
        }
        if found || read.is_multiple_of(TELL_EVERY) || index.done() {
            if tell.send(Told::Indexed(read)).is_err() {
                return;
            }
            wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::sample;
    use crate::testing::{TRIES, WAIT, asked, waited, wakes};

    /// Polls until `doc`'s search has every page in, a second at most.
    fn done(search: &mut Search, doc: DocId, book: &Arc<Document>) -> bool {
        for _ in 0..TRIES {
            search.poll();
            if search.found(doc, book).is_some_and(Found::done) {
                return true;
            }
            std::thread::sleep(WAIT);
        }
        search.found(doc, book).is_some_and(Found::done)
    }

    /// A search that builds and answers here, and a `Waker` that counts frames.
    fn here() -> (Search, Waker) {
        let mut search = Search::default();
        search.set_inline(true);
        let (wake, _) = asked();
        (search, wake)
    }

    #[test]
    fn the_first_ask_indexes_the_book_and_finds_the_query() {
        let (doc, document) = sample::book(3).unwrap();
        let (mut search, wake) = here();
        search.ask(wake, doc, &document, "Sphinx");
        assert!(done(&mut search, doc, &document), "every page is in");
        let found = search.found(doc, &document).expect("the search is kept");
        assert_eq!(found.query, "Sphinx");
        assert_eq!(found.hits.len(), 3, "one hit on each of three pages");
        assert!(!found.more, "fewer hits than the most kept");
        assert_eq!(found.indexed, found.pages, "the whole book was read");
    }

    #[test]
    fn asking_the_same_query_again_keeps_what_was_found() {
        let (doc, document) = sample::book(2).unwrap();
        let (mut search, wake) = here();
        search.ask(Arc::clone(&wake), doc, &document, "quartz");
        assert!(done(&mut search, doc, &document), "every page is in");
        let before = search.found(doc, &document).expect("kept").clone();
        search.ask(Arc::clone(&wake), doc, &document, "quartz");
        let after = search.found(doc, &document).expect("kept");
        assert_eq!(after, &before, "the hits found first are kept");
        assert_eq!(search.len(), 1, "one book asked twice is one search");
    }

    #[test]
    fn a_new_query_replaces_the_hits_the_last_one_found() {
        let (doc, document) = sample::book(3).unwrap();
        let (mut search, wake) = here();
        search.ask(Arc::clone(&wake), doc, &document, "Sphinx");
        assert!(done(&mut search, doc, &document), "every page is in");
        search.ask(Arc::clone(&wake), doc, &document, "sideways");
        assert!(done(&mut search, doc, &document), "every page is in");
        let found = search.found(doc, &document).expect("kept");
        assert_eq!(found.query, "sideways", "the hits answer the last ask");
        assert_eq!(found.hits.len(), 3, "one hit on each of three pages");
    }

    #[test]
    fn a_query_that_is_not_in_the_book_finds_nothing() {
        let (doc, document) = sample::book(2).unwrap();
        let (mut search, wake) = here();
        search.ask(wake, doc, &document, "zzzqqq");
        assert!(done(&mut search, doc, &document), "every page is in");
        let found = search.found(doc, &document).expect("kept");
        assert!(found.hits.is_empty(), "nothing in the book matches");
        assert!(!found.more, "nothing was cut, for nothing was found");
    }

    #[test]
    fn only_the_last_few_books_searched_are_kept() {
        let books = sample::books(4, 2).unwrap();
        let (mut search, wake) = here();
        for (doc, document) in &books {
            search.ask(Arc::clone(&wake), *doc, document, "Sphinx");
        }
        assert_eq!(search.len(), 3, "the least recently searched went");
        let (gone, older) = books.first().expect("four books opened");
        let dropped = search.found(*gone, older);
        assert!(dropped.is_none(), "the book first asked is forgotten");
        let (kept, newest) = books.last().expect("four books opened");
        assert!(done(&mut search, *kept, newest), "the last asked is kept");
    }

    #[test]
    fn closing_a_book_forgets_its_search_and_its_thread() {
        let (doc, document) = sample::book(2).unwrap();
        let (mut search, wake) = here();
        search.ask(wake, doc, &document, "Sphinx");
        search.forget_closed(|id| (id == doc).then_some(&document));
        assert_eq!(search.len(), 1, "an open book's search is kept");
        search.forget_closed(|_| None);
        assert!(search.is_empty(), "a closed book's search went");
    }

    #[test]
    fn a_search_is_keyed_by_the_book_it_reads_not_its_id() {
        let (doc, one) = sample::book(2).unwrap();
        let (_, other) = sample::book(2).unwrap();
        let (mut search, wake) = here();
        search.ask(wake, doc, &one, "Sphinx");
        assert!(done(&mut search, doc, &one), "every page is in");
        let found = search.found(doc, &other);
        assert!(found.is_none(), "a book set again is another search");
    }

    #[test]
    fn the_index_builds_off_the_frame_and_asks_for_one() {
        let (doc, document) = sample::book(3).unwrap();
        let mut search = Search::default();
        let (wake, kept) = asked();
        search.ask(wake, doc, &document, "Sphinx");
        assert!(done(&mut search, doc, &document), "every page is in");
        let found = search.found(doc, &document).expect("kept");
        assert_eq!(found.query, "Sphinx", "the thread answered the ask");
        assert!(waited(|| wakes(&kept) > 0), "a frame was asked for");
    }
}
