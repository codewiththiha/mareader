//! The library's disk work: a worker thread plus a landing lane, or inline on demand.

use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use mareader_backup::{PackBook, PackInput};
use mareader_library::disk::{self, Folder, FoundAgain, Known, Limits, Loaded, Sought};
use mareader_library::store::Store;
use mareader_library::{
    BookId, Changes, ContentId, Copied, DeviceId, Format, Found, Measure, Options,
};
use mareader_settings::Catalog;

use super::{Beat, CatalogCandidate, CatalogQuery, Phase, Relink, RunId, wall_ms};
use crate::backup::Fields;
use crate::session::Waker;

pub enum Job {
    Load(Folder, DeviceId),
    Measure(Box<Probe>),
    Write(Box<Changes>),
    /// Walks a folder and measures what counts in it.
    Walk(Box<Walk>),
    /// Measures files picked or dropped one by one.
    Files(Box<Files>),
    /// Copies measured files into the library's own folder.
    Copy(Box<CopyIn>),
    /// Which of these files are gone.
    Check(Vec<PathBuf>),
    /// Measures a file picked to stand in for a lost book.
    Relink(Relink),
    /// Looks in a folder for a lost book's file.
    Seek {
        book: BookId,
        folder: PathBuf,
        sought: Sought,
    },
    /// Writes backups: packs of books, or their files as they are.
    Pack(Box<PackRun>),
    /// Reads packs back into loose files the library can take in.
    Unpack(Box<UnpackRun>),
    /// Writes what a book says it is into the book's own file.
    Meta(Box<MetaRun>),
    /// Reads what the book's file says about itself, for the sheet.
    MetaRead(Box<MetaRead>),
    /// Searches a public catalog without blocking a UI frame.
    CatalogLookup(CatalogQuery),
    /// Checks an online catalog for new publications.
    OpdsSync(Box<OpdsSyncJob>),
    /// Fetches one feed into the session cache.
    OpdsFeed(Box<OpdsFeedJob>),
    /// Fetches one cover image to its waiting file.
    OpdsCover(Box<OpdsCoverJob>),
    /// Downloads one publication to a waiting file.
    OpdsDownload(Box<OpdsDownloadJob>),
    /// Searches a whole catalog here, matching every field.
    OpdsDeepSearch(Box<OpdsDeepSearchJob>),
    /// Fetches the catalog's first cover art for this book.
    CoverSearch {
        book: BookId,
        query: Box<CatalogQuery>,
    },
    /// Packs a text book into a real EPUB beside it.
    Convert(Box<ConvertRun>),
    /// Deletes store copies of removed books.
    Delete {
        store: PathBuf,
        paths: Vec<PathBuf>,
    },
}

/// Ties a job's news to the work waiting on it.
pub type Tag = u64;

/// A folder to walk, counting files as `opts` says.
pub struct Walk {
    pub tag: Tag,
    pub run: Option<RunId>,
    pub root: PathBuf,
    pub opts: Options,
    /// Content ids by path, to skip re-hashing unchanged files.
    pub known: Known,
    /// Contents the library has met: no need to read their names.
    pub contents: HashSet<ContentId>,
    /// The library's own folders, never walked.
    pub avoid: Vec<PathBuf>,
    pub now_ms: u64,
}

/// What a walk found, measured.
pub struct Walked {
    pub tag: Tag,
    pub found: Vec<Found>,
    /// The folder couldn't be read: an unplugged drive, a deleted folder.
    pub offline: bool,
    /// Files still being written; worth another look soon.
    pub settling: bool,
    /// Stopped at a limit: only part of it was read.
    pub truncated: bool,
}

/// A sync check of one online catalog.
#[derive(Clone, Debug)]
pub struct OpdsSyncJob {
    /// The catalog to check, credentials and all.
    pub catalog: Catalog,
}

/// One publication download.
#[derive(Clone, Debug)]
pub struct OpdsDownloadJob {
    /// The catalog the book came from.
    pub catalog: Catalog,
    /// Stable entry identity.
    pub key: String,
    /// Display title.
    pub title: String,
    /// Last-change text from the feed.
    pub updated: String,
    /// Asked for by the reader, not by a sync check.
    /// Absolute download address.
    pub url: String,
    /// Media type the feed gave the link, when it gave one.
    pub kind: String,
    /// The record the feed advertises for this publication.
    pub meta: crate::opds::PublicationMeta,
    /// Asked for by the reader, not by a sync check.
    pub manual: bool,
    /// Told to stop, from the pill's cross or Escape.
    pub halt: Arc<AtomicU8>,
}

/// What a sync check found.
#[derive(Clone, Debug)]
pub struct OpdsSyncDone {
    /// The catalog checked.
    pub catalog: Catalog,
    /// New publications found, or why the check failed.
    pub hits: Result<Vec<crate::opds::fetch::SyncHit>, String>,
}

/// One download's outcome.
#[derive(Clone, Debug)]
pub struct OpdsDownloadDone {
    /// The catalog the book came from.
    pub catalog: Catalog,
    /// Stable entry identity.
    pub key: String,
    /// Display title.
    pub title: String,
    /// Last-change text from the feed.
    pub updated: String,
    /// Asked for by the reader, not by a sync check.
    pub manual: bool,
    /// The record the feed advertises for this publication.
    pub meta: crate::opds::PublicationMeta,
    /// The waiting file, or why the download failed.
    pub file: Result<PathBuf, String>,
    /// The reader cancelled it; neither failure nor retry follows.
    pub cancelled: bool,
}

/// One download's streaming progress.
#[derive(Clone, Debug)]
pub struct OpdsDownloadProgress {
    /// Catalog the publication came from.
    pub catalog_id: String,
    /// Stable entry identity.
    pub key: String,
    /// Bytes in so far.
    pub got: u64,
    /// Total bytes, when the server named one.
    pub total: Option<u64>,
}

/// One feed fetch for the cache.
#[derive(Clone, Debug)]
pub struct OpdsFeedJob {
    /// The catalog whose credentials may be needed.
    pub catalog: Catalog,
    /// Absolute feed address to read.
    pub url: String,
}

/// One cover fetch.
#[derive(Clone, Debug)]
pub struct OpdsCoverJob {
    /// The catalog whose credentials may be needed.
    pub catalog: Catalog,
    /// Cache key the outcome belongs under.
    pub key: String,
    /// Absolute cover address.
    pub url: String,
    /// Where the bytes will wait.
    pub dest: PathBuf,
}

