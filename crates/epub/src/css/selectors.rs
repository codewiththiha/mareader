use super::MAX_PARTS;

/// What a compound's attribute test asks.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AttrOp {
    Exists,
    Equals,
    /// `~=`: one of its words.
    Word,
    /// `|=`: equal, or that and a hyphen.
    Dash,
    Prefix,
    Suffix,
    Contains,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AttrTest {
    name: String,
    op: AttrOp,
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pseudo {
    /// `an+b` among element siblings; of its type with `typed`.
    Nth {
        a: i32,
        b: i32,
        typed: bool,
    },
    Root,
    Link,
    Hover,
    Not(Box<Compound>),
    /// Needs what the stream hasn't read yet, or user action.
    Never,
}

/// A box CSS generates for an element, as `::before`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PseudoEl {
    Before,
    After,
    FirstLetter,
    FirstLine,
    Marker,
}

impl PseudoEl {
    fn named(name: &str, legacy: bool) -> Option<Self> {
        match name {
            "before" => Some(Self::Before),
            "after" => Some(Self::After),
            "first-letter" => Some(Self::FirstLetter),
            "first-line" => Some(Self::FirstLine),
            "marker" if !legacy => Some(Self::Marker),
            _ => None,
        }
    }

    pub(super) fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// One compound selector: a tag, id, classes, attributes, pseudo-classes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Compound {
    pub(super) tag: Option<String>,
    pub(super) id: Option<String>,
    pub(super) classes: Vec<String>,
    attrs: Vec<AttrTest>,
    pseudo: Vec<Pseudo>,
    /// Only on the subject; the rule styles that box.
    element: Option<PseudoEl>,
}

impl Compound {
    /// Whether every pseudo-class is one this cascade can match.
    pub(super) fn known(&self) -> bool {
        self.pseudo.iter().all(|p| match p {
            Pseudo::Never => false,
            Pseudo::Not(inner) => inner.known() && !inner.has_hover(),
            _ => true,
        })
    }

    pub(super) fn specificity(&self) -> u32 {
        let not: u32 = (self.pseudo.iter())
            .map(|p| match p {
                Pseudo::Not(c) => c.specificity(),
                _ => 1 << 8,
            })
            .sum();
        let qualifiers = u32::try_from(self.classes.len() + self.attrs.len()).unwrap_or(255);
        (u32::from(self.id.is_some()) << 16)
            + (qualifiers << 8)
            + u32::from(self.tag.is_some())
            + u32::from(self.element.is_some())
            + not
    }

    pub(super) fn has_hover(&self) -> bool {
        self.pseudo.iter().any(|p| matches!(p, Pseudo::Hover))
    }

    fn matches_mode(&self, el: &El, hover: bool) -> bool {
        self.tag.as_ref().is_none_or(|t| *t == el.tag)
            && self.id.as_ref().is_none_or(|id| el.id.as_ref() == Some(id))
            && self.classes.iter().all(|c| el.classes.contains(c))
            && self.attrs.iter().all(|a| a.matches(el))
            && self.pseudo.iter().all(|p| match p {
                Pseudo::Nth { a, b, typed } => {
                    let i = if *typed { el.type_index } else { el.index };
                    nth(*a, *b, i32::try_from(i).unwrap_or(i32::MAX))
                }
                Pseudo::Root => el.tag == "html",
                Pseudo::Link => el.tag == "a" && el.attr("href").is_some(),
                Pseudo::Hover => hover,
                Pseudo::Not(c) => !c.matches_mode(el, hover),
                Pseudo::Never => false,
            })
    }
}

impl AttrTest {
    pub(super) fn matches(&self, el: &El) -> bool {
        let Some(v) = el.attr(&self.name) else {
            return false;
        };
        let want = self.value.as_str();
        match self.op {
            AttrOp::Exists => true,
            AttrOp::Equals => v == want,
            AttrOp::Word => v.split_ascii_whitespace().any(|w| w == want),
            AttrOp::Dash => v == want || v.strip_prefix(want).is_some_and(|r| r.starts_with('-')),
            AttrOp::Prefix => !want.is_empty() && v.starts_with(want),
            AttrOp::Suffix => !want.is_empty() && v.ends_with(want),
            AttrOp::Contains => !want.is_empty() && v.contains(want),
        }
    }
}

