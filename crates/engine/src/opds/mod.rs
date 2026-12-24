//! Online catalogs: feed fetching shapes, parsing, and download picks (L5).

mod atom;
pub mod command;
pub mod fetch;
mod json;
pub mod state;

pub use command::Action;

/// The acquisition relation prefix every download link carries.
pub const ACQ_REL: &str = "http://opds-spec.org/acquisition";
/// The newest-first sort relation some catalogs advertise.
pub const SORT_NEW_REL: &str = "http://opds-spec.org/sort/new";

/// One parsed feed: navigation cards, publications, groups, facets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Feed {
    /// Feed title as advertised.
    pub title: String,
    /// Feed subtitle as advertised.
    pub subtitle: String,
    /// Feed-level links: self, next, search, facets.
    pub links: Vec<Link>,
    /// Page number from OpenSearch counters; 0 when the feed hides it.
    pub page: u32,
    /// Advertised total results; 0 when the feed hides it.
    pub total: u32,
    /// Advertised entries per page; 0 when the feed hides it.
    pub per: u32,
    /// Ungrouped navigation entries, in feed order.
    pub navigation: Vec<NavItem>,
    /// Ungrouped publications, in feed order.
    pub publications: Vec<Publication>,
    /// Titled groups, in first-seen order.
    pub groups: Vec<Group>,
    /// Facet groups for narrowing this feed.
    pub facets: Vec<Facet>,
}

impl Feed {
    /// The first feed link with this relation, if any.
    pub fn find_rel(&self, rel: &str) -> Option<&Link> {
        self.links
            .iter()
            .find(|link| link.rels.iter().any(|r| r == rel))
    }

    /// The search link that can be run, when the catalog offers one.
    pub fn search_link(&self) -> Option<&Link> {
        let searches = || self.links.iter().filter(|link| link.has_rel("search"));
        searches()
            .find(|link| link.templated)
            .or_else(|| searches().find(|link| !is_osd(link)))
    }

    /// The next page link, when the catalog paginates.
    pub fn next_link(&self) -> Option<&Link> {
        self.find_rel("next")
    }

    /// The first page link, when the catalog offers one.
    pub fn first_link(&self) -> Option<&Link> {
        self.find_rel("first").or_else(|| self.find_rel("start"))
    }

    /// The previous page link, when the catalog paginates back.
    pub fn prev_link(&self) -> Option<&Link> {
        self.find_rel("previous").or_else(|| self.find_rel("prev"))
    }

    /// The last page link, when the catalog offers one.
    pub fn last_link(&self) -> Option<&Link> {
        self.find_rel("last")
    }

    /// The first page's address: its link, else the shape of this address.
    pub fn first_href(&self, here: &str) -> Option<String> {
        let link = self
            .first_link()
            .map(|link| link.href.clone())
            .filter(|href| href.as_str() != here);
        link.or_else(|| self.derived_first(here))
    }

    /// The previous page's address, from its link or this address's shape.
    pub fn prev_href(&self, here: &str) -> Option<String> {
        let link = self
            .prev_link()
            .map(|link| link.href.clone())
            .filter(|href| href.as_str() != here);
        link.or_else(|| self.derived_prev(here))
    }

    /// The next page's address, when the feed offers one.
    pub fn next_href(&self) -> Option<String> {
        self.next_link().map(|link| link.href.clone())
    }

    /// The last page's address, from its link or the advertised totals.
    pub fn last_href(&self, here: &str) -> Option<String> {
        let link = self
            .last_link()
            .map(|link| link.href.clone())
            .filter(|href| href.as_str() != here);
        link.or_else(|| self.derived_last(here))
    }

    /// The paging parameter of `here`: key, value here, and the page step.
    fn paging_key(&self, here: &str) -> Option<(String, i64, i64)> {
        let pairs = query_pairs(here);
        if let Some(next) = self.next_link() {
            let next_pairs = query_pairs(&next.href);
            for (key, value) in &next_pairs {
                let Ok(next_at) = value.parse::<i64>() else {
                    continue;
                };
                let here_at = pairs
                    .iter()
                    .find(|(other, _)| other == key)
                    .and_then(|(_, value)| value.parse::<i64>().ok())
                    .unwrap_or_else(|| if key == "page" { 1 } else { 0 });
                if next_at > here_at {
                    return Some((key.clone(), here_at, next_at - here_at));
                }
            }
        }
        const KEYS: [&str; 6] = ["page", "start_index", "n", "offset", "start", "p"];
        for key in KEYS {
            let found = pairs
                .iter()
                .find(|(other, _)| other == key)
                .and_then(|(_, value)| value.parse::<i64>().ok());
            if let Some(at) = found {
                return Some((key.to_owned(), at, i64::from(self.per)));
            }
        }
        None
    }

