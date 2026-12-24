//! Catalog HTTP on the library worker: feeds in, book files out.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::{HashSet, VecDeque};
#[cfg(not(target_arch = "wasm32"))]
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::AtomicU8;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use mareader_settings::Catalog;

use super::Feed;
use super::Publication;
#[cfg(not(target_arch = "wasm32"))]
use super::{entry_key, is_osd, parse_feed, parse_osd_template, resolve};

/// Biggest feed body taken in bytes; feeds are small documents.
pub const MAX_FEED_BYTES: u64 = 2 * 1024 * 1024;
/// Biggest book file taken in bytes; big illustrated books need room.
pub const MAX_BOOK_BYTES: u64 = 256 * 1024 * 1024;
/// Biggest cover image taken in bytes.
pub const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;
/// Feeds read in one sync check at most.
#[cfg(not(target_arch = "wasm32"))]
const MAX_FEEDS: usize = 50;
/// Navigation depth walked from a catalog root at most.
#[cfg(not(target_arch = "wasm32"))]
const MAX_DEPTH: usize = 5;
/// Pages followed down a newest-first chain at most.
#[cfg(not(target_arch = "wasm32"))]
const MAX_PAGES: usize = 5;
/// Feeds a whole-catalog search reads side by side at a time: enough
/// to hide the round trips, few enough to stay polite to a catalog.
#[cfg(not(target_arch = "wasm32"))]
const SEARCH_WORKERS: usize = 4;

/// One new publication a sync check found, ready to download.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncHit {
    /// Stable identity the caller tracks across checks.
    pub key: String,
    /// Display title.
    pub title: String,
    /// Last-change text from the feed, when given.
    pub updated: String,
    /// Absolute download address.
    pub url: String,
    /// Media type the feed gave the link, when it gave one.
    pub kind: String,
    /// The record the feed advertises for this publication.
    pub meta: super::PublicationMeta,
}

/// The cache key one feed is kept under: place, with who may read it.
pub fn feed_key(catalog: &Catalog, url: &str) -> String {
    format!("{url}\n{}", catalog.username)
}

/// Reads one OPDS feed at `url`, following an advertised catalog link.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_feed(catalog: &Catalog, url: &str) -> Result<(String, Feed), String> {
    fetch_once(catalog, url, 0)
}

/// Reads one OPDS feed at `url`; web builds have no catalog HTTP.
#[cfg(target_arch = "wasm32")]
pub fn fetch_feed(_catalog: &Catalog, _url: &str) -> Result<(String, Feed), String> {
    Err("Online catalogs need the desktop app.".to_owned())
}

/// Walks a catalog for its newest publications, newest chain first.
#[cfg(not(target_arch = "wasm32"))]
pub fn sync_hits(catalog: &Catalog) -> Result<Vec<SyncHit>, String> {
    let mut hits = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut seen_feeds: HashSet<String> = HashSet::new();
    let (root_url, root) = fetch_once(catalog, &catalog.url, 0)?;
    seen_feeds.insert(root_url);
    collect(&root, &mut hits, &mut seen_keys);
    if let Some(link) = root.newest_link() {
        let mut url = link.href.clone();
        for page in 0..MAX_PAGES {
            if !seen_feeds.insert(url.clone()) {
                break;
            }
            let fetched = fetch_once(catalog, &url, 0);
            let (_, feed) = match (page, fetched) {
                (_, Ok(pair)) => pair,
                (0, Err(why)) => return Err(why),
                (_, Err(_)) => break,
            };
            let next = feed.next_link().map(|link| link.href.clone());
            collect(&feed, &mut hits, &mut seen_keys);
            match next {
                Some(href) => url = href,
                None => break,
            }
        }
        return Ok(hits);
    }
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    queue_feed(&root, 1, &mut queue, &mut seen_feeds);
    let mut feeds = 1usize;
    while let Some((url, depth)) = queue.pop_front() {
        if feeds >= MAX_FEEDS {
            break;
        }
        let Ok((_, feed)) = fetch_once(catalog, &url, 0) else {
            continue;
        };
        feeds += 1;
        collect(&feed, &mut hits, &mut seen_keys);
        if depth < MAX_DEPTH {
            queue_feed(&feed, depth + 1, &mut queue, &mut seen_feeds);
        }
        if let Some(next) = feed.next_link() {
            push_feed(&next.href, depth, &mut queue, &mut seen_feeds);
        }
    }
    Ok(hits)
}

/// Whether `query` appears anywhere a publication speaks: title,
/// subtitle, summary, creators, subjects, series, publisher, ids.
/// Every word of the query must land somewhere, accents folded away.
pub fn publication_matches(pub_: &Publication, query: &str) -> bool {
    match_tier(pub_, query).is_some()
}

/// How strongly `pub_` answers `query`: 0 when every word lands in the
/// title or subtitle, 1 in the names around it (creators, subjects,
/// series), 2 anywhere else it speaks; `None` when a word is missing.
fn match_tier(pub_: &Publication, query: &str) -> Option<u8> {
    tier_for_tokens(pub_, &query_tokens(query))
}

/// The words of `query`, folded for matching; an empty query has none.
fn query_tokens(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(fold)
        .filter(|word| !word.is_empty())
        .collect()
}

/// `match_tier` over words already folded once for the whole crawl.
fn tier_for_tokens(pub_: &Publication, tokens: &[String]) -> Option<u8> {
    if tokens.is_empty() {
        return None;
    }
    let lands = |haystack: &str| tokens.iter().all(|t| haystack.contains(t.as_str()));
    let titled = fold(&format!("{} {}", pub_.title, pub_.subtitle));
    if lands(&titled) {
        return Some(0);
    }
    let series = pub_
        .series
        .as_ref()
        .map(|series| series.name.as_str())
        .unwrap_or_default();
    let mut named = String::new();
    for name in pub_.authors.iter().chain(pub_.subjects.iter()) {
        named.push_str(name);
        named.push(' ');
    }
    named.push_str(series);
    let named = fold(&named);
    if lands(&named) {
        return Some(1);
    }
    let rest = fold(&format!(
        "{} {} {} {}",
        pub_.summary, pub_.identifier, pub_.publisher, pub_.published
    ));
    let everywhere = format!("{titled} {named} {rest}");
    lands(&everywhere).then_some(2)
}