/// Whether the `i`th sibling (from 1) is `an+b` for some n ≥ 0.
fn nth(a: i32, b: i32, i: i32) -> bool {
    match a {
        0 => i == b,
        a => {
            let d = i - b;
            d % a == 0 && d / a >= 0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Combinator {
    Descendant,
    Child,
    /// `+`
    Next,
    /// `~`
    Later,
}

/// Compounds from the subject leftward, each with how it joins the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Selector {
    pub(super) parts: Vec<(Compound, Combinator)>,
}

impl Selector {
    pub(super) fn specificity(&self) -> u32 {
        self.parts.iter().map(|(c, _)| c.specificity()).sum()
    }

    /// The generated box it styles, if any.
    pub(super) fn element(&self) -> Option<PseudoEl> {
        self.parts.first().and_then(|(c, _)| c.element)
    }
}

/// An element as selectors see it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct El {
    pub(crate) tag: String,
    pub(crate) id: Option<String>,
    pub(crate) classes: Vec<String>,
    /// Attributes, names lowercase.
    pub(crate) attrs: Vec<(String, String)>,
    /// Its place among its parent's elements, and among those of its tag.
    pub(crate) index: usize,
    pub(crate) type_index: usize,
}

impl El {
    fn attr(&self, name: &str) -> Option<&str> {
        (self.attrs.iter())
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// One element of the path to the subject, with its earlier siblings.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ctx<'a> {
    pub(crate) el: &'a El,
    /// The latest siblings before it, oldest first.
    pub(crate) before: &'a [El],
}

/// A place in the tree: on the path, or the `j`th earlier sibling of one.
#[derive(Clone, Copy)]
enum Pos {
    Path(usize),
    Sibling(usize, usize),
}

fn el_at<'a>(path: &[Ctx<'a>], pos: Pos) -> Option<&'a El> {
    match pos {
        Pos::Path(i) => path.get(i).map(|c| c.el),
        Pos::Sibling(i, j) => path.get(i).and_then(|c| c.before.get(j)),
    }
}

fn parent(pos: Pos) -> Option<Pos> {
    let (Pos::Path(i) | Pos::Sibling(i, _)) = pos;
    i.checked_sub(1).map(Pos::Path)
}