    /// This address with its paging value rewound to the first page.
    fn derived_first(&self, here: &str) -> Option<String> {
        let (key, at, _) = self.paging_key(here)?;
        let base = if key == "page" { 1 } else { 0 };
        (at > base).then(|| with_query_value(here, &key, &base.to_string()))
    }

    /// This address with its paging value stepped back one page.
    fn derived_prev(&self, here: &str) -> Option<String> {
        let (key, at, step) = self.paging_key(here)?;
        if step <= 0 {
            return None;
        }
        let floor = if key == "page" { 1 } else { 0 };
        let before = at - step;
        (before >= floor).then(|| with_query_value(here, &key, &before.to_string()))
    }

    /// This address at the last page the advertised totals allow.
    fn derived_last(&self, here: &str) -> Option<String> {
        if self.total == 0 || self.per == 0 {
            return None;
        }
        let (key, at, _) = self.paging_key(here)?;
        let total = u64::from(self.total);
        let per = u64::from(self.per);
        let last = if key == "page" {
            total.div_ceil(per)
        } else {
            (total - 1) / per * per
        };
        let last_i = i64::try_from(last).ok()?;
        (last_i > at).then(|| with_query_value(here, &key, &last.to_string()))
    }

    /// The newest-first link, when the catalog offers one.
    pub fn newest_link(&self) -> Option<&Link> {
        self.find_rel(SORT_NEW_REL)
    }

    /// Whether any entry was parsed at all.
    pub fn is_empty(&self) -> bool {
        self.navigation.is_empty() && self.publications.is_empty() && self.groups.is_empty()
    }
}

/// One link: an href plus the relation and media type it carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// Target, as written; resolve against the feed URL before use.
    pub href: String,
    /// Relations the link carries, one per token.
    pub rels: Vec<String>,
    /// Media type with parameters, when the feed names one.
    pub kind: String,
    /// Link title, when given.
    pub title: String,
    /// Whether the href is a URI template like `/search{?query}`.
    pub templated: bool,
}

impl Link {
    /// Whether one relation token is among this link's.
    pub fn has_rel(&self, rel: &str) -> bool {
        self.rels.iter().any(|token| token == rel)
    }

    /// Whether any relation token starts with `prefix`.
    pub fn rel_starts(&self, prefix: &str) -> bool {
        self.rels.iter().any(|token| token.starts_with(prefix))
    }
}

/// A navigation entry: a card that opens another feed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavItem {
    /// Card title.
    pub title: String,
    /// Card summary line, when given.
    pub summary: String,
    /// Feed it opens, as written.
    pub href: String,
    /// Media type of the target feed.
    pub kind: String,
    /// Cover image href, when the entry advertises one.
    pub cover: Option<String>,
    /// Creator names, when the entry names any.
    pub authors: Vec<String>,
}

/// The series a publication names, with its raw position text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeriesLink {
    /// Series name as advertised.
    pub name: String,
    /// Position text, canonicalized when the library adopts it.
    pub position: Option<String>,
}

/// One publication: metadata plus its download and cover links.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Publication {
    /// Feed-assigned id, when given.
    pub id: String,
    /// Title as advertised.
    pub title: String,
    /// Subtitle as advertised.
    pub subtitle: String,
    /// Creator names, authors first.
    pub authors: Vec<String>,
    /// Summary or description text, tags already stripped.
    pub summary: String,
    /// Publication date text, when given.
    pub published: String,
    /// Last-change text, when given; a different one means a newer book.
    pub updated: String,
    /// Language tag, when given.
    pub language: String,
    /// Identifier such as an ISBN, when given.
    pub identifier: String,
    /// Publisher name, when given.
    pub publisher: String,
    /// Subject names, in feed order.
    pub subjects: Vec<String>,
    /// The series named, when the feed names one.
    pub series: Option<SeriesLink>,
    /// Every link the entry carries.
    pub links: Vec<Link>,
    /// Cover image href, when the entry advertises one.
    pub cover: Option<String>,
}