/// One cover fetch's outcome.
#[derive(Clone, Debug)]
pub struct OpdsCoverDone {
    /// Cache key the outcome belongs under.
    pub key: String,
    /// Whether the cover reached its file.
    pub ok: bool,
}

/// One feed fetch's outcome.
#[derive(Clone, Debug)]
pub struct OpdsFeedDone {
    /// The catalog the feed came from.
    pub catalog: Catalog,
    /// Cache key the result belongs under.
    pub key: String,
    /// The feed, or why it could not be read.
    pub result: Result<crate::opds::Feed, String>,
}

/// One whole-catalog search, walked here.
#[derive(Clone, Debug)]
pub struct OpdsDeepSearchJob {
    /// The catalog to walk, credentials and all.
    pub catalog: Catalog,
    /// Words to match publications against.
    pub query: String,
}

/// What a whole-catalog search gathered.
#[derive(Clone, Debug)]
pub struct OpdsDeepSearchDone {
    /// The catalog walked, credentials and all.
    pub catalog: Catalog,
    /// The words searched for.
    pub query: String,
    /// Matching publications, as one results feed.
    pub feed: crate::opds::Feed,
}

pub struct Files {
    pub tag: Tag,
    pub run: Option<RunId>,
    pub paths: Vec<PathBuf>,
}

/// Loose files measured, and those that aren't books.
pub struct Measured {
    pub tag: Tag,
    pub found: Vec<Found>,
    pub skipped: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

pub struct CopyIn {
    pub tag: Tag,
    pub run: Option<RunId>,
    pub store: PathBuf,
    pub files: Vec<Found>,
}

/// Copies made, by the path they came from.
pub struct Copies {
    pub tag: Tag,
    pub copies: HashMap<PathBuf, Copied>,
    pub failed: Vec<(PathBuf, String)>,
}

/// Packs to write into `to`: one each, as archives or folders of files.
pub struct PackRun {
    pub to: PathBuf,
    pub packs: Vec<PackOut>,
    pub created_ms: u64,
    pub native: bool,
    /// Books only: the files land at `to` itself, no folder around them.
    pub flat: bool,
    /// What to do when two copies want one name.
    pub rule: crate::backup::ClashRule,
}

/// One archive: its file name, and the books it carries with the file to read.
pub struct PackOut {
    pub name: String,
    pub books: Vec<(PathBuf, PackBook)>,
}

/// What was written, what could not be, and whose file had gone.
#[derive(Default)]
pub struct Packed {
    pub written: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    pub skipped: Vec<PathBuf>,
    pub native: bool,
    /// `written` counts files, not folders.
    pub flat: bool,
    /// Copies that took a numbered name to stand beside their first.
    pub renamed: usize,
    /// Same-named copies the run kept one of, and left the rest behind.
    pub dropped: usize,
}

/// A book's file, and what the sheet wants it to say about itself.
pub struct MetaRun {
    pub book: BookId,
    pub path: PathBuf,
    pub format: Format,
    pub fields: Fields,
}

/// A book's file, to be read for what it says about itself.
pub struct MetaRead {
    pub book: BookId,
    pub path: PathBuf,
    pub format: Format,
    /// What the library already knows, for a format nothing is read back from.
    pub seed: Fields,
}

/// A text book, and where the EPUB made of it should go.
pub struct ConvertRun {
    pub book: BookId,
    pub path: PathBuf,
    pub format: Format,
    /// The name the EPUB takes, before the folder says what's free.
    pub stem: String,
    /// Whether the text file stays: it does when it is the reader's own.
    pub keep: bool,
}

/// The EPUB that was written, or why none was.
pub struct Converted {
    pub book: BookId,
    pub to: Option<PathBuf>,
    /// Measured here, so the frame only takes the news.
    pub measure: Option<Measure>,
    pub error: Option<String>,
}

/// What the file says, as the sheet opens with it.
pub struct BookMeta {
    pub book: BookId,
    pub fields: Fields,
    pub error: Option<String>,
}

/// Whether the file took it.
pub struct MetaDone {
    pub book: BookId,
    /// The title it now carries, when one was written.
    pub title: Option<String>,
    /// Why it could not be written, if it could not.
    pub error: Option<String>,
}

/// Packs to read back, each one's books written out as loose files.
pub struct UnpackRun {
    pub packs: Vec<PathBuf>,
}

/// What one pack held, and where its files went.
#[derive(Default)]
pub struct UnpackedPack {
    pub source: PathBuf,
    /// Each book's row; `files` holds its half.
    pub rows: Vec<PackBook>,
    /// The loose files, beside `rows` in the same order.
    pub files: Vec<PathBuf>,
    /// Books the manifest named but the archive had lost.
    pub missing: usize,
    /// Why the pack could not be read at all.
    pub error: Option<String>,
}

/// Every pack from one drop.
#[derive(Default)]
pub struct UnpackedRun {
    pub packs: Vec<UnpackedPack>,
}

/// A file a pane opened, waiting to be measured.
#[derive(Clone, Debug)]
pub struct Probe {
    pub path: PathBuf,
    pub format: Format,
    pub title: String,
    pub author: Option<String>,
    /// The series the file names, filled by the measuring worker.
    pub series: Option<(String, Option<String>, Option<u32>)>,
    /// Opened as this book, which may be a twin.
    pub book: Option<BookId>,
}

pub enum News {
    Loaded(Box<Loaded>),
    Measured(Box<Probe>, Measure),
    Written(Box<Changes>, Option<String>),
    Walked(Box<Walked>),
    Files(Box<Measured>),
    Copied(Box<Copies>),
    /// The checked files that are gone.
    Checked(HashSet<PathBuf>),
    /// The picked file's format and measure; none if unreadable.
    Relinked(Relink, Option<(Format, Measure)>),
    Sought {
        book: BookId,
        folder: PathBuf,
        found: FoundAgain,
    },
    /// Packs written, or not.
    Packed(Box<Packed>),
    /// Packs read back into files.
    Unpacked(Box<UnpackedRun>),
    /// What a file now says about itself.
    Meta(Box<MetaDone>),
    /// What a file said when the sheet asked.
    BookMeta(Box<BookMeta>),
    /// What a public catalog found for the current editor query.
    CatalogLookup(CatalogQuery, Result<Vec<CatalogCandidate>, String>),
    /// An online catalog check came back.
    OpdsSync(Box<OpdsSyncDone>),
    /// An online publication download finished.
    OpdsDownloaded(Box<OpdsDownloadDone>),
    /// An online publication download is partway streamed.
    OpdsDownloadProgress(Box<OpdsDownloadProgress>),
    /// A feed fetch came back.
    OpdsFeed(Box<OpdsFeedDone>),
    /// A whole-catalog search came back.
    OpdsDeepSearch(Box<OpdsDeepSearchDone>),
    /// A cover fetch came back.
    OpdsCover(Box<OpdsCoverDone>),
    /// A fetched cover landed on disk, or none was found.
    CoverFound {
        book: BookId,
        path: Option<PathBuf>,
    },
    /// A text book turned into an EPUB.
    Converted(Box<Converted>),
    Beat(Beat),
}

pub enum Io {
    Inline {
        news: VecDeque<News>,
        store: Option<Store>,
    },
    Thread {
        jobs: Option<Sender<Job>>,
        landing: Option<Sender<Job>>,
        search: Option<Sender<Job>>,
        news: Receiver<News>,
        worker: Option<JoinHandle<()>>,
        landing_worker: Option<JoinHandle<()>>,
        search_worker: Option<JoinHandle<()>>,
    },
}

impl Default for Io {
    fn default() -> Self {
        Self::Inline {
            news: VecDeque::new(),
            store: None,
        }
    }
}

impl Io {
    /// Whether asynchronous jobs have a background worker to run on.
    pub fn has_worker(&self) -> bool {
        matches!(self, Self::Thread { jobs: Some(_), .. })
    }