/// Folds `text` for searching: lowercased, accents stripped, so a plain
/// "cafe" finds "Café" whichever side carries the accent.
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        for lc in c.to_lowercase() {
            if ('\u{0300}'..='\u{036f}').contains(&lc) {
                continue;
            }
            match lc {
                '\u{00df}' => out.push_str("ss"),
                '\u{00fe}' => out.push_str("th"),
                '\u{00e6}' => out.push_str("ae"),
                '\u{0153}' => out.push_str("oe"),
                other => out.push(fold_char(other)),
            }
        }
    }
    out
}

/// The plain stand-in for a letter, when catalogs write in accents.
fn fold_char(c: char) -> char {
    match c {
        '\u{e0}'..='\u{e5}'
        | '\u{101}'
        | '\u{103}'
        | '\u{105}'
        | '\u{1ce}'
        | '\u{1df}'
        | '\u{1e1}'
        | '\u{1fb}'
        | '\u{201}'
        | '\u{203}'
        | '\u{227}'
        | '\u{1e01}'
        | '\u{1ea1}'
        | '\u{1ea3}'
        | '\u{1ea5}'
        | '\u{1ea7}'
        | '\u{1ea9}'
        | '\u{1eab}'
        | '\u{1ead}'
        | '\u{1eaf}'
        | '\u{1eb1}'
        | '\u{1eb3}'
        | '\u{1eb5}'
        | '\u{1eb7}' => 'a',
        '\u{1e03}' | '\u{1e05}' | '\u{1e07}' => 'b',
        '\u{e7}' | '\u{107}' | '\u{109}' | '\u{10b}' | '\u{10d}' | '\u{1e09}' => 'c',
        '\u{f0}' | '\u{10f}' | '\u{111}' | '\u{1e0b}' | '\u{1e0d}' | '\u{1e0f}' | '\u{1e11}'
        | '\u{1e13}' => 'd',
        '\u{e8}'..='\u{eb}'
        | '\u{113}'
        | '\u{115}'
        | '\u{117}'
        | '\u{119}'
        | '\u{11b}'
        | '\u{205}'
        | '\u{207}'
        | '\u{229}'
        | '\u{1e15}'
        | '\u{1e17}'
        | '\u{1e19}'
        | '\u{1e1b}'
        | '\u{1e1d}'
        | '\u{1eb9}'
        | '\u{1ebb}'
        | '\u{1ebd}'
        | '\u{1ebf}'
        | '\u{1ec1}'
        | '\u{1ec3}'
        | '\u{1ec5}'
        | '\u{1ec7}' => 'e',
        '\u{1e1f}' => 'f',
        '\u{11d}' | '\u{11f}' | '\u{121}' | '\u{123}' | '\u{1e7}' | '\u{1f5}' | '\u{1e21}' => 'g',
        '\u{125}' | '\u{127}' | '\u{21f}' | '\u{1e23}' | '\u{1e25}' | '\u{1e27}' | '\u{1e29}'
        | '\u{1e2b}' | '\u{1e96}' => 'h',
        '\u{ec}'..='\u{ef}'
        | '\u{129}'
        | '\u{12b}'
        | '\u{12d}'
        | '\u{12f}'
        | '\u{131}'
        | '\u{1d0}'
        | '\u{209}'
        | '\u{20b}'
        | '\u{1e2d}'
        | '\u{1e2f}'
        | '\u{1ec9}'
        | '\u{1ecb}' => 'i',
        '\u{135}' | '\u{1f0}' => 'j',
        '\u{137}'..='\u{138}' | '\u{1e9}' | '\u{1e31}' | '\u{1e33}' | '\u{1e35}' => 'k',
        '\u{13a}' | '\u{13c}' | '\u{13e}' | '\u{142}' | '\u{1e37}' | '\u{1e39}' | '\u{1e3b}'
        | '\u{1e3d}' => 'l',
        '\u{1e3f}' | '\u{1e41}' | '\u{1e43}' => 'm',
        '\u{f1}' | '\u{144}' | '\u{146}' | '\u{148}' | '\u{14b}' | '\u{1f9}' | '\u{1e45}'
        | '\u{1e47}' | '\u{1e49}' | '\u{1e4b}' => 'n',
        '\u{f2}'..='\u{f6}'
        | '\u{f8}'
        | '\u{14d}'
        | '\u{14f}'
        | '\u{151}'
        | '\u{1a1}'
        | '\u{1d2}'
        | '\u{1eb}'
        | '\u{1ed}'
        | '\u{20d}'
        | '\u{20f}'
        | '\u{22b}'
        | '\u{22d}'
        | '\u{22f}'
        | '\u{231}'
        | '\u{1e4d}'
        | '\u{1e4f}'
        | '\u{1e51}'
        | '\u{1e53}'
        | '\u{1ecd}'
        | '\u{1ecf}'
        | '\u{1ed1}'
        | '\u{1ed3}'
        | '\u{1ed5}'
        | '\u{1ed7}'
        | '\u{1ed9}'
        | '\u{1edb}'
        | '\u{1edd}'
        | '\u{1edf}'
        | '\u{1ee1}'
        | '\u{1ee3}' => 'o',
        '\u{1e55}' | '\u{1e57}' => 'p',
        '\u{155}' | '\u{157}' | '\u{159}' | '\u{211}' | '\u{213}' | '\u{1e59}' | '\u{1e5b}'
        | '\u{1e5d}' | '\u{1e5f}' => 'r',
        '\u{15b}' | '\u{15d}' | '\u{15f}' | '\u{161}' | '\u{219}' | '\u{1e61}' | '\u{1e63}'
        | '\u{1e65}' | '\u{1e67}' | '\u{1e69}' => 's',
        '\u{163}' | '\u{165}' | '\u{167}' | '\u{21b}' | '\u{1e6b}' | '\u{1e6d}' | '\u{1e6f}'
        | '\u{1e71}' | '\u{1e97}' => 't',
        '\u{f9}'..='\u{fc}'
        | '\u{169}'
        | '\u{16b}'
        | '\u{16d}'
        | '\u{16f}'
        | '\u{171}'
        | '\u{173}'
        | '\u{1b0}'
        | '\u{1d4}'
        | '\u{1d6}'
        | '\u{1d8}'
        | '\u{1da}'
        | '\u{1dc}'
        | '\u{215}'
        | '\u{217}'
        | '\u{1e73}'
        | '\u{1e75}'
        | '\u{1e77}'
        | '\u{1e79}'
        | '\u{1e7b}'
        | '\u{1ee5}'
        | '\u{1ee7}'
        | '\u{1ee9}'
        | '\u{1eeb}'
        | '\u{1eed}'
        | '\u{1eef}'
        | '\u{1ef1}' => 'u',
        '\u{1e7d}' | '\u{1e7f}' => 'v',
        '\u{175}' | '\u{1e81}' | '\u{1e83}' | '\u{1e85}' | '\u{1e87}' | '\u{1e89}' | '\u{1e98}' => {
            'w'
        }
        '\u{1e8b}' | '\u{1e8d}' => 'x',
        '\u{fd}' | '\u{ff}' | '\u{177}' | '\u{233}' | '\u{1e8f}' | '\u{1e99}' | '\u{1ef3}'
        | '\u{1ef5}' | '\u{1ef7}' | '\u{1ef9}' => 'y',
        '\u{17a}' | '\u{17c}' | '\u{17e}' | '\u{1e91}' | '\u{1e93}' | '\u{1e95}' => 'z',
        other => other,
    }
}