/// The record a feed advertises for one publication, beyond its links.
///
/// Downloaded books carry this into the library's own book record, per
/// field: what the feed names wins, the file fills the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PublicationMeta {
    /// Title as advertised; blank when the feed withholds it.
    pub title: String,
    /// Subtitle as advertised.
    pub subtitle: String,
    /// Creator names, authors first.
    pub authors: Vec<String>,
    /// Summary or description text.
    pub summary: String,
    /// Publication date text, when given.
    pub published: String,
    /// Publisher name, when given.
    pub publisher: String,
    /// Language tag, when given.
    pub language: String,
    /// Identifier such as an ISBN, when given.
    pub identifier: String,
    /// Subject names, in feed order.
    pub subjects: Vec<String>,
    /// Series name, when the feed names one.
    pub series_name: String,
    /// Series position text, when given.
    pub series_position: String,
    /// Cover image href, when the entry advertises one.
    pub cover: String,
}

impl Publication {
    /// The record a download of this publication should carry into the library.
    pub fn meta(&self) -> PublicationMeta {
        PublicationMeta {
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            authors: self.authors.clone(),
            summary: self.summary.clone(),
            published: self.published.clone(),
            publisher: self.publisher.clone(),
            language: self.language.clone(),
            identifier: self.identifier.clone(),
            subjects: self.subjects.clone(),
            series_name: self
                .series
                .as_ref()
                .map_or_else(String::new, |series| series.name.clone()),
            series_position: self
                .series
                .as_ref()
                .and_then(|series| series.position.clone())
                .unwrap_or_default(),
            cover: self.cover.clone().unwrap_or_default(),
        }
    }

    /// The link a download should use: safe relations, best format first.
    pub fn download_link(&self) -> Option<&Link> {
        self.formats().into_iter().next()
    }

    /// Every importable download link, best format first, feed order after.
    ///
    /// Only formats the library reads (by media type or address) count;
    /// audio and unrecognized kinds stay out of the pick entirely.
    pub fn formats(&self) -> Vec<&Link> {
        let mut ranked: Vec<(u8, usize, &Link)> = Vec::new();
        for (at, link) in self.links.iter().enumerate() {
            if link.templated || link.href.starts_with('{') {
                continue;
            }
            if !link.rels.iter().any(|rel| is_download_rel(rel)) {
                continue;
            }
            let Some(ext) = ext_of(link) else {
                continue;
            };
            if !FORMATS.contains(&ext.as_str()) {
                continue;
            }
            ranked.push((tier_of(link), at, link));
        }
        ranked.sort_by_key(|(tier, at, _)| (*tier, *at));
        let mut out: Vec<&Link> = Vec::new();
        for (_, _, link) in ranked {
            if out
                .iter()
                .any(|seen| seen.href == link.href && seen.kind == link.kind)
            {
                continue;
            }
            out.push(link);
        }
        out
    }

    /// The sub-catalog link naming this entry's own page, when it has one.
    ///
    /// Some catalogs list a book by its page alone; opening it shows the
    /// entry with its formats.
    pub fn catalog_link(&self) -> Option<&Link> {
        self.links
            .iter()
            .find(|link| is_catalog_kind(&link.kind) && !link.href.is_empty())
            .or_else(|| {
                self.links
                    .iter()
                    .find(|link| is_feed_kind(&link.kind) && !link.href.is_empty())
            })
    }
}

/// File extensions the library takes in from a catalog.
pub const FORMATS: [&str; 7] = ["epub", "pdf", "cbz", "cb7", "cbr", "txt", "md"];

/// A titled group of publications and navigation cards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// Group title from its link.
    pub title: String,
    /// Publications inside the group.
    pub publications: Vec<Publication>,
    /// Navigation cards inside the group.
    pub navigation: Vec<NavItem>,
}

/// One breadcrumb in the catalog trail: a feed the reader opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crumb {
    /// Feed title, or the catalog name at the root.
    pub title: String,
    /// Feed address; empty at the catalog root.
    pub url: String,
    /// History steps back to this crumb.
    pub back: usize,
    /// Publication open at this crumb, when one is.
    pub pub_key: String,
    /// Feed page this crumb stands on, when the feed numbers them.
    pub page: u32,
}