    /// Worker threads, waking `wake` when news lands; inline without them.
    /// Landings (measure-and-copy) run on their own lane, so a finished
    /// download is never stuck behind cover fetches or syncs; whole-
    /// catalog searches run on the search lane, so a long crawl never
    /// queues behind — nor blocks — ordinary feed and cover work.
    pub fn thread(wake: Waker) -> Self {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (landing, landing_inbox) = mpsc::channel::<Job>();
        let (search, search_inbox) = mpsc::channel::<Job>();
        let (post, news) = mpsc::channel();
        let main = spawn_lane("library", inbox, post.clone(), wake.clone());
        let lane = spawn_lane("library-landing", landing_inbox, post.clone(), wake.clone());
        let hunt = spawn_lane("library-search", search_inbox, post, wake);
        match (main, lane, hunt) {
            (Ok(worker), Ok(landing_worker), Ok(search_worker)) => Self::Thread {
                jobs: Some(jobs),
                landing: Some(landing),
                search: Some(search),
                news,
                worker: Some(worker),
                landing_worker: Some(landing_worker),
                search_worker: Some(search_worker),
            },
            (main, lane, hunt) => {
                // A lane that never spawned must not strand its thread:
                // closing the channels lets any spawned lane finish.
                drop(jobs);
                drop(landing);
                drop(search);
                for worker in [main, lane, hunt].into_iter().flatten() {
                    let _ = worker.join();
                }
                Self::default()
            }
        }
    }

    pub fn send(&mut self, job: Job) {
        match self {
            Self::Inline { news, store } => run(job, store, &mut |n| news.push_back(n)),
            Self::Thread {
                jobs,
                landing,
                search,
                ..
            } => {
                // A dead worker means no disk: the library stays in memory.
                let sender = if on_landing_lane(&job) {
                    landing.as_ref()
                } else if on_search_lane(&job) {
                    search.as_ref()
                } else {
                    jobs.as_ref()
                };
                let _ = sender.map(|j| j.send(job));
            }
        }
    }

    /// What finished since the last call.
    pub fn poll(&mut self) -> Vec<News> {
        match self {
            Self::Inline { news, .. } => news.drain(..).collect(),
            Self::Thread { news, .. } => news.try_iter().collect(),
        }
    }
}

impl Drop for Io {
    /// Finishes queued writes, landings, and searches before exit.
    fn drop(&mut self) {
        if let Self::Thread {
            jobs,
            landing,
            search,
            worker,
            landing_worker,
            search_worker,
            ..
        } = self
        {
            jobs.take();
            landing.take();
            search.take();
            if let Some(worker) = worker.take() {
                let _ = worker.join();
            }
            if let Some(landing_worker) = landing_worker.take() {
                let _ = landing_worker.join();
            }
            if let Some(search_worker) = search_worker.take() {
                let _ = search_worker.join();
            }
        }
    }
}

/// Whether `job` measures or copies a landing: Files and Copy never
/// touch the store handle (only Load and Write do), so they run on the
/// landing lane, clear of cover fetches, feeds, and downloads.
fn on_landing_lane(job: &Job) -> bool {
    matches!(job, Job::Files(_) | Job::Copy(_))
}

/// Whether `job` walks a whole catalog: the crawl reads many feeds
/// over a long while and touches no store, so it runs on the search
/// lane, clear of the main worker's feeds, covers, and downloads.
fn on_search_lane(job: &Job) -> bool {
    matches!(job, Job::OpdsDeepSearch(_))
}

/// One worker thread: jobs in order, news out the shared channel.
/// The store handle is opened by the load and written by every save;
/// the landing lane's jobs never touch it, so theirs stays shut.
fn spawn_lane(
    name: &str,
    inbox: Receiver<Job>,
    post: Sender<News>,
    wake: Waker,
) -> std::io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            // The app has gone: no one to tell, so stop.
            let closed = std::cell::Cell::new(false);
            let mut tell = |n: News| {
                closed.set(closed.get() || post.send(n).is_err());
                wake();
            };
            let mut store = None;
            for job in inbox {
                run(job, &mut store, &mut tell);
                if closed.get() {
                    return;
                }
            }
        })
}

/// Set by `--debug-library`: a load logs each saved record it couldn't read.
static LOAD_DETAIL: AtomicBool = AtomicBool::new(false);

/// Turns the load's detail log on or off (`--debug-library`).
pub fn set_load_detail(on: bool) {
    LOAD_DETAIL.store(on, Ordering::Relaxed);
}