/// Walks a whole catalog here, gathering every publication whose words
/// match `query`, shelves and next pages alike. Bounded like a sync
/// check; catalogs with a search link never need it. Feeds are read
/// side by side, so a level of shelves costs one round trip rather
/// than one per shelf, and matches rank by where they landed: title
/// first, then the names around it, then anywhere else they speak.
#[cfg(not(target_arch = "wasm32"))]
pub fn deep_search(catalog: &Catalog, query: &str) -> Feed {
    let tokens = query_tokens(query);
    let mut found: Vec<(u8, Publication)> = Vec::new();
    let mut seen_pubs: HashSet<String> = HashSet::new();
    let mut seen_feeds: HashSet<String> = HashSet::new();
    let Ok((root_url, root)) = fetch_once(catalog, &catalog.url, 0) else {
        return results_feed(query, ranked(found));
    };
    seen_feeds.insert(root_url);
    merge_matches(&mut found, &mut seen_pubs, feed_matches(&root, &tokens));
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    queue_feed(&root, 1, &mut queue, &mut seen_feeds);
    if let Some(next) = root.next_link() {
        push_feed(&next.href, 1, &mut queue, &mut seen_feeds);
    }
    let crawl = Arc::new(Mutex::new(Crawl {
        queue,
        seen_feeds,
        in_flight: 0,
        taken: 1,
    }));
    let gathered = Arc::new(Mutex::new(Gathered { found, seen_pubs }));
    let awake = Arc::new(Condvar::new());
    if !lock(&crawl).queue.is_empty() {
        std::thread::scope(|scope| {
            for _ in 0..SEARCH_WORKERS {
                let crawl = Arc::clone(&crawl);
                let gathered = Arc::clone(&gathered);
                let awake = Arc::clone(&awake);
                let tokens = &tokens;
                scope.spawn(move || {
                    search_worker(catalog, tokens, &crawl, &gathered, &awake);
                });
            }
        });
    }
    let mut gathered = lock(&gathered);
    results_feed(query, ranked(std::mem::take(&mut gathered.found)))
}

/// Locks `mutex`, taking the data even if a hand panicked holding it:
/// a poisoned crawl still answers with what it gathered.
#[cfg(not(target_arch = "wasm32"))]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The frontier a whole-catalog search is walking: feeds queued and
/// seen, and how many reads are out or spent against the bound.
#[cfg(not(target_arch = "wasm32"))]
struct Crawl {
    queue: VecDeque<(String, usize)>,
    seen_feeds: HashSet<String>,
    in_flight: usize,
    taken: usize,
}

/// What the walk has gathered so far, matches tiered on landing.
#[cfg(not(target_arch = "wasm32"))]
struct Gathered {
    found: Vec<(u8, Publication)>,
    seen_pubs: HashSet<String>,
}