/// One facet group: its narrowing links under a heading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facet {
    /// Facet group title, when the feed groups its links.
    pub title: String,
    /// The narrowing links.
    pub links: Vec<Link>,
    /// Which link the feed marks chosen, when it marks one.
    pub active: Option<usize>,
}

/// Parses a feed body: Atom XML or OPDS 2.0 JSON by first byte.
pub fn parse_feed(body: &[u8]) -> Option<Feed> {
    let start = body
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(body.len());
    let rest = body.get(start..).unwrap_or_default();
    let rest = rest.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(rest);
    match rest.first() {
        Some(b'<') => atom::parse(rest),
        Some(b'{') => json::parse(rest),
        _ => None,
    }
}

/// The search template an OpenSearch description names, when it names a feed.
pub fn parse_osd_template(body: &[u8]) -> Option<String> {
    let start = body
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(body.len());
    let rest = body.get(start..).unwrap_or_default();
    let rest = rest.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(rest);
    atom::osd_template(rest)
}

/// Resolves `href` against `base`, removing dot segments.
pub fn resolve(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.is_empty() {
        return base.to_owned();
    }
    // An absolute address with its own scheme stands as written:
    // http and data alike, and our own mareader-search results.
    if let Some(end) = href.find(':')
        && let Some(first) = href[..end].chars().next()
        && first.is_ascii_alphabetic()
        && href[..end]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return href.to_owned();
    }
    let Some((scheme, rest)) = base.split_once("://") else {
        return href.to_owned();
    };
    if let Some(stripped) = href.strip_prefix("//") {
        return format!("{scheme}://{stripped}");
    }
    let (authority, base_path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    let (path, suffix) = split_suffix(href);
    let merged = if let Some(stripped) = path.strip_prefix('/') {
        format!("/{stripped}")
    } else {
        let dir_end = base_path.rfind('/').map(|at| at + 1).unwrap_or(0);
        let dir = base_path.get(..dir_end).unwrap_or_default();
        format!("/{dir}{path}")
    };
    format!("{scheme}://{authority}{}{suffix}", normalize_path(&merged))
}

/// Splits a URL reference into path and `?query`/`#fragment` suffix.
fn split_suffix(href: &str) -> (&str, &str) {
    match href.find(['?', '#']) {
        Some(at) => match href.split_at_checked(at) {
            Some((path, suffix)) => (path, suffix),
            None => (href, ""),
        },
        None => (href, ""),
    }
}