/// Does `job`, telling `post` how it goes and how it ended.
/// Makes a real EPUB of a text file, beside it; the text stays if it is theirs.
fn convert(job: ConvertRun) -> Converted {
    let mut done = Converted {
        book: job.book,
        to: None,
        measure: None,
        error: None,
    };
    let Ok(bytes) = std::fs::read(&job.path) else {
        done.error = Some("the text file could not be read".to_owned());
        return done;
    };
    let text = match job.format {
        Format::Markdown => mareader_epub::Format::Markdown,
        _ => mareader_epub::Format::Plain,
    };
    let folder = job.path.parent().unwrap_or(&job.path).to_path_buf();
    let read = |name: &str| {
        let file = folder.join(name);
        let fits = std::fs::metadata(&file)
            .ok()
            .and_then(|it| usize::try_from(it.len()).ok())
            .is_some_and(|len| len <= mareader_epub::MAX_PICTURE_FILE);
        fits.then(|| std::fs::read(&file).ok()).flatten()
    };
    let epub = match mareader_epub::convert(&bytes, text, Some(&job.stem), &read) {
        Ok(epub) => epub,
        Err(why) => {
            done.error = Some(why.to_string());
            return done;
        }
    };
    let to = free_beside(&folder, &job.stem);
    if let Err(why) = replace(&to, &epub) {
        done.error = Some(why);
        return done;
    }
    // The library's own copy is replaced; the reader's own file is left alone.
    if !job.keep {
        std::fs::remove_file(&job.path).ok();
    }
    done.measure = disk::measure(&to, Format::Epub).ok();
    done.to = Some(to);
    done
}