/// One search hand: take a feed off the frontier, read it, queue what
/// it names, and lay its matches down. Hands stop together when the
/// frontier is empty with nothing out, or the bound is spent.
#[cfg(not(target_arch = "wasm32"))]
fn search_worker(
    catalog: &Catalog,
    tokens: &[String],
    crawl: &Arc<Mutex<Crawl>>,
    gathered: &Arc<Mutex<Gathered>>,
    awake: &Arc<Condvar>,
) {
    loop {
        let job = {
            let mut crawl = lock(crawl);
            loop {
                if crawl.taken < MAX_FEEDS
                    && let Some(item) = crawl.queue.pop_front()
                {
                    crawl.taken += 1;
                    crawl.in_flight += 1;
                    break Some(item);
                }
                if crawl.in_flight == 0 {
                    awake.notify_all();
                    break None;
                }
                crawl = awake
                    .wait(crawl)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        let Some((url, depth)) = job else {
            return;
        };
        let fetched = fetch_once(catalog, &url, 0);
        {
            let mut crawl = lock(crawl);
            crawl.in_flight -= 1;
            if let Ok((_, feed)) = &fetched {
                let crawl: &mut Crawl = &mut crawl;
                if depth < MAX_DEPTH {
                    queue_feed(feed, depth + 1, &mut crawl.queue, &mut crawl.seen_feeds);
                }
                if let Some(next) = feed.next_link() {
                    push_feed(&next.href, depth, &mut crawl.queue, &mut crawl.seen_feeds);
                }
            }
        }
        if let Ok((_, feed)) = &fetched {
            let local = feed_matches(feed, tokens);
            let mut gathered = lock(gathered);
            let gathered: &mut Gathered = &mut gathered;
            merge_matches(&mut gathered.found, &mut gathered.seen_pubs, local);
        }
        awake.notify_all();
    }
}

/// A feed's matching publications, each with the tier it matched at.
#[cfg(not(target_arch = "wasm32"))]
fn feed_matches(feed: &Feed, tokens: &[String]) -> Vec<(u8, Publication)> {
    let mut out = Vec::new();
    for publication in feed.publications.iter().chain(
        feed.groups
            .iter()
            .flat_map(|group| group.publications.iter()),
    ) {
        if let Some(tier) = tier_for_tokens(publication, tokens) {
            out.push((tier, publication.clone()));
        }
    }
    out
}

/// Lays `local` matches into `found`, once each.
#[cfg(not(target_arch = "wasm32"))]
fn merge_matches(
    found: &mut Vec<(u8, Publication)>,
    seen: &mut HashSet<String>,
    local: Vec<(u8, Publication)>,
) {
    for (tier, publication) in local {
        let key = entry_key(&publication);
        if !key.is_empty() && !seen.insert(key) {
            continue;
        }
        found.push((tier, publication));
    }
}

/// Title matches first, then name matches, then the rest; the walk's
/// own order stands inside a tier.
#[cfg(not(target_arch = "wasm32"))]
fn ranked(found: Vec<(u8, Publication)>) -> Vec<Publication> {
    let mut found = found;
    found.sort_by_key(|(tier, _)| *tier);
    found
        .into_iter()
        .map(|(_, publication)| publication)
        .collect()
}

/// The results of a searched-here walk, as one shelf.
fn results_feed(query: &str, publications: Vec<Publication>) -> Feed {
    Feed {
        title: format!("Results for \u{201c}{query}\u{201d}"),
        publications,
        ..Feed::default()
    }
}

/// Searches a whole catalog here; web builds have no catalog HTTP.
#[cfg(target_arch = "wasm32")]
pub fn deep_search(_catalog: &Catalog, query: &str) -> Feed {
    results_feed(query, Vec::new())
}

/// Walks a catalog for its newest publications; web builds cannot.
#[cfg(target_arch = "wasm32")]
pub fn sync_hits(_catalog: &Catalog) -> Result<Vec<SyncHit>, String> {
    Err("Online catalogs need the desktop app.".to_owned())
}

/// Why a waiting-file download stopped short.
#[derive(Clone, Debug, PartialEq)]
pub enum TempStop {
    /// The reader cancelled it.
    Cancelled,
    /// Anything else, in the reader's words.
    Failed(String),
}

/// Downloads `url` to a waiting file and says where it waits,
/// reporting bytes against the total and stopping when `halt` says.
#[cfg(not(target_arch = "wasm32"))]
pub fn download_to_temp(
    catalog: &Catalog,
    url: &str,
    key: &str,
    kind: &str,
    halt: &Arc<AtomicU8>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, TempStop> {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| TempStop::Failed(e.to_string()))?;
    sweep_stale(&dir);
    let stem = temp_stem(key, url);
    let part = dir.join(format!("{stem}.part"));
    let headers = headers_for(catalog, url);
    let pairs: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let streamed =
        mareader_fetch::download_to_file(url, &pairs, &part, MAX_BOOK_BYTES, halt, progress);
    if let Err(why) = streamed {
        let _ = std::fs::remove_file(&part);
        return Err(match why {
            mareader_fetch::Stopped::Halted(_) => TempStop::Cancelled,
            mareader_fetch::Stopped::Failed(why) => TempStop::Failed(why),
        });
    }
    let head = head_bytes(&part);
    let path = dir.join(format!("{stem}.{}", download_ext(kind, url, &head)));
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| TempStop::Failed(e.to_string()))?;
    Ok(path)
}

/// Removes waiting files older than a day; quits leave them behind.
#[cfg(not(target_arch = "wasm32"))]
fn sweep_stale(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("mareader-") {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|changed| changed.elapsed().ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(24 * 60 * 60));
        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The first bytes of a streamed file, for extension sniffing.
#[cfg(not(target_arch = "wasm32"))]
fn head_bytes(path: &std::path::Path) -> Vec<u8> {
    use std::io::Read as _;
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut head = Vec::new();
    let _ = file.take(8).read_to_end(&mut head);
    head
}

/// Downloads one cover image's bytes, with the catalog's credentials.
#[cfg(not(target_arch = "wasm32"))]
pub fn download_cover(catalog: &Catalog, url: &str) -> Result<Vec<u8>, String> {
    get(catalog, url, MAX_COVER_BYTES).map(|(_, bytes)| bytes)
}

/// Downloads one cover image; web builds have no catalog HTTP.
#[cfg(target_arch = "wasm32")]
pub fn download_cover(_catalog: &Catalog, _url: &str) -> Result<Vec<u8>, String> {
    Err("Online catalogs need the desktop app.".to_owned())
}

/// Downloads `url`; web builds have no catalog HTTP.
#[cfg(target_arch = "wasm32")]
pub fn download_to_temp(
    _catalog: &Catalog,
    _url: &str,
    _key: &str,
    _kind: &str,
    _halt: &std::sync::Arc<std::sync::atomic::AtomicU8>,
    _progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, TempStop> {
    Err(TempStop::Failed(
        "Online catalogs need the desktop app.".to_owned(),
    ))
}

/// Fetches one feed, following an HTML catalog link when that is all there.
#[cfg(not(target_arch = "wasm32"))]
fn fetch_once(catalog: &Catalog, url: &str, depth: usize) -> Result<(String, Feed), String> {
    let (final_url, bytes) = get(catalog, url, MAX_FEED_BYTES)?;
    if let Some(mut feed) = parse_feed(&bytes) {
        resolve_feed(&mut feed, &final_url);
        resolve_search(catalog, &mut feed, &final_url);
        return Ok((final_url, feed));
    }
    if depth < 2
        && let Some(href) = autodiscover(&bytes)
    {
        let target = resolve(&final_url, &href);
        return fetch_once(catalog, &target, depth + 1);
    }
    Err("That address didn't answer with an OPDS feed.".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
/// Turns a description-only search link into the feed it names.
///
/// A catalog may advertise only an OpenSearch description; the feed lives
/// in the template that file names. When that file is gone, a search shelf
/// the feed itself links to serves instead, query appended.
fn resolve_search(catalog: &Catalog, feed: &mut Feed, base: &str) {
    if feed.search_link().is_some() {
        return;
    }
    let Some(at) = feed
        .links
        .iter()
        .position(|link| link.has_rel("search") && is_osd(link))
        .filter(|at| feed.links.get(*at).is_some())
    else {
        return;
    };
    let Some(href) = feed.links.get(at).map(|link| link.href.clone()) else {
        return;
    };
    let named = (|| {
        let (_, bytes) = get(catalog, &resolve(base, &href), MAX_FEED_BYTES).ok()?;
        parse_osd_template(&bytes)
    })();
    if let Some(template) = named {
        if let Some(link) = feed.links.get_mut(at) {
            link.href = resolve(base, &template);
            link.kind = "application/atom+xml;profile=opds-catalog;kind=acquisition".to_owned();
            link.templated = true;
        }
        return;
    }
    let shelf = feed
        .links
        .iter()
        .find(|link| {
            !link.has_rel("search")
                && (link.kind.contains("atom") || link.kind.contains("opds-catalog"))
                && link.href.to_ascii_lowercase().contains("search")
        })
        .map(|link| (link.href.clone(), link.kind.clone()));
    if let Some((href, kind)) = shelf {
        // A results feed describes itself, query baked in: searching again
        // must replace that value, never append a second one the server
        // ignores in favour of the first.
        let (href, templated) = match templated_search_href(&href) {
            Some(template) => (template, true),
            None => (href, false),
        };
        if let Some(link) = feed.links.get_mut(at) {
            link.href = href;
            link.kind = kind;
            link.templated = templated;
        }
        return;
    }
    feed.links.remove(at);
}

#[cfg(not(target_arch = "wasm32"))]
/// Turns `…/search?query=dracula&page=2` into the template that searches
/// it again: `…/search?query={searchTerms}&page=2`. `None` when the
/// address carries no query worth replacing.
fn templated_search_href(href: &str) -> Option<String> {
    let (path, query) = href.split_once('?')?;
    let mut parts: Vec<String> = Vec::new();
    let mut hit = false;
    for part in query.split('&') {
        let name = part.split('=').next().unwrap_or_default();
        let terms = matches!(
            name.to_ascii_lowercase().as_str(),
            "searchterms" | "query" | "search" | "q" | "terms"
        );
        if terms && !hit {
            parts.push(format!("{name}={{searchTerms}}"));
            hit = true;
        } else {
            parts.push(part.to_owned());
        }
    }
    hit.then(|| format!("{path}?{}", parts.join("&")))
}

/// Gets `url` with this catalog's credentials, where they belong.
#[cfg(not(target_arch = "wasm32"))]
fn get(catalog: &Catalog, url: &str, max_bytes: u64) -> Result<(String, Vec<u8>), String> {
    let headers = headers_for(catalog, url);
    let pairs: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    mareader_fetch::get_bytes_final(url, max_bytes, &pairs)
}

/// The authorization header for `url` when the catalog has credentials.
#[cfg(not(target_arch = "wasm32"))]
fn headers_for(catalog: &Catalog, url: &str) -> Vec<(String, String)> {
    if catalog.username.is_empty() || !same_host(&catalog.url, url) {
        return Vec::new();
    }
    let raw = format!("{}:{}", catalog.username, catalog.password);
    let token = crate::inspect::encode_base64(raw.as_bytes());
    vec![("Authorization".to_owned(), format!("Basic {token}"))]
}

/// Whether two addresses sit on the same host.
#[cfg(not(target_arch = "wasm32"))]
fn same_host(a: &str, b: &str) -> bool {
    match (host_of(a), host_of(b)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

/// The host one address names, lowercased.
#[cfg(not(target_arch = "wasm32"))]
fn host_of(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    if let Some(bracketed) = hostport.strip_prefix('[') {
        return bracketed.split(']').next().map(str::to_lowercase);
    }
    Some(
        hostport
            .split(':')
            .next()
            .unwrap_or_default()
            .to_lowercase(),
    )
}

/// The OPDS address an HTML page advertises in a link tag, if any.
#[cfg(not(target_arch = "wasm32"))]
fn autodiscover(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let mut rest = text.as_ref();
    while let Some(at) = rest.find('<') {
        let tail = &rest[at..];
        if tail.len() > 5 && tail[..5].eq_ignore_ascii_case("<link") {
            let end = tail.find('>').unwrap_or(tail.len());
            let tag = &tail[..end];
            let kind = tag_attr(tag, "type").unwrap_or_default();
            let rel = tag_attr(tag, "rel").unwrap_or_default();
            if (kind.to_lowercase().contains("opds") || rel.to_lowercase().contains("opds"))
                && let Some(href) = tag_attr(tag, "href")
            {
                return Some(href);
            }
            rest = &tail[end..];
        } else {
            rest = &tail[1..];
        }
    }
    None
}

/// One link tag's attribute value, name matched without case.
#[cfg(not(target_arch = "wasm32"))]
fn tag_attr(tag: &str, name: &str) -> Option<String> {
    let at = find_ci(tag, name)?;
    let rest = tag[at + name.len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(quote)?;
    Some(inner[..end].to_owned())
}

/// Where `needle` sits in `haystack`, letters without case.
#[cfg(not(target_arch = "wasm32"))]
fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    let outer = haystack.as_bytes();
    let inner = needle.as_bytes();
    if inner.is_empty() || outer.len() < inner.len() {
        return None;
    }
    outer
        .windows(inner.len())
        .position(|window| window.eq_ignore_ascii_case(inner))
}

/// Points every link in `feed` at its absolute address under `base`.
#[cfg(not(target_arch = "wasm32"))]
fn resolve_feed(feed: &mut Feed, base: &str) {
    for link in &mut feed.links {
        link.href = resolve(base, &link.href);
    }
    for item in &mut feed.navigation {
        item.href = resolve(base, &item.href);
    }
    for publication in &mut feed.publications {
        resolve_publication(publication, base);
    }
    for group in &mut feed.groups {
        for item in &mut group.navigation {
            item.href = resolve(base, &item.href);
        }
        for publication in &mut group.publications {
            resolve_publication(publication, base);
        }
    }
    for facet in &mut feed.facets {
        for link in &mut facet.links {
            link.href = resolve(base, &link.href);
        }
    }
}

/// Points one publication's links and cover under `base`.
#[cfg(not(target_arch = "wasm32"))]
fn resolve_publication(publication: &mut Publication, base: &str) {
    for link in &mut publication.links {
        link.href = resolve(base, &link.href);
    }
    if let Some(cover) = &publication.cover {
        let absolute = resolve(base, cover);
        publication.cover = Some(absolute);
    }
}

/// Queues a feed's navigation cards for the crawl, once each.
#[cfg(not(target_arch = "wasm32"))]
fn queue_feed(
    feed: &Feed,
    depth: usize,
    queue: &mut VecDeque<(String, usize)>,
    seen: &mut HashSet<String>,
) {
    for item in &feed.navigation {
        push_feed(&item.href, depth, queue, seen);
    }
    for group in &feed.groups {
        for item in &group.navigation {
            push_feed(&item.href, depth, queue, seen);
        }
    }
}

/// Queues one plain feed address at `depth`, when it is new.
#[cfg(not(target_arch = "wasm32"))]
fn push_feed(
    href: &str,
    depth: usize,
    queue: &mut VecDeque<(String, usize)>,
    seen: &mut HashSet<String>,
) {
    if href.is_empty() || href.contains('{') || !seen.insert(href.to_owned()) {
        return;
    }
    queue.push_back((href.to_owned(), depth));
}

/// Adds a feed's downloadable publications to `hits`, once each.
#[cfg(not(target_arch = "wasm32"))]
fn collect(feed: &Feed, hits: &mut Vec<SyncHit>, seen: &mut HashSet<String>) {
    for publication in feed.publications.iter().chain(
        feed.groups
            .iter()
            .flat_map(|group| group.publications.iter()),
    ) {
        let key = entry_key(publication);
        if key.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        let Some(link) = publication.download_link() else {
            continue;
        };
        hits.push(SyncHit {
            key,
            title: publication.title.clone(),
            updated: publication.updated.clone(),
            url: link.href.clone(),
            kind: link.kind.clone(),
            meta: publication.meta(),
        });
    }
}

/// Where downloaded book files wait to be taken into the library.
#[cfg(not(target_arch = "wasm32"))]
fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("mareader-opds")
}

/// A collision-free waiting stem for one entry's file.
#[cfg(not(target_arch = "wasm32"))]
fn temp_stem(key: &str, url: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    url.hash(&mut hasher);
    format!("mareader-{:016x}", hasher.finish())
}

/// A collision-free waiting name for one entry's file.
#[cfg(all(not(target_arch = "wasm32"), test))]
fn temp_name(key: &str, url: &str, ext: &str) -> String {
    format!("{}.{ext}", temp_stem(key, url))
}

/// Extensions a download may honestly wear, `kf8` spelled out as mobi.
#[cfg(not(target_arch = "wasm32"))]
const KNOWN_EXTS: [&str; 11] = [
    "epub", "pdf", "cbz", "cb7", "cbr", "txt", "md", "mobi", "azw", "azw3", "fb2",
];

/// The extension a downloaded file should carry: media type first,
/// then a known address ending, then what the bytes themselves say.
#[cfg(not(target_arch = "wasm32"))]
fn download_ext(kind: &str, url: &str, bytes: &[u8]) -> String {
    let probe = super::Link {
        href: url.to_owned(),
        kind: kind.to_owned(),
        ..super::Link::default()
    };
    if let Some(ext) = super::ext_of(&probe) {
        if ext == "kf8" {
            return "mobi".to_owned();
        }
        if KNOWN_EXTS.contains(&ext.as_str()) {
            return ext;
        }
    }
    if bytes.starts_with(b"%PDF-") {
        return "pdf".to_owned();
    }
    if is_epub_zip(bytes) {
        return "epub".to_owned();
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return "epub".to_owned();
    }
    "book".to_owned()
}

/// Whether zip bytes open with the epub mimetype entry naming epub.
#[cfg(not(target_arch = "wasm32"))]
fn is_epub_zip(bytes: &[u8]) -> bool {
    let word = |at: usize| -> usize {
        u16::from_le_bytes([
            bytes.get(at).copied().unwrap_or(0),
            bytes.get(at + 1).copied().unwrap_or(0),
        ]) as usize
    };
    if !bytes.starts_with(b"PK\x03\x04") || word(26) != 8 {
        return false;
    }
    let name_end = 30 + word(26);
    let data_at = name_end + word(28);
    bytes.get(30..name_end) == Some(b"mimetype")
        && bytes
            .get(data_at..data_at + 20)
            .is_some_and(|head| head.starts_with(b"application/epub+zip"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(url: &str, username: &str, password: &str) -> Catalog {
        Catalog {
            name: "Test".to_owned(),
            url: url.to_owned(),
            username: username.to_owned(),
            password: password.to_owned(),
            ..Catalog::default()
        }
    }

    #[test]
    fn download_to_temp_streams_from_a_real_server() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let body: Vec<u8> = b"PK\x03\x04rest-of-the-epub".to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let served = body.clone();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).expect("read") > 0 {
                if line == "\r\n" || line == "\n" {
                    break;
                }
                line.clear();
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                served.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&served);
        });
        let url = format!("http://{addr}/get/1");
        let mine = catalog(&url, "", "");
        let halt = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        let path = download_to_temp(
            &mine,
            &url,
            "urn:test:stream",
            "application/epub+zip",
            &halt,
            &mut |_, _| {},
        )
        .expect("download");
        assert!(path.to_string_lossy().ends_with(".epub"), "{path:?}");
        assert_eq!(std::fs::read(&path).expect("read back"), body);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn download_to_temp_reports_a_cancel() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::AtomicU8;

        let body: Vec<u8> = b"PK\x03\x04rest-of-the-epub".to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let served = body.clone();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).expect("read") > 0 {
                if line == "\r\n" || line == "\n" {
                    break;
                }
                line.clear();
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                served.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&served);
        });
        let url = format!("http://{addr}/get/1");
        let mine = catalog(&url, "", "");
        let halt = Arc::new(AtomicU8::new(2));
        let outcome = download_to_temp(
            &mine,
            &url,
            "urn:test:cancel",
            "application/epub+zip",
            &halt,
            &mut |_, _| {},
        );
        assert_eq!(outcome, Err(TempStop::Cancelled));
        let part = temp_dir().join(format!("{}.part", temp_stem("urn:test:cancel", &url)));
        assert!(!part.exists(), "the part is deleted on cancel");
    }

    #[test]
    fn credentials_ride_only_to_their_own_host() {
        let mine = catalog("https://lib.example/opds", "Aladdin", "open sesame");
        let headers = headers_for(&mine, "https://lib.example/opds/new");
        assert_eq!(headers.len(), 1);
        assert_eq!(headers[0].0, "Authorization");
        assert_eq!(headers[0].1, "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==");
        assert!(headers_for(&mine, "https://other.example/opds").is_empty());
        let open = catalog("https://lib.example/opds", "", "");
        assert!(headers_for(&open, "https://lib.example/opds").is_empty());
    }

    #[test]
    fn hosts_compare_without_case_port_or_userinfo() {
        assert!(same_host(
            "https://LIB.example:8443/a",
            "https://user@lib.example/b"
        ));
        assert!(same_host("http://[::1]:8080/a", "https://[::1]/b"));
        assert!(!same_host(
            "https://lib.example/a",
            "https://sub.lib.example/a"
        ));
        assert!(!same_host("not a url", "https://lib.example/a"));
    }

    #[test]
    fn html_pages_name_their_catalog_link() {
        let page = br#"<html><head><link rel="stylesheet" href="/x.css">
            <link TYPE="application/atom+xml;profile=opds-catalog" href="/opds"></head></html>"#;
        assert_eq!(autodiscover(page).as_deref(), Some("/opds"));
        assert_eq!(autodiscover(b"<p>nothing here</p>"), None);
        let plain = br#"<link rel="stylesheet" href="/x.css">"#;
        assert_eq!(autodiscover(plain), None);
    }

    #[test]
    fn matching_reads_every_field_a_publication_carries() {
        use super::super::SeriesLink;

        let pub_ = Publication {
            title: "Alpha".to_owned(),
            subtitle: "A Subtitle".to_owned(),
            summary: "Tales of a quixotic lantern.".to_owned(),
            authors: vec!["Jane Writer".to_owned()],
            subjects: vec!["Essays".to_owned()],
            publisher: "Old House".to_owned(),
            identifier: "978-1".to_owned(),
            series: Some(SeriesLink {
                name: "Wanderer".to_owned(),
                position: None,
            }),
            ..Publication::default()
        };
        for needle in [
            "alpha", "SUBTITLE", "Quixotic", "writer", "essays", "house", "978-1", "wanderer",
        ] {
            assert!(publication_matches(&pub_, needle), "{needle} should match");
        }
        assert!(!publication_matches(&pub_, "absent words"));
        assert!(!publication_matches(&pub_, ""));
    }

    #[test]
    fn matching_needs_every_word_and_folds_accents() {
        let pub_ = Publication {
            title: "Café Society".to_owned(),
            summary: "A prideful heir meets prejudice at a ball.".to_owned(),
            ..Publication::default()
        };
        // Accents fold away on both sides.
        assert!(
            publication_matches(&pub_, "cafe society"),
            "plain query, accented title"
        );
        assert!(
            publication_matches(&pub_, "café"),
            "accented query folds too"
        );
        // Every word must land somewhere — order and field do not matter.
        assert!(
            publication_matches(&pub_, "society cafe"),
            "word order is free"
        );
        assert!(
            publication_matches(&pub_, "pride prejudice"),
            "words split across fields still match"
        );
        assert!(
            !publication_matches(&pub_, "cafe absent"),
            "one missing word sinks it"
        );
        assert!(
            !publication_matches(&pub_, "cafesociety"),
            "joined words are a different word"
        );
    }

    #[test]
    fn matching_ranks_title_authors_then_words() {
        let titled = Publication {
            title: "Quixotic Tales".to_owned(),
            ..Publication::default()
        };
        let authored = Publication {
            authors: vec!["Quixotic Author".to_owned()],
            ..Publication::default()
        };
        let summarized = Publication {
            summary: "a quixotic lantern".to_owned(),
            ..Publication::default()
        };
        assert_eq!(
            match_tier(&titled, "quixotic"),
            Some(0),
            "title words rank first"
        );
        assert_eq!(
            match_tier(&authored, "quixotic"),
            Some(1),
            "creator words next"
        );
        assert_eq!(
            match_tier(&summarized, "quixotic"),
            Some(2),
            "summary words last"
        );
        let scattered = Publication {
            title: "Pride".to_owned(),
            summary: "prejudice and pride".to_owned(),
            ..Publication::default()
        };
        assert_eq!(
            match_tier(&scattered, "pride prejudice"),
            Some(2),
            "words scattered across fields rank last"
        );
        assert_eq!(match_tier(&titled, "absent"), None);
    }

    #[test]
    fn deep_search_fetches_shelves_side_by_side() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        // The root lists eight shelves; every answer takes 300ms. One by
        // one that is nine waits; side by side the shelves must overlap.
        let mut root =
            String::from(r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Root</title>"#);
        for i in 0..8 {
            root.push_str(&format!(
                r#"<entry><title>Shelf {i}</title><link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/s{i}"/></entry>"#
            ));
        }
        root.push_str("</feed>");
        let in_flight = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let root = Arc::new(root);
        let peak_check = peak.clone();
        std::thread::spawn(move || {
            for _ in 0..24 {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let root = root.clone();
                let in_flight = in_flight.clone();
                let peak = peak.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                    let mut first = String::new();
                    let _ = reader.read_line(&mut first);
                    let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
                    let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(300));
                    let body = if let Some(i) = path.strip_prefix("/s") {
                        format!(
                            r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Shelf {i}</title><entry><id>urn:s{i}</id><title>needle book {i}</title><link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/s{i}.epub"/></entry></feed>"#
                        )
                    } else {
                        (*root).clone()
                    };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body.as_bytes());
                    in_flight.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        let mine = catalog(&format!("http://{addr}/opds"), "", "");
        let started = std::time::Instant::now();
        let feed = deep_search(&mine, "needle");
        let elapsed = started.elapsed();
        assert_eq!(
            feed.publications.len(),
            8,
            "every shelf's match lands: {:?}",
            feed.publications
                .iter()
                .map(|p| &p.title)
                .collect::<Vec<_>>()
        );
        let peak = peak_check.load(Ordering::SeqCst);
        assert!(peak >= 3, "fetches overlap (peak {peak} in flight)");
        assert!(
            elapsed < Duration::from_millis(2000),
            "side by side, not one by one: {elapsed:?}"
        );
    }

    #[test]
    fn deep_search_crawls_shelves_and_pages_matching_every_field() {
        use std::collections::HashMap;
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let root = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Test Catalog</title>
            <entry><title>Shelf A</title>
              <link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/a"/></entry>
            <entry><title>Shelf B</title>
              <link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/b"/></entry>
        </feed>"#;
        let shelf_a = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Shelf A</title>
            <link rel="next" href="/a?page=2"/>
            <entry><id>urn:a1</id><title>Alpha Tales</title>
              <summary>tales of a quixotic lantern</summary>
              <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/a1.epub"/></entry>
        </feed>"#;
        let shelf_a2 = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Shelf A</title>
            <entry><id>urn:a2</id><title>Beta Tales</title>
              <author><name>Quixotic Author</name></author>
              <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/a2.epub"/></entry>
        </feed>"#;
        let shelf_b = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Shelf B</title>
            <entry><id>urn:b1</id><title>Gamma Tales</title>
              <summary>ordinary things</summary>
              <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/b1.epub"/></entry>
        </feed>"#;
        let routes: HashMap<String, String> = [
            ("/opds".to_owned(), root.to_owned()),
            ("/a".to_owned(), shelf_a.to_owned()),
            ("/a?page=2".to_owned(), shelf_a2.to_owned()),
            ("/b".to_owned(), shelf_b.to_owned()),
        ]
        .into_iter()
        .collect();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        std::thread::spawn(move || {
            for _ in 0..8 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
                let body = routes.get(&path).cloned().unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        });
        let mine = catalog(&format!("http://{addr}/opds"), "", "");
        let feed = deep_search(&mine, "quixotic");
        let titles: Vec<&str> = feed.publications.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Beta Tales", "Alpha Tales"],
            "the author match on the next page ranks above the summary match; unrelated stays out"
        );
    }

    #[test]
    fn waiting_names_match_their_entry_and_ext() {
        let name = temp_name("urn:book:1", "https://lib.example/get/1.epub", "epub");
        assert!(name.ends_with(".epub"), "{name}");
        assert_eq!(
            name,
            temp_name("urn:book:1", "https://lib.example/get/1.epub", "epub")
        );
        assert_ne!(
            name,
            temp_name("urn:book:2", "https://lib.example/get/1.epub", "epub")
        );
        assert!(temp_name("k", "https://lib.example/get/1", "book").ends_with(".book"));
    }

    #[test]
    fn download_ext_reads_kind_then_bytes() {
        let none: &[u8] = &[];
        assert_eq!(
            download_ext(
                "application/epub+zip",
                "https://www.gutenberg.org/ebooks/2701.epub.noimages",
                none,
            ),
            "epub"
        );
        assert_eq!(
            download_ext(
                "application/epub+zip",
                "https://lib.example/get/epub/56/T",
                none
            ),
            "epub"
        );
        assert_eq!(
            download_ext("", "https://lib.example/files/Book.PDF?dl=1", none),
            "pdf"
        );
        assert_eq!(
            download_ext("", "https://lib.example/get/1", b"%PDF-1.7 x"),
            "pdf"
        );
        let mut zip = b"PK\x03\x04".to_vec();
        zip.extend([0u8; 22]);
        zip.extend(8u16.to_le_bytes());
        zip.extend([0u8; 2]);
        zip.extend(b"mimetype");
        zip.extend(b"application/epub+zip");
        assert_eq!(download_ext("", "https://lib.example/get/1", &zip), "epub");
        assert_eq!(
            download_ext(
                "application/x-mobipocket-ebook",
                "https://x.example/b.kf8",
                none
            ),
            "mobi"
        );
        assert_eq!(
            download_ext("", "https://x.example/book.epub.images", b"PK\x03\x04rest"),
            "epub"
        );
    }

    #[test]
    fn a_results_feed_searches_again_with_the_new_query() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        // A catalog whose OpenSearch description is gone (404 HTML), the way
        // Project Gutenberg's is today: the results feed is all we have, and
        // it describes itself with the query that produced it.
        let results = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Books: dracula</title>
            <link rel="self" type="application/atom+xml" href="/ebooks/search.opds/?query=dracula"/>
            <link rel="search" type="application/opensearchdescription+xml" href="/catalog/osd-books.xml"/>
            <entry><id>urn:d1</id><title>Dracula</title>
              <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/d1.epub"/></entry>
        </feed>"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
                let (status, body) = if path.starts_with("/ebooks/search.opds") {
                    ("200 OK", results.to_owned())
                } else {
                    (
                        "404 Not Found",
                        "<html><body>not found</body></html>".to_owned(),
                    )
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        });
        let base = format!("http://{addr}");
        let cat = catalog(&format!("{base}/ebooks.opds/"), "", "");
        let (final_url, feed) =
            fetch_feed(&cat, &format!("{base}/ebooks/search.opds/?query=dracula"))
                .expect("the results feed itself loads");
        let link = feed
            .search_link()
            .expect("a results feed keeps a working search link");
        let href =
            crate::opds::search_url(link, &final_url, "tale").expect("the link still searches");
        assert!(
            href.contains("query=tale"),
            "the new query goes out: {href}"
        );
        assert!(
            !href.contains("dracula"),
            "the first query is gone, not resent: {href}"
        );
    }
}