/// Removes `.` and `..` segments from an absolute path.
fn normalize_path(path: &str) -> String {
    let trailing = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let mut out = format!("/{}", parts.join("/"));
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// Whether a link only describes an OpenSearch template, naming no feed itself.
fn is_osd(link: &Link) -> bool {
    link.kind.contains("opensearchdescription")
}

/// Expands a search link template for `query`, when it is templated.
pub fn search_href(link: &Link, query: &str) -> Option<String> {
    let encoded = encode_query(query);
    let (mut out, mut rest, mut found) = (String::new(), link.href.as_str(), false);
    while let Some(start) = rest.find('{') {
        let end = rest.get(start..)?.find('}')? + start;
        let inside = rest.get(start + 1..end)?;
        let (op, names) = match inside.chars().next() {
            Some(op @ ('?' | '&' | '/' | '+' | '#' | '.')) => {
                (op, inside.get(1..).unwrap_or_default())
            }
            _ => ('\0', inside),
        };
        out.push_str(rest.get(..start)?);
        // The terms may sit behind other names: {?count,query} searches too.
        if let Some(name) = names
            .split(',')
            .map(str::trim)
            .find(|name| is_terms_name(name))
        {
            found = true;
            out.push_str(&match op {
                '?' => format!("?{name}={encoded}"),
                '&' => format!("&{name}={encoded}"),
                '/' => format!("/{encoded}"),
                '+' | '#' => format!("/{encoded}"),
                _ => encoded.clone(),
            });
        }
        rest = rest.get(end + 1..).unwrap_or_default();
    }
    if !found {
        return None;
    }
    out.push_str(rest);
    Some(tidy_template(out))
}

/// Whether `name` is the placeholder a search query fills.
fn is_terms_name(name: &str) -> bool {
    matches!(name, "searchTerms" | "query" | "search" | "q" | "terms")
}

/// Drops empty parameters left by placeholders a search does not fill.
fn tidy_template(out: String) -> String {
    let Some((head, query)) = out.split_once('?') else {
        return out;
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|param| !param.is_empty() && !param.ends_with('='))
        .collect();
    if kept.is_empty() {
        head.to_owned()
    } else {
        format!("{head}?{}", kept.join("&"))
    }
}

/// The address a search on `link` runs: its template, else a query value.
pub fn search_url(link: &Link, base: &str, query: &str) -> Option<String> {
    if let Some(expanded) = search_href(link, query) {
        return Some(resolve(base, &expanded));
    }
    if link.href.is_empty() || link.templated || is_osd(link) {
        return None;
    }
    let sep = if link.href.contains('?') { '&' } else { '?' };
    Some(resolve(
        base,
        &format!("{}{sep}query={}", link.href, encode_query(query)),
    ))
}

/// The address a searched-here results shelf answers to by memory:
/// no server is asked for it, the crawl's feed is kept under its key.
pub fn deep_search_url(query: &str) -> String {
    format!("mareader-search://{}", encode_query(query))
}

/// Whether `url` is a whole-catalog search shelf, whose feed the crawl
/// builds: it is shown loading, never fetched.
pub fn is_deep_search_url(url: &str) -> bool {
    url.starts_with("mareader-search://")
}

/// Percent-encodes a query value, keeping unreserved characters.
fn encode_query(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for byte in query.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Whether the relation names a free download.
fn is_download_rel(rel: &str) -> bool {
    rel == ACQ_REL
        || rel == "http://opds-spec.org/acquisition/open-access"
        || rel
            .strip_prefix(ACQ_REL)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Query pairs of an address, in order.
fn query_pairs(href: &str) -> Vec<(String, String)> {
    let Some((_, query)) = href.split_once('?') else {
        return Vec::new();
    };
    query
        .split('&')
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The address with one query value set, the rest left alone.
fn with_query_value(href: &str, key: &str, value: &str) -> String {
    let (head, query) = href.split_once('?').unwrap_or((href, ""));
    let mut pairs: Vec<String> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(str::to_owned)
        .collect();
    let mut done = false;
    for pair in &mut pairs {
        if pair.split('=').next().unwrap_or_default() == key {
            *pair = format!("{key}={value}");
            done = true;
        }
    }
    if !done {
        pairs.push(format!("{key}={value}"));
    }
    format!("{head}?{}", pairs.join("&"))
}

/// The media type before any parameters, lowercased.
pub fn media_base(kind: &str) -> String {
    let base = kind.split(';').next().unwrap_or_default();
    base.trim().to_ascii_lowercase()
}

/// Whether a media type names an OPDS feed document.
pub fn is_catalog_kind(kind: &str) -> bool {
    let base = media_base(kind);
    if base == "application/opds+json" {
        return true;
    }
    if base != "application/atom+xml" {
        return false;
    }
    kind.split(';').skip(1).any(|param| {
        let mut pair = param.splitn(2, '=');
        let name = pair.next().unwrap_or_default().trim().to_ascii_lowercase();
        let value = pair.next().unwrap_or_default().trim().trim_matches('"');
        name == "profile" && value.eq_ignore_ascii_case("opds-catalog")
    })
}

/// Whether a media type names a feed document at all, profile or not.
///
/// Catalogs in the wild serve plain `application/atom+xml` navigation
/// links; those still open shelves even without the profile parameter.
pub fn is_feed_kind(kind: &str) -> bool {
    matches!(
        media_base(kind).as_str(),
        "application/atom+xml" | "application/opds+json"
    )
}

/// Whether a navigation link may stand as a shelf.
pub fn shelf_link_ok(href: &str, kind: &str) -> bool {
    !social_host(href) && (kind.trim().is_empty() || is_feed_kind(kind))
}

/// Social hosts whose links ride along in feeds but are not shelves.
fn social_host(href: &str) -> bool {
    let at = href.split('/').nth(2).unwrap_or_default();
    const HOSTS: [&str; 12] = [
        "facebook.",
        "twitter.",
        "x.com",
        "instagram.",
        "youtube.",
        "tiktok.",
        "discord.",
        "reddit.",
        "bsky.app",
        "mastodon.",
        "patreon.",
        "ko-fi.",
    ];
    HOSTS.iter().any(|mark| at.contains(*mark))
}

/// Format tier for a download link; lower downloads first, audio last.
pub const AUDIO_TIER: u8 = 9;

/// The format tier of a link: advanced epub first, then the rest.
pub fn tier_of(link: &Link) -> u8 {
    let base = media_base(&link.kind);
    if base.starts_with("audio/") {
        return AUDIO_TIER;
    }
    match base.as_str() {
        "application/epub+zip" => {
            if advanced_epub(link) {
                0
            } else {
                1
            }
        }
        "application/pdf" => 2,
        "application/x-cbr" | "application/x-cb7" | "application/x-cbz" => 3,
        "application/vnd.comicbook+zip" | "application/vnd.comicbook-rar" => 3,
        "application/vnd.comicbook+tar" => 3,
        "text/plain" | "text/markdown" => 4,
        _ => {
            if base.contains("comicbook") {
                3
            } else {
                AUDIO_TIER
            }
        }
    }
}

/// Whether an epub link names the advanced (EPUB 3) reading of the book.
fn advanced_epub(link: &Link) -> bool {
    let version = link
        .kind
        .split(';')
        .skip(1)
        .filter_map(|param| {
            let mut pair = param.splitn(2, '=');
            let name = pair.next().unwrap_or_default().trim().to_ascii_lowercase();
            let value = pair.next().unwrap_or_default().trim().trim_matches('"');
            (name == "version").then_some(value.to_owned())
        })
        .next()
        .unwrap_or_default();
    if version.starts_with('3') {
        return true;
    }
    let title = link.title.to_ascii_lowercase();
    title.contains("epub3") || title.contains("epub 3") || title.contains("advanced")
}

/// A publication's stable identity: its id, its download address,
/// its own address, then title and author.
pub fn entry_key(publication: &Publication) -> String {
    let id = publication.id.trim();
    if !id.is_empty() {
        return id.to_owned();
    }
    if let Some(link) = publication.download_link() {
        return link.href.clone();
    }
    // Manifest-only entries: the publication's own address is all
    // that distinguishes them, so it keys them.
    if let Some(link) = publication
        .links
        .iter()
        .find(|link| link.rels.iter().any(|rel| rel == "self"))
    {
        return link.href.clone();
    }
    format!(
        "{}|{}",
        publication.title.trim(),
        publication
            .authors
            .first()
            .map_or("", |author| author.trim())
    )
}
/// The file extension a download link points at, by type then URL.
pub fn ext_of(link: &Link) -> Option<String> {
    let by_type = match media_base(&link.kind).as_str() {
        "application/epub+zip" => Some("epub"),
        "application/pdf" => Some("pdf"),
        "application/x-cbr" | "application/vnd.comicbook-rar" => Some("cbr"),
        "application/x-cb7" => Some("cb7"),
        "application/x-cbz" | "application/vnd.comicbook+zip" => Some("cbz"),
        "text/plain" => Some("txt"),
        "text/markdown" => Some("md"),
        "application/x-mobipocket-ebook" => Some("mobi"),
        "application/vnd.amazon.ebook" => Some("azw"),
        "application/x-fictionbook+xml" => Some("fb2"),
        _ => None,
    };
    if let Some(ext) = by_type {
        return Some(ext.to_owned());
    }
    let (path, _) = split_suffix(&link.href);
    let segment = path.rsplit('/').next().unwrap_or_default();
    let ext = segment.rsplit('.').next().unwrap_or_default();
    let ext = ext.to_ascii_lowercase();
    let valid = !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric());
    valid.then_some(ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(href: &str, rel: &str, kind: &str) -> Link {
        Link {
            href: href.to_owned(),
            rels: vec![rel.to_owned()],
            kind: kind.to_owned(),
            title: String::new(),
            templated: href.contains('{'),
        }
    }

    #[test]
    fn resolve_handles_absolute_root_and_relative() {
        let base = "https://EXAMPLE.com/lib/opds/page1?x=1";
        assert_eq!(resolve(base, "https://other.net/a"), "https://other.net/a");
        assert_eq!(resolve(base, "//cdn.net/b"), "https://cdn.net/b");
        assert_eq!(resolve(base, "/rooted"), "https://EXAMPLE.com/rooted");
        assert_eq!(resolve(base, "next"), "https://EXAMPLE.com/lib/opds/next");
        assert_eq!(resolve(base, "../up"), "https://EXAMPLE.com/lib/up");
        assert_eq!(resolve(base, "./dot"), "https://EXAMPLE.com/lib/opds/dot");
        assert_eq!(
            resolve(base, "s?q=1#f"),
            "https://EXAMPLE.com/lib/opds/s?q=1#f"
        );
        assert_eq!(resolve(base, " /abs/../x "), "https://EXAMPLE.com/x");
        assert_eq!(resolve(base, ""), base);
    }

    #[test]
    fn search_href_expands_templates() {
        let templated = |href: &str| Link {
            href: href.to_owned(),
            ..Link::default()
        };
        assert_eq!(
            search_href(&templated("/opds/search{?query}"), "a b&c").as_deref(),
            Some("/opds/search?query=a%20b%26c")
        );
        assert_eq!(
            search_href(&templated("/s/{searchTerms}"), "dune").as_deref(),
            Some("/s/dune")
        );
        assert_eq!(
            search_href(&templated("/s{?q,lang}"), "dune").as_deref(),
            Some("/s?q=dune")
        );
        assert_eq!(search_href(&templated("/plain"), "dune"), None);
        let plain = Link {
            href: "https://EXAMPLE.com/opds/search".to_owned(),
            ..Link::default()
        };
        assert_eq!(
            search_url(&plain, "https://EXAMPLE.com/opds", "a b").as_deref(),
            Some("https://EXAMPLE.com/opds/search?query=a%20b")
        );
        assert_eq!(
            search_url(
                &templated("/opds/search{?query}"),
                "https://EXAMPLE.com/x",
                "dune"
            )
            .as_deref(),
            Some("https://EXAMPLE.com/opds/search?query=dune")
        );
        assert_eq!(
            search_url(&Link::default(), "https://EXAMPLE.com/", "dune"),
            None
        );
    }

    #[test]
    fn search_href_drops_other_placeholders() {
        let templated = |href: &str| Link {
            href: href.to_owned(),
            ..Link::default()
        };
        assert_eq!(
            search_href(
                &templated("/feeds/opds/all?query={searchTerms}&per-page={count}&page={startPage}"),
                "a b"
            )
            .as_deref(),
            Some("/feeds/opds/all?query=a%20b")
        );
        assert_eq!(
            search_href(&templated("/s/{searchTerms}?page={startPage}"), "dune").as_deref(),
            Some("/s/dune")
        );
    }

    #[test]
    fn search_link_prefers_a_feed_template_over_a_description() {
        let feed = Feed {
            links: vec![
                link(
                    "/opensearch.xml",
                    "search",
                    "application/opensearchdescription+xml",
                ),
                link(
                    "/opds/search{?query}",
                    "search",
                    "application/atom+xml;profile=opds-catalog;kind=acquisition",
                ),
            ],
            ..Feed::default()
        };
        assert_eq!(
            feed.search_link().map(|found| found.href.as_str()),
            Some("/opds/search{?query}")
        );
        let described = Feed {
            links: vec![link(
                "/osd-books.xml",
                "search",
                "application/opensearchdescription+xml",
            )],
            ..Feed::default()
        };
        assert!(
            described.search_link().is_none(),
            "a description is not a feed"
        );
        assert_eq!(
            search_url(
                &link(
                    "/osd-books.xml",
                    "search",
                    "application/opensearchdescription+xml"
                ),
                "https://EXAMPLE.com/opds",
                "dune"
            ),
            None
        );
    }

    #[test]
    fn a_description_names_the_search_feed() {
        let xml = br#"<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
            <Url type="application/opensearchdescription+xml" rel="self" template="https://standardebooks.org/opensearch"/>
            <Url type="text/html" template="https://standardebooks.org/ebooks?query={searchTerms}"/>
            <Url type="application/atom+xml" template="https://standardebooks.org/feeds/atom/all?query={searchTerms}&amp;per-page={count}"/>
            <Url type="application/atom+xml;profile=opds-catalog;kind=acquisition" template="https://standardebooks.org/feeds/opds/all?query={searchTerms}&amp;per-page={count}&amp;page={startPage}"/>
        </OpenSearchDescription>"#;
        assert_eq!(
            parse_osd_template(xml).as_deref(),
            Some(
                "https://standardebooks.org/feeds/opds/all?query={searchTerms}&per-page={count}&page={startPage}"
            )
        );
        assert_eq!(parse_osd_template(b"<html>404</html>"), None);
    }

    #[test]
    fn download_pick_prefers_free_epub_over_pdf() {
        let pub_ = Publication {
            links: vec![
                link("/get/pdf/1", ACQ_REL, "application/pdf"),
                link("/get/epub/1", ACQ_REL, "application/epub+zip"),
                link(
                    "/buy/1",
                    "http://opds-spec.org/acquisition/buy",
                    "application/epub+zip",
                ),
            ],
            ..Publication::default()
        };
        assert_eq!(
            pub_.download_link().map(|l| l.href.as_str()),
            Some("/get/epub/1")
        );
        let pub_ = Publication {
            links: vec![
                link("/audio/1", ACQ_REL, "audio/mpeg"),
                link("/txt/1", ACQ_REL, "text/plain"),
            ],
            ..Publication::default()
        };
        assert_eq!(
            pub_.download_link().map(|l| l.href.as_str()),
            Some("/txt/1")
        );
        assert_eq!(
            entry_key(&Publication {
                id: " urn:x ".to_owned(),
                ..Publication::default()
            }),
            "urn:x"
        );
        assert_eq!(entry_key(&pub_), "/txt/1");
        // No id and no download: the publication's own address keys it,
        // so manifest-only entries (Open Library) stay distinct.
        let manifest_only = Publication {
            title: "Orlando".to_owned(),
            links: vec![link(
                "/opds/publications/OL1M",
                "self",
                "application/opds-publication+json",
            )],
            ..Publication::default()
        };
        assert_eq!(entry_key(&manifest_only), "/opds/publications/OL1M");
        let bare = Publication {
            title: "Orlando".to_owned(),
            authors: vec!["Virginia Woolf".to_owned()],
            ..Publication::default()
        };
        assert_eq!(entry_key(&bare), "Orlando|Virginia Woolf");
        assert_eq!(
            ext_of(&link("/x", ACQ_REL, "application/x-cbr")).as_deref(),
            Some("cbr")
        );
        assert_eq!(
            ext_of(&link("/files/Book.PDF?dl=1", ACQ_REL, "")).as_deref(),
            Some("pdf")
        );
        let kindle_only = Publication {
            links: vec![link(
                "/files/book.kf8",
                ACQ_REL,
                "application/x-mobipocket-ebook",
            )],
            ..Publication::default()
        };
        assert_eq!(kindle_only.download_link(), None);
        let mut multi = link("/files/old.epub", ACQ_REL, "application/epub+zip");
        multi.title = "EPUB (older e-readers)".to_owned();
        let mut modern = link("/files/new.epub", ACQ_REL, "application/epub+zip");
        modern.title = "EPUB3 (e-readers)".to_owned();
        let both = Publication {
            links: vec![
                multi,
                link("/files/book.pdf", ACQ_REL, "application/pdf"),
                modern,
            ],
            ..Publication::default()
        };
        let hrefs: Vec<&str> = both
            .formats()
            .iter()
            .map(|link| link.href.as_str())
            .collect();
        assert_eq!(
            hrefs,
            ["/files/new.epub", "/files/old.epub", "/files/book.pdf"]
        );
        let mut paged = link("/next", "next", "application/atom+xml");
        paged.rels = vec!["next".to_owned(), "http://opds-spec.org/page".to_owned()];
        let feed = Feed {
            links: vec![paged],
            ..Feed::default()
        };
        assert!(feed.next_link().is_some());
        assert_eq!(
            resolve("https://lib.example/opds", "data:image/png;base64,AAAA"),
            "data:image/png;base64,AAAA"
        );
    }

    #[test]
    fn catalog_kind_reads_profiles() {
        assert!(is_catalog_kind("application/opds+json"));
        assert!(is_catalog_kind("application/atom+xml;profile=opds-catalog"));
        assert!(is_catalog_kind(
            "application/atom+xml; profile=\"OPDS-Catalog\""
        ));
        assert!(!is_catalog_kind("application/atom+xml"));
        assert!(!is_catalog_kind("application/epub+zip"));
    }

    #[test]
    fn junk_bodies_parse_to_nothing() {
        assert_eq!(parse_feed(b""), None);
        assert_eq!(parse_feed(b"plain text"), None);
        assert_eq!(parse_feed(b"<html><body>x</body></html>"), None);
        assert_eq!(parse_feed(b"{not json"), None);
    }
}