/// `name.epub` in `folder`, counted the way a level counts copies.
fn free_beside(folder: &Path, stem: &str) -> PathBuf {
    let taken: Vec<String> = std::fs::read_dir(folder)
        .map(|read| {
            read.filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    // Only other EPUBs crowd the name, counted bare of their extensions.
    let taken: Vec<String> = taken
        .iter()
        .map(String::as_str)
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
        })
        .filter_map(|name| {
            Path::new(name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    let named = mareader_library::free_name(stem, taken.iter().map(String::as_str));
    folder.join(format!("{named}.epub"))
}

/// Reads what the file says; a format nothing is read back from keeps the seed.
fn meta_read(job: MetaRead) -> BookMeta {
    let mut done = BookMeta {
        book: job.book,
        fields: job.seed,
        error: None,
    };
    if !matches!(job.format, Format::Epub | Format::Pdf) {
        return done;
    }
    let Ok(bytes) = std::fs::read(&job.path) else {
        done.error = Some("the file could not be read".to_owned());
        return done;
    };
    if job.format == Format::Pdf {
        return match mareader_pdf::read_meta(&bytes) {
            Some(meta) => {
                done.fields = Fields {
                    title: meta.title,
                    author: meta.author,
                    ..Fields::default()
                };
                done
            }
            None => {
                done.error = Some("its metadata could not be read".to_owned());
                done
            }
        };
    }
    match mareader_epub::read_metadata(&std::sync::Arc::new(bytes)) {
        Some(meta) => {
            done.fields = Fields {
                title: meta.title,
                author: meta.author,
                language: meta.language,
                publisher: meta.publisher,
                description: meta.description,
            };
            done
        }
        None => {
            done.error = Some("its metadata could not be read".to_owned());
            done
        }
    }
}

/// Reads the file, writes the new fields into it, and puts it back in place.
fn meta(job: MetaRun) -> MetaDone {
    let mut done = MetaDone {
        book: job.book,
        title: job.fields.title.clone(),
        error: None,
    };
    let Ok(bytes) = std::fs::read(&job.path) else {
        done.error = Some("the file could not be read".to_owned());
        return done;
    };
    let written = match job.format {
        Format::Epub => {
            let epub = mareader_epub::Meta {
                title: job.fields.title.clone(),
                author: job.fields.author.clone(),
                language: job.fields.language.clone(),
                publisher: job.fields.publisher.clone(),
                description: job.fields.description.clone(),
            };
            mareader_epub::rewrite_metadata(&bytes, &epub).map_err(|e| e.to_string())
        }
        Format::Cbz => {
            let comic = mareader_comic::Meta {
                title: job.fields.title.clone(),
                author: job.fields.author.clone(),
            };
            mareader_comic::rewrite(&bytes, &comic).map_err(|e| e.to_string())
        }
        Format::Pdf => {
            let pdf = mareader_pdf::Meta {
                title: job.fields.title.clone(),
                author: job.fields.author.clone(),
            };
            mareader_pdf::rewrite(&bytes, &pdf).map_err(|e| e.to_string())
        }
        other => {
            done.error = Some(format!("{} has no metadata to write", other.label()));
            return done;
        }
    };
    match written {
        Ok(bytes) => match replace(&job.path, &bytes) {
            Ok(()) => done,
            Err(why) => {
                done.error = Some(why);
                done
            }
        },
        Err(why) => {
            done.error = Some(why);
            done
        }
    }
}

/// Writes beside the file, then swaps it in: a failed write leaves it whole.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let beside = path.with_extension("mareader-new");
    std::fs::write(&beside, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&beside, path).map_err(|e| {
        std::fs::remove_file(&beside).ok();
        e.to_string()
    })
}

/// Reads each pack back, writing its books out under a scratch folder.
fn unpack(job: UnpackRun) -> UnpackedRun {
    let mut run = UnpackedRun::default();
    for (at, source) in job.packs.iter().enumerate() {
        run.packs.push(unpack_one(source, at));
    }
    run
}

fn unpack_one(source: &Path, at: usize) -> UnpackedPack {
    let mut done = UnpackedPack {
        source: source.to_owned(),
        ..UnpackedPack::default()
    };
    let Ok(bytes) = std::fs::read(source) else {
        done.error = Some("it could not be read".to_owned());
        return done;
    };
    let read = match mareader_backup::unpack(&bytes) {
        Ok(read) => read,
        Err(why) => {
            done.error = Some(why.to_string());
            return done;
        }
    };
    let scratch = std::env::temp_dir().join(format!("mareader-pack-{}-{at}", std::process::id()));
    if std::fs::create_dir_all(&scratch).is_err() {
        done.error = Some("its books could not be written out".to_owned());
        return done;
    }
    done.missing = read.missing.len();
    for (index, file) in read.files.into_iter().enumerate() {
        // One folder a book, as the pack keeps them: two `Dune`s stay apart.
        let Some(name) = Path::new(&file.book.file).file_name() else {
            continue;
        };
        let into = scratch.join(format!("{index:03}"));
        if std::fs::create_dir_all(&into).is_err() {
            continue;
        }
        let path = into.join(name);
        if std::fs::write(&path, &file.bytes).is_ok() {
            done.rows.push(file.book);
            done.files.push(path);
        }
    }
    done
}

/// Reads the books' files and writes one archive each; a gone file is skipped.
fn pack(job: PackRun) -> Packed {
    if job.native {
        return copy_books(job);
    }
    let mut out = Packed::default();
    for one in job.packs {
        let mut inputs = Vec::with_capacity(one.books.len());
        for (path, book) in one.books {
            match std::fs::read(&path) {
                Ok(bytes) => inputs.push(PackInput { book, bytes }),
                Err(_) => out.skipped.push(path),
            }
        }
        if inputs.is_empty() {
            continue;
        }
        let name = job.to.join(&one.name);
        match mareader_backup::pack(inputs, job.created_ms) {
            Ok(bytes) => match std::fs::write(&name, bytes) {
                Ok(()) => out.written.push(name),
                Err(e) => out.failed.push((name, e.to_string())),
            },
            Err(e) => out.failed.push((name, e.to_string())),
        }
    }
    out
}

/// Native export: the books' own files, each where its shape puts them.
fn copy_books(job: PackRun) -> Packed {
    use crate::backup::ClashRule;
    let mut out = Packed {
        native: true,
        flat: job.flat,
        ..Packed::default()
    };
    // Every file the run wants to write: its source, folder and name.
    let mut planned: Vec<(PathBuf, PathBuf, String, usize)> = Vec::new();
    for (index, one) in job.packs.iter().enumerate() {
        let dir = match one.name.is_empty() {
            true => job.to.clone(),
            false => job.to.join(&one.name),
        };
        for (path, book) in &one.books {
            let Some(name) = path
                .file_name()
                .filter(|_| path.is_file())
                .map(|n| n.to_string_lossy().into_owned())
            else {
                out.skipped.push(path.clone());
                continue;
            };
            for at in shelf_dirs(&dir, book) {
                planned.push((path.clone(), at, name.clone(), index));
            }
        }
    }
    // One rule settles every name the run shares.
    let mut named: Vec<(PathBuf, PathBuf, String, usize)> = Vec::with_capacity(planned.len());
    let mut taken: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for (src, at, name, index) in planned {
        let held = taken.entry(at.clone()).or_default();
        if !held.iter().any(|n| n == &name) {
            held.push(name.clone());
            named.push((src, at, name, index));
            continue;
        }
        match job.rule {
            ClashRule::Replace => {
                held.push(name.clone());
                named.push((src, at, name, index));
            }
            ClashRule::KeepOne => out.dropped += 1,
            ClashRule::Rename => {
                let as_path = Path::new(&name);
                let base = mareader_library::stem(as_path);
                let dotted = |n: u32| match as_path.extension() {
                    Some(ext) => format!("{base}_{n}.{}", ext.to_string_lossy()),
                    None => format!("{base}_{n}"),
                };
                // The ladder counts whole names, extension and all.
                let settled = (1u32..)
                    .map(dotted)
                    .find(|one| !held.iter().any(|held| held == one))
                    .unwrap_or_else(|| name.clone());
                held.push(settled.clone());
                out.renamed += 1;
                named.push((src, at, settled, index));
            }
        }
    }
    // Write them all, keeping each folder's own tally.
    let mut placed = vec![0usize; job.packs.len()];
    let mut whole = vec![true; job.packs.len()];
    for (src, at, name, index) in named {
        if let Err(e) = std::fs::create_dir_all(&at) {
            out.failed.push((at, e.to_string()));
            if let Some(tally) = whole.get_mut(index) {
                *tally = false;
            }
            continue;
        }
        let dest = at.join(name);
        match std::fs::copy(&src, &dest) {
            Ok(_) => {
                if let Some(tally) = placed.get_mut(index) {
                    *tally += 1;
                }
                if job.flat {
                    out.written.push(dest);
                }
            }
            Err(e) => {
                out.failed.push((dest, e.to_string()));
                if let Some(tally) = whole.get_mut(index) {
                    *tally = false;
                }
            }
        }
    }
    if !job.flat {
        for (index, one) in job.packs.iter().enumerate() {
            let stands = whole.get(index).copied().unwrap_or(false);
            let wrote = placed.get(index).copied().unwrap_or(0);
            if stands && wrote > 0 {
                let dir = match one.name.is_empty() {
                    true => job.to.clone(),
                    false => job.to.join(&one.name),
                };
                out.written.push(dir);
            }
        }
    }
    // Copies that landed on one name stand as one file, counted once.
    out.written.sort();
    out.written.dedup();
    out
}

/// Where one book's copy goes: its shelf folders, or the output's root.
fn shelf_dirs(dir: &Path, book: &PackBook) -> Vec<PathBuf> {
    if book.shelves.is_empty() {
        return vec![dir.to_path_buf()];
    }
    book.shelves
        .iter()
        .map(|shelf| {
            let mut at = dir.to_path_buf();
            for name in shelf.split('/') {
                at.push(name);
            }
            at
        })
        .collect()
}

fn run(job: Job, store: &mut Option<Store>, post: &mut dyn FnMut(News)) {
    let news = match job {
        Job::Load(folder, device) => {
            let mut loaded = folder.load(device);
            if LOAD_DETAIL.load(Ordering::Relaxed) {
                eprintln!(
                    "[debug-library] {} saved records couldn't be read",
                    loaded.unread.len()
                );
                for line in &loaded.unread {
                    eprintln!("[debug-library]   {line}");
                }
            }
            *store = loaded.store.take();
            Some(News::Loaded(Box::new(loaded)))
        }
        // A file gone before it was measured leaves nothing to record.
        Job::Measure(probe) => {
            let mut probe = *probe;
            if probe.series.is_none() {
                probe.series = mareader_session::series_of(&probe.path);
            }
            disk::measure(&probe.path, probe.format)
                .ok()
                .map(|m| News::Measured(Box::new(probe), m))
        }
        Job::Write(changes) => {
            let saved = match store.as_mut() {
                Some(store) => store.apply(&changes),
                None => Err("the library file isn't open".into()),
            };
            let error = saved
                .err()
                .map(|e| format!("Couldn't save the library: {e}"));
            Some(News::Written(changes, error))
        }
        Job::Walk(job) => Some(News::Walked(Box::new(walk(*job, post)))),
        Job::Files(job) => Some(News::Files(Box::new(files(*job, post)))),
        Job::Pack(job) => Some(News::Packed(Box::new(pack(*job)))),
        Job::Unpack(job) => Some(News::Unpacked(Box::new(unpack(*job)))),
        Job::Meta(job) => Some(News::Meta(Box::new(meta(*job)))),
        Job::MetaRead(job) => Some(News::BookMeta(Box::new(meta_read(*job)))),
        Job::CatalogLookup(query) => Some(News::CatalogLookup(
            query.clone(),
            super::catalog_lookup::search(&query),
        )),
        Job::OpdsSync(job) => Some(News::OpdsSync(Box::new(OpdsSyncDone {
            catalog: job.catalog.clone(),
            hits: crate::opds::fetch::sync_hits(&job.catalog),
        }))),
        Job::OpdsDownload(job) => {
            let progress_id = job.catalog.id.clone();
            let progress_key = job.key.clone();
            let mut report = |got: u64, total: Option<u64>| {
                post(News::OpdsDownloadProgress(Box::new(OpdsDownloadProgress {
                    catalog_id: progress_id.clone(),
                    key: progress_key.clone(),
                    got,
                    total,
                })));
            };
            let outcome = crate::opds::fetch::download_to_temp(
                &job.catalog,
                &job.url,
                &job.key,
                &job.kind,
                &job.halt,
                &mut report,
            );
            let (file, cancelled) = match outcome {
                Ok(path) => (Ok(path), false),
                Err(crate::opds::fetch::TempStop::Cancelled) => (Err("cancelled".to_owned()), true),
                Err(crate::opds::fetch::TempStop::Failed(why)) => (Err(why), false),
            };
            Some(News::OpdsDownloaded(Box::new(OpdsDownloadDone {
                catalog: job.catalog.clone(),
                key: job.key.clone(),
                title: job.title.clone(),
                updated: job.updated.clone(),
                manual: job.manual,
                meta: job.meta.clone(),
                file,
                cancelled,
            })))
        }
        Job::OpdsFeed(job) => Some(News::OpdsFeed(Box::new(OpdsFeedDone {
            catalog: job.catalog.clone(),
            key: crate::opds::fetch::feed_key(&job.catalog, &job.url),
            result: crate::opds::fetch::fetch_feed(&job.catalog, &job.url).map(|(_, feed)| feed),
        }))),
        Job::OpdsDeepSearch(job) => Some(News::OpdsDeepSearch(Box::new(OpdsDeepSearchDone {
            catalog: job.catalog.clone(),
            query: job.query.clone(),
            feed: crate::opds::fetch::deep_search(&job.catalog, &job.query),
        }))),
        Job::OpdsCover(job) => {
            let ok = crate::opds::fetch::download_cover(&job.catalog, &job.url)
                .map(|bytes| disk::write_atomic(&job.dest, &bytes).is_ok())
                .unwrap_or(false);
            Some(News::OpdsCover(Box::new(OpdsCoverDone {
                key: job.key,
                ok,
            })))
        }
        Job::CoverSearch { book, query } => {
            let path = super::catalog_lookup::cover(&query).and_then(|bytes| {
                let path = std::env::temp_dir().join(format!("mareader-cover-{}.img", wall_ms()));
                disk::write_atomic(&path, &bytes).ok().map(|()| path)
            });
            Some(News::CoverFound { book, path })
        }
        Job::Convert(job) => Some(News::Converted(Box::new(convert(*job)))),
        Job::Copy(job) => Some(News::Copied(Box::new(copy(*job, post)))),
        Job::Check(paths) => {
            let gone = paths.into_iter().filter(|p| !p.is_file());
            Some(News::Checked(gone.collect()))
        }
        Job::Relink(relink) => {
            let format = Format::of_path(&relink.path);
            let measured = format.and_then(|f| Some((f, disk::measure(&relink.path, f).ok()?)));
            Some(News::Relinked(relink, measured))
        }
        Job::Seek {
            book,
            folder,
            sought,
        } => {
            let found = disk::find_again(&folder, &sought, Limits::new(wall_ms()));
            Some(News::Sought {
                book,
                folder,
                found,
            })
        }
        Job::Delete { store, paths } => {
            disk::delete_copies(&store, &paths);
            None
        }
    };
    if let Some(news) = news {
        post(news);
    }
}

/// A beat for `run`, if there is one and it moves the ring.
fn beat(
    post: &mut dyn FnMut(News),
    run: Option<RunId>,
    phase: Phase,
    at: (usize, usize),
    name: &Path,
) {
    let (done, total) = at;
    let Some(run) = run.filter(|_| Beat::worth(done, total)) else {
        return;
    };
    let name = name.file_name().map(|n| n.to_string_lossy().into_owned());
    post(News::Beat(Beat {
        run,
        phase,
        done,
        total,
        name: name.unwrap_or_default(),
    }));
}

fn walk(job: Walk, post: &mut dyn FnMut(News)) -> Walked {
    let limits = Limits::new(job.now_ms);
    let opts = &job.opts;
    beat(post, job.run, Phase::Scanning, (0, 0), &job.root);
    let walked = disk::walk(
        &job.root,
        |f, size| opts.admits(f, size),
        limits,
        &job.avoid,
    );
    let total = walked.files.len();
    let each = |done, path: &Path| beat(post, job.run, Phase::Reading, (done, total), path);
    let measured = disk::measure_all(walked.files, &job.known, each);
    let mut contents = job.contents;
    let found = measured.into_iter().map(|(path, format, measure)| {
        // Names are read once per content, for books new to the library.
        let fresh = contents.insert(measure.content);
        found(path, format, measure, fresh)
    });
    Walked {
        tag: job.tag,
        found: found.collect(),
        offline: walked.offline,
        settling: walked.settling > 0,
        truncated: walked.truncated,
    }
}

fn files(job: Files, post: &mut dyn FnMut(News)) -> Measured {
    let mut out = Measured {
        tag: job.tag,
        found: Vec::new(),
        skipped: Vec::new(),
        failed: Vec::new(),
    };
    let mut seen = HashSet::new();
    let total = job.paths.len();
    for (done, path) in job.paths.into_iter().enumerate() {
        beat(post, job.run, Phase::Reading, (done, total), &path);
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        let Some(format) = Format::of_path(&path).filter(|_| path.is_file()) else {
            out.skipped.push(path);
            continue;
        };
        match disk::measure(&path, format) {
            // The same file dropped twice in one go is taken once.
            Ok(m) if !seen.insert(m.content) => {}
            Ok(m) => out.found.push(found(path, format, m, true)),
            Err(e) => out.failed.push((path, e.to_string())),
        }
    }
    out
}

fn copy(job: CopyIn, post: &mut dyn FnMut(News)) -> Copies {
    let mut out = Copies {
        tag: job.tag,
        copies: HashMap::new(),
        failed: Vec::new(),
    };
    let total = job.files.len();
    for (done, file) in job.files.into_iter().enumerate() {
        beat(post, job.run, Phase::Copying, (done, total), &file.path);
        let content = file.measure.content;
        match disk::copy_in(&job.store, &file.path, content) {
            Ok((path, stamp)) => {
                // Its pictures come along, or the copy would show alt text.
                if file.format == Format::Markdown {
                    let pictures = mareader_session::pictures(&file.path);
                    disk::copy_beside(&path, &pictures);
                }
                let measure = Measure { stamp, content };
                out.copies.insert(file.path, Copied { path, measure });
            }
            Err(e) => out.failed.push((file.path, e.to_string())),
        }
    }
    out
}

/// A measured file; its own title and author are read if `describe`.
fn found(path: PathBuf, format: Format, measure: Measure, describe: bool) -> Found {
    let (title, author) = match describe {
        true => mareader_session::describe(&path),
        false => (None, None),
    };
    let series = describe
        .then(|| mareader_session::series_of(&path))
        .flatten();
    Found {
        path,
        format,
        measure,
        title,
        author,
        series,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    /// How long a test waits for the worker before giving up on it.
    const WAIT: Duration = Duration::from_secs(20);

    /// A job that touches no disk: a path that isn't a file.
    fn missing() -> Job {
        Job::Check(vec![PathBuf::from("/a/path/that/is/not/a/file")])
    }

    /// The files a check reported gone; anything else reads as none.
    fn gone(news: &[News]) -> usize {
        match news {
            [News::Checked(gone)] => gone.len(),
            _ => 0,
        }
    }

    #[test]
    fn a_worker_thread_takes_a_job_and_wakes_the_window() {
        let (tell, woke) = mpsc::channel();
        let wake: Waker = Arc::new(move || {
            let _ = tell.send(());
        });
        let mut io = Io::thread(wake);
        io.send(missing());
        // News is posted before the wake, so a wake means it has landed.
        assert!(
            woke.recv_timeout(WAIT).is_ok(),
            "the worker never woke the window"
        );
        assert_eq!(gone(&io.poll()), 1, "the path that isn't a file is gone");
    }

    #[test]
    fn an_inline_worker_reports_on_the_thread_that_asked() {
        let mut io = Io::default();
        io.send(missing());
        assert_eq!(gone(&io.poll()), 1, "no worker, but the job still runs");
    }

    /// Measure-and-copy landings take the landing lane; the store's own
    /// jobs and the network traffic stay on the main worker.
    #[test]
    fn landing_jobs_take_the_landing_lane() {
        let files = Job::Files(Box::new(Files {
            tag: 1,
            run: None,
            paths: vec![PathBuf::from("/a/path/that/is/not/a/file")],
        }));
        assert!(
            on_landing_lane(&files),
            "measuring a landing takes the lane"
        );
        let copy = Job::Copy(Box::new(CopyIn {
            tag: 2,
            run: None,
            store: PathBuf::from("/no/store/here"),
            files: vec![],
        }));
        assert!(on_landing_lane(&copy), "copying a landing takes the lane");
        assert!(
            !on_landing_lane(&missing()),
            "checks stay on the main worker"
        );
        assert!(
            !on_landing_lane(&Job::OpdsSync(Box::new(OpdsSyncJob {
                catalog: Catalog::default(),
            }))),
            "catalog checks stay on the main worker"
        );
    }

    /// Whole-catalog searches take the search lane: a long walk never
    /// queues behind, nor blocks, feed/cover/download work.
    #[test]
    fn search_jobs_take_the_search_lane() {
        let search = Job::OpdsDeepSearch(Box::new(OpdsDeepSearchJob {
            catalog: Catalog::default(),
            query: "dracula".to_owned(),
        }));
        assert!(on_search_lane(&search), "the crawl takes the search lane");
        assert!(
            !on_search_lane(&missing()),
            "checks stay off the search lane"
        );
        assert!(
            !on_landing_lane(&search),
            "searches are not landings either"
        );
    }

    /// A whole-catalog search finishes while the main worker is still
    /// fetching a held feed: the crawl never queues behind the network.
    #[test]
    fn a_search_finishes_while_a_feed_is_in_flight() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("loopback addr").port();
        let (release, let_go) = mpsc::channel::<()>();
        let held = std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            // Hold the response until the test lets go.
            let _ = let_go.recv();
            drop(stream);
        });
        let search_listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let search_port = search_listener.local_addr().expect("loopback addr").port();
        let search_held = std::thread::spawn(move || {
            // The fixture feed names no shelves, so the crawl asks once.
            let body = r#"<feed xmlns="http://www.w3.org/2005/Atom">
                <title>Local</title>
                <entry><id>urn:n1</id><title>needle book</title></entry>
            </feed>"#;
            let Ok((mut stream, _)) = search_listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        });

        let (tell, woke) = mpsc::channel();
        let wake: Waker = Arc::new(move || {
            let _ = tell.send(());
        });
        let mut io = Io::thread(wake);
        io.send(Job::OpdsFeed(Box::new(OpdsFeedJob {
            catalog: Catalog::default(),
            url: format!("http://127.0.0.1:{port}/feed"),
        })));
        io.send(Job::OpdsDeepSearch(Box::new(OpdsDeepSearchJob {
            catalog: Catalog {
                url: format!("http://127.0.0.1:{search_port}/opds"),
                ..Catalog::default()
            },
            query: "needle".to_owned(),
        })));

        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut searched = false;
        let mut feed_done = false;
        while !searched && std::time::Instant::now() < deadline {
            if woke.recv_timeout(Duration::from_secs(2)).is_err() {
                break;
            }
            for news in io.poll() {
                match news {
                    News::OpdsDeepSearch(_) => searched = true,
                    News::OpdsFeed(_) => feed_done = true,
                    _ => {}
                }
            }
        }
        let _ = release.send(());
        let _ = held.join();
        let _ = search_held.join();
        drop(io);
        assert!(searched, "the search never finished");
        assert!(
            !feed_done,
            "the feed finished first: the search queued behind it"
        );
    }

    /// A landing finishes while the main worker is still fetching a
    /// feed: measure-and-copy work never queues behind the network.
    #[test]
    fn a_landing_job_finishes_while_a_feed_is_in_flight() {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("loopback addr").port();
        let (release, let_go) = mpsc::channel::<()>();
        let held = std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            // Hold the response until the test lets go.
            let _ = let_go.recv();
            drop(stream);
        });

        let (tell, woke) = mpsc::channel();
        let wake: Waker = Arc::new(move || {
            let _ = tell.send(());
        });
        let mut io = Io::thread(wake);
        io.send(Job::OpdsFeed(Box::new(OpdsFeedJob {
            catalog: Catalog::default(),
            url: format!("http://127.0.0.1:{port}/feed"),
        })));
        io.send(Job::Files(Box::new(Files {
            tag: 7,
            run: None,
            paths: vec![PathBuf::from("/a/path/that/is/not/a/file")],
        })));

        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut landed = false;
        let mut feed_done = false;
        while !landed && std::time::Instant::now() < deadline {
            if woke.recv_timeout(Duration::from_secs(2)).is_err() {
                break;
            }
            for news in io.poll() {
                match news {
                    News::Files(done) if done.tag == 7 => landed = true,
                    News::OpdsFeed(_) => feed_done = true,
                    _ => {}
                }
            }
        }
        let _ = release.send(());
        let _ = held.join();
        drop(io);
        assert!(landed, "the landing never finished");
        assert!(
            !feed_done,
            "the feed finished first: the landing queued behind it"
        );
    }

    #[test]
    fn a_second_epub_takes_a_free_name_beside_the_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.md"), "notes").unwrap();
        let first = free_beside(dir.path(), "notes");
        assert_eq!(first, dir.path().join("notes.epub"));
        std::fs::write(&first, b"epub").unwrap();
        let second = free_beside(dir.path(), "notes");
        assert_eq!(second, dir.path().join("notes_1.epub"));
    }

    /// Source files in their own folders, and the rows a run would copy.
    fn sources(root: &Path, files: &[&str]) -> (Vec<(PathBuf, PackBook)>, PathBuf) {
        use mareader_library::{ContentId, Format};
        let mut rows = Vec::new();
        for (index, file) in files.iter().enumerate() {
            let path = root.join("src").join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, format!("bytes {index}")).unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let row = PackBook {
                content: ContentId(u128::try_from(index).unwrap_or(0).saturating_add(1)),
                format: Format::Epub,
                title: None,
                author: None,
                shelves: Vec::new(),
                file: name,
                size: 0,
                extras: None,
            };
            rows.push((path, row));
        }
        (rows, root.join("out"))
    }

    /// One flat run of `files` under `rule`, over sources freshly written.
    fn flat_run(root: &Path, rule: crate::backup::ClashRule, files: &[&str]) -> Packed {
        let (rows, to) = sources(root, files);
        copy_books(PackRun {
            to,
            packs: vec![PackOut {
                name: String::new(),
                books: rows,
            }],
            created_ms: 0,
            native: true,
            flat: true,
            rule,
        })
    }

    #[test]
    fn books_only_copies_files_bare_into_the_target() {
        let root = tempfile::tempdir().unwrap();
        let done = flat_run(
            root.path(),
            crate::backup::ClashRule::Replace,
            &["one.epub", "two.epub"],
        );
        let to = root.path().join("out");
        assert!(to.join("one.epub").is_file());
        assert!(to.join("two.epub").is_file());
        assert_eq!(done.written.len(), 2);
    }

    #[test]
    fn a_shared_name_renames_keeps_one_or_replaces() {
        use crate::backup::ClashRule;
        for (rule, kept) in [
            (ClashRule::Rename, 2usize),
            (ClashRule::KeepOne, 1),
            (ClashRule::Replace, 1),
        ] {
            let root = tempfile::tempdir().unwrap();
            let done = flat_run(root.path(), rule, &["first/one.epub", "second/one.epub"]);
            let to = root.path().join("out");
            let mut names: Vec<String> = std::fs::read_dir(&to)
                .unwrap()
                .map(|one| one.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            match rule {
                ClashRule::Rename => assert_eq!(names, vec!["one.epub", "one_1.epub"], "{rule:?}"),
                _ => assert_eq!(names, vec!["one.epub"], "{rule:?}"),
            }
            assert_eq!(done.written.len(), kept, "{rule:?}");
            match rule {
                ClashRule::Rename => assert_eq!(done.renamed, 1),
                ClashRule::KeepOne => assert_eq!(done.dropped, 1),
                // Every copy writes; the last one stands.
                ClashRule::Replace => {
                    let stood = std::fs::read_to_string(to.join("one.epub")).unwrap();
                    assert_eq!(stood, "bytes 1");
                }
            }
        }
    }

    #[test]
    fn one_folder_keeps_each_shelf_its_own_copy() {
        use crate::backup::ClashRule;
        let root = tempfile::tempdir().unwrap();
        let (mut rows, to) = sources(root.path(), &["one.epub"]);
        rows.first_mut().unwrap().1.shelves = vec!["New shelf".to_owned(), "Fiction".to_owned()];
        let done = copy_books(PackRun {
            to: to.clone(),
            packs: vec![PackOut {
                name: "Library".to_owned(),
                books: rows,
            }],
            created_ms: 0,
            native: true,
            flat: false,
            rule: ClashRule::Replace,
        });
        assert!(to.join("Library/New shelf/one.epub").is_file());
        assert!(to.join("Library/Fiction/one.epub").is_file());
        assert_eq!(done.written, vec![to.join("Library")]);
    }
}