fn previous(path: &[Ctx<'_>], pos: Pos) -> Option<Pos> {
    match pos {
        Pos::Path(i) => {
            let n = path.get(i)?.before.len();
            n.checked_sub(1).map(|j| Pos::Sibling(i, j))
        }
        Pos::Sibling(i, j) => j.checked_sub(1).map(|j| Pos::Sibling(i, j)),
    }
}

fn matches_at(parts: &[(Compound, Combinator)], path: &[Ctx<'_>], pos: Pos, hover: bool) -> bool {
    let Some(((compound, combinator), rest)) = parts.split_first() else {
        return true;
    };
    if !el_at(path, pos).is_some_and(|el| compound.matches_mode(el, hover)) {
        return false;
    }
    if rest.is_empty() {
        return true;
    }
    let step: fn(&[Ctx<'_>], Pos) -> Option<Pos> = match combinator {
        Combinator::Child | Combinator::Descendant => |_, p| parent(p),
        Combinator::Next | Combinator::Later => previous,
    };
    let mut at = step(path, pos);
    while let Some(p) = at {
        if matches_at(rest, path, p, hover) {
            return true;
        }
        if matches!(combinator, Combinator::Child | Combinator::Next) {
            return false;
        }
        at = step(path, p);
    }
    false
}

impl Selector {
    pub(super) fn has_hover(&self) -> bool {
        self.parts.iter().any(|(c, _)| c.has_hover())
    }

    /// Whether it matches the last element of `path`.
    pub(super) fn matches(&self, path: &[Ctx<'_>]) -> bool {
        let Some(last) = path.len().checked_sub(1) else {
            return false;
        };
        matches_at(&self.parts, path, Pos::Path(last), false)
    }

    /// Whether it matches `path` when `:hover` is active.
    pub(super) fn matches_hover(&self, path: &[Ctx<'_>]) -> bool {
        let Some(last) = path.len().checked_sub(1) else {
            return false;
        };
        matches_at(&self.parts, path, Pos::Path(last), true)
    }
}

/// Parses one selector; junk gives `None`.
pub(super) fn parse_selector(s: &str) -> Option<Selector> {
    let s = s.trim();
    if s.is_empty() || s.contains('\\') {
        return None;
    }
    let mut parts: Vec<(Compound, Combinator)> = Vec::new();
    let mut joiner = Combinator::Descendant;
    let mut rest = s;
    loop {
        let (compound, after) = parse_compound(rest)?;
        parts.push((compound, joiner));
        let trimmed = after.trim_start();
        if trimmed.is_empty() {
            break;
        }
        let spaced = trimmed.len() < after.len();
        joiner = match trimmed.chars().next() {
            Some('>') => Combinator::Child,
            Some('+') => Combinator::Next,
            Some('~') => Combinator::Later,
            _ if spaced => Combinator::Descendant,
            _ => return None,
        };
        rest = match joiner {
            Combinator::Descendant => trimmed,
            _ => trimmed.get(1..)?.trim_start(),
        };
        if parts.len() >= MAX_PARTS {
            return None;
        }
    }
    // Only the subject may name a generated box.
    let inner = parts.len().saturating_sub(1);
    if parts.iter().take(inner).any(|(c, _)| c.element.is_some()) {
        return None;
    }
    // Subject first: each part keeps how it joins the one to its left.
    parts.reverse();
    Some(Selector { parts })
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_')
}

/// An identifier at the start of `s`, and what follows.
fn ident(s: &str) -> Option<(&str, &str)> {
    let end = s.find(|c: char| !is_ident(c)).unwrap_or(s.len());
    (end > 0).then(|| s.split_at(end))
}

fn parse_compound(s: &str) -> Option<(Compound, &str)> {
    let mut c = Compound::default();
    let mut rest = s;
    if let Some(after) = rest.strip_prefix('*') {
        rest = after;
    } else if let Some((tag, after)) = ident(rest) {
        // `epub|switch`: namespaces don't matter here.
        let (tag, after) = match after.strip_prefix('|').and_then(ident) {
            Some((local, after)) => (local, after),
            None => (tag, after),
        };
        c.tag = Some(tag.to_ascii_lowercase());
        rest = after;
    }
    let start = rest.len();
    loop {
        if let Some(after) = rest.strip_prefix('#') {
            let (id, after) = ident(after)?;
            c.id = Some(id.to_owned());
            rest = after;
        } else if let Some(after) = rest.strip_prefix('.') {
            let (class, after) = ident(after)?;
            c.classes.push(class.to_owned());
            rest = after;
        } else if let Some(after) = rest.strip_prefix('[') {
            let close = after.find(']')?;
            c.attrs.push(attr_test(after.get(..close)?)?);
            rest = after.get(close + 1..)?;
        } else if let Some(after) = rest.strip_prefix(':') {
            let (legacy, after) = match after.strip_prefix(':') {
                Some(after) => (false, after),
                None => (true, after),
            };
            let (name, after) = ident(after)?;
            let lower = name.to_ascii_lowercase();
            if let Some(element) = PseudoEl::named(&lower, legacy) {
                c.element = Some(element);
                rest = after;
                continue;
            }
            if !legacy || c.element.is_some() {
                return None;
            }
            let (args, after) = match after.strip_prefix('(') {
                Some(inner) => {
                    let close = inner.find(')')?;
                    (Some(inner.get(..close)?), inner.get(close + 1..)?)
                }
                None => (None, after),
            };
            c.pseudo.push(pseudo(&name.to_ascii_lowercase(), args)?);
            rest = after;
        } else {
            break;
        }
    }
    let empty = c.tag.is_none() && rest.len() == start && !s.starts_with('*');
    (!empty).then_some((c, rest))
}

fn attr_test(inner: &str) -> Option<AttrTest> {
    let ops = [
        ("~=", AttrOp::Word),
        ("|=", AttrOp::Dash),
        ("^=", AttrOp::Prefix),
        ("$=", AttrOp::Suffix),
        ("*=", AttrOp::Contains),
        ("=", AttrOp::Equals),
    ];
    let found = ops
        .iter()
        .filter_map(|(sym, op)| inner.find(sym).map(|at| (at, *sym, op.clone())))
        .min_by_key(|(at, _, _)| *at);
    let (name, op, value) = match found {
        Some((at, sym, op)) => {
            let value = inner.get(at + sym.len()..)?.trim();
            let value = value.trim_end_matches([' ', 'i', 'I']).trim();
            (inner.get(..at)?, op, value.trim_matches(['"', '\'']))
        }
        None => (inner, AttrOp::Exists, ""),
    };
    // `epub|type` names the attribute `epub:type`.
    let name = name.trim().replace('|', ":").to_ascii_lowercase();
    let name = name.trim_start_matches(':').to_owned();
    (!name.is_empty()).then(|| AttrTest {
        name,
        op,
        value: value.to_owned(),
    })
}

/// A pseudo-class; pseudo-elements, written with one colon too, give none.
fn pseudo(name: &str, args: Option<&str>) -> Option<Pseudo> {
    let nth_args = |typed| {
        let (a, b) = an_b(args?)?;
        Some(Pseudo::Nth { a, b, typed })
    };
    match name {
        "before" | "after" | "first-line" | "first-letter" | "selection" | "marker" => None,
        "first-child" => Some(Pseudo::Nth {
            a: 0,
            b: 1,
            typed: false,
        }),
        "first-of-type" => Some(Pseudo::Nth {
            a: 0,
            b: 1,
            typed: true,
        }),
        "nth-child" => nth_args(false),
        "nth-of-type" => nth_args(true),
        "root" => Some(Pseudo::Root),
        "link" | "any-link" => Some(Pseudo::Link),
        "hover" | "focus" | "focus-visible" | "active" => Some(Pseudo::Hover),
        "not" => {
            let (inner, rest) = parse_compound(args?.trim())?;
            rest.trim().is_empty().then(|| Pseudo::Not(Box::new(inner)))
        }
        _ => Some(Pseudo::Never),
    }
}

/// `odd`, `even`, `3`, `n`, `-n+3`, `2n+1` as a and b.
fn an_b(s: &str) -> Option<(i32, i32)> {
    let s: String = s
        .split_ascii_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    match s.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    let Some((a, b)) = s.split_once('n') else {
        return Some((0, s.parse().ok()?));
    };
    let a = match a {
        "" | "+" => 1,
        "-" => -1,
        a => a.parse().ok()?,
    };
    let b = match b {
        "" => 0,
        b => b.trim_start_matches('+').parse().ok()?,
    };
    Some((a, b))
}
