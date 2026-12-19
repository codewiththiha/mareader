//! Paints both flash-card faces before the card-turn animation.
//!
//! The front is the word and how it sounds; the back sets the meaning in a
//! column with its notes below. Corner labels show deck and card status.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};

use super::{Cards, Faces};
use crate::shared;
use crate::theme::{self, Tokens};

/// The back's steps down: the meaning's size, the notes' change, the gap.
const STEPS: [(f32, f32, f32); 5] = [
    (21.0, 1.0, 12.0),
    (18.0, 0.0, 10.0),
    (16.0, 0.0, 8.0),
    (14.0, -1.0, 7.0),
    (13.0, -1.5, 6.0),
];
/// A card narrower than this keeps smaller margins.
const NARROW: f32 = 320.0;
/// How far a long back's soft edges reach.
const FADE: f32 = 18.0;
/// The speaker's size on the front, and its air from the sound line.
const SPEAK: f32 = 24.0;
const SOUND_GAP: f32 = 10.0;
const SPEAK_GAP: f32 = 8.0;
/// The example's name, over the sentence it was read in.
const EXAMPLE: &str = "Example";

/// A back too long for its card: the text to clip to `window`, the soft
/// edges over it, and how far it scrolls.
pub(super) struct Long {
    pub text: Vec<Shape>,
    pub fade: Vec<Shape>,
    pub window: Rect,
    pub over: f32,
}

/// A piece of a face: its shapes from their own top left, and its size.
#[derive(Default)]
struct Piece {
    shapes: Vec<Shape>,
    width: f32,
    height: f32,
}

impl Piece {
    /// Puts the piece's shapes at `(x, y)`, from the card's middle.
    fn placed(&self, (x, y): (f32, f32), out: &mut Vec<Shape>) {
        let by = vec2(x, y);
        for shape in &self.shapes {
            let mut shape = shape.clone();
            shape.translate(by);
            out.push(shape);
        }
    }
}

/// The back's two parts: the meaning, then its notes.
struct Back {
    hero: Piece,
    notes: Piece,
}

/// The step a card's height is planned for, so its back reads easily.
const EASY: (f32, f32, f32) = (18.0, 0.0, 10.0);

/// The meaning's top edge when it is centred on the card.
fn centred_hero(height: f32) -> f32 {
    -height / 2.0
}

/// How tall a card `width` wide wants to be, for `faces`' back to read easily.
pub fn need(painter: &Painter, t: &Tokens, faces: &Faces, width: f32) -> f32 {
    let (inset, side) = margins(width);
    let (size, notes, gap) = EASY;
    let back = parts(painter, t, faces, (width - 2.0 * side, size, notes));
    let air = if back.notes.height > 0.0 { gap } else { 0.0 };
    let total = back.hero.height + air + back.notes.height;
    total + band_room(t, faces, width) + inset
}

/// The corner pills' inset, and the text's side margin, on a card `width` wide.
fn margins(width: f32) -> (f32, f32) {
    match width < NARROW {
        true => (10.0, 14.0),
        false => (16.0, 28.0),
    }
}

/// How far down the corner pills reach, and a little air below them.
fn band_room(t: &Tokens, faces: &Faces, width: f32) -> f32 {
    let (inset, _) = margins(width);
    let corners = [&faces.badge, &faces.clock, &faces.count];
    let empty = corners.iter().all(|s| s.is_empty());
    let pill = t.text_small * 1.3 + 6.0;
    if empty { inset } else { inset + pill + 4.0 }
}

/// The back of `faces`, in `width` points wide, at `(size, notes)`.
fn parts(
    painter: &Painter,
    t: &Tokens,
    faces: &Faces,
    (width, size, notes): (f32, f32, f32),
) -> Back {
    Back {
        hero: meaning(painter, t, &faces.meaning, width, size),
        notes: notes_col(painter, t, faces, width, notes),
    }
}

/// The meaning, `size` big, wrapped to `width` from its left edge.
fn meaning(painter: &Painter, t: &Tokens, text: &str, width: f32, size: f32) -> Piece {
    let font = theme::medium(size);
    let galley = laid(painter, text, (font, t.ink, false), width);
    let height = galley.rect.height();
    Piece {
        shapes: vec![Shape::galley(Pos2::ZERO, galley, t.ink)],
        width,
        height,
    }
}

/// Whether the back has a column under its meaning: kin, or a sentence.
///
/// A back of one field is only its meaning, so no rule is drawn for it.
fn noted(faces: &Faces) -> bool {
    !faces.synonyms.is_empty() || !faces.usage.is_empty()
}

/// The rule, the word's kind and its kin, and the sentence it was read in.
fn notes_col(painter: &Painter, t: &Tokens, faces: &Faces, width: f32, notes: f32) -> Piece {
    if !noted(faces) {
        return Piece::default();
    }
    let mut out = Vec::new();
    let mut y = 0.0;
    out.push(Shape::rect_filled(
        Rect::from_min_size(Pos2::ZERO, vec2(width, 1.0)),
        0.5,
        t.ink.gamma_multiply(0.16),
    ));
    y += 1.0;
    let chips = chips(painter, t, faces, width, notes);
    if chips.height > 0.0 {
        y += 12.0;
        chips.placed((0.0, y), &mut out);
        y += chips.height;
    }
    let quote = quote(painter, t, &faces.usage, (width, notes));
    if quote.height > 0.0 {
        y += 14.0;
        quote.placed((0.0, y), &mut out);
        y += quote.height;
    }
    Piece {
        shapes: out,
        width,
        height: y,
    }
}

/// The word's kin, named above their pills and wrapped to `width`.
fn chips(painter: &Painter, t: &Tokens, faces: &Faces, width: f32, notes: f32) -> Piece {
    let size = (t.text_small + notes).max(10.0);
    let font = theme::medium(size);
    let all = [(faces.synonyms.as_str(), t.ink)];
    if all.iter().all(|(text, _)| text.is_empty()) {
        return Piece::default();
    }
    let (fill, edge) = match t.dark {
        true => (t.track, None),
        false => (t.card, Some(Stroke::new(1.0, t.line))),
    };
    let mut out = Vec::new();
    // Named, so a row of loose words is not read as the meaning.
    let kin = match faces.synonyms.split(", ").count() {
        1 => "Synonym",
        _ => "Synonyms",
    };
    let named = laid(
        painter,
        kin,
        (theme::medium(size * 0.92), t.muted, false),
        width,
    );
    let mut y = named.rect.height() + 6.0;
    out.push(Shape::galley(Pos2::ZERO, named, t.muted));
    let (mut x, mut high) = (0.0, 0.0);
    for (text, color) in all {
        if text.is_empty() {
            continue;
        }
        let room = (width - 18.0).max(40.0);
        let galley = laid(painter, text, (font.clone(), color, false), room);
        let size = galley.rect.size() + vec2(18.0, 9.0);
        if x > 0.0 && x + size.x > width {
            (x, y) = (0.0, y + high + 6.0);
            high = 0.0;
        }
        let pill = Rect::from_min_size(pos2(x, y), size);
        out.push(Shape::rect_filled(pill, size.y / 2.0, fill));
        if let Some(edge) = edge {
            out.push(Shape::rect_stroke(
                pill,
                size.y / 2.0,
                edge,
                StrokeKind::Inside,
            ));
        }
        let at = pill.min + vec2(9.0, 4.5);
        out.push(Shape::galley(at, galley, color));
        x += size.x + 6.0;
        high = high.max(size.y);
    }
    Piece {
        shapes: out,
        width,
        height: y + high,
    }
}

/// The sentence the word was read in, named above as a soft quote.
fn quote(painter: &Painter, t: &Tokens, usage: &str, (width, notes): (f32, f32)) -> Piece {
    if usage.is_empty() {
        return Piece::default();
    }
    let size = (t.text_small + notes).max(10.0);
    let named = laid(
        painter,
        EXAMPLE,
        (theme::medium(size * 0.92), t.muted, false),
        width,
    );
    let y = named.rect.height() + 5.0;
    let font = FontId::proportional(size);
    let galley = laid(painter, usage, (font, t.muted, true), width);
    let height = galley.rect.height();
    Piece {
        shapes: vec![
            Shape::galley(Pos2::ZERO, named, t.muted),
            Shape::galley(pos2(0.0, y), galley, t.muted),
        ],
        width,
        height: y + height,
    }
}

/// The front's sound line and its speaker, `width` at most, centred.
fn sound(painter: &Painter, t: &Tokens, faces: &Faces) -> Option<(Piece, Rect)> {
    let line = faces.sound.first()?;
    let galley = painter.layout_job(crate::sounds::layout(line, t));
    let centre = (galley.rect.height() - SPEAK).max(0.0) / 2.0;
    let chip = Rect::from_min_size(
        pos2(galley.rect.width() + SPEAK_GAP, centre),
        vec2(SPEAK, SPEAK),
    );
    let height = galley.rect.height().max(SPEAK);
    let mut shapes = vec![Shape::galley(Pos2::ZERO, galley.clone(), t.ink)];
    speaker(t, faces.saying, chip, &mut shapes);
    let width = chip.right();
    Some((
        Piece {
            shapes,
            width,
            height,
        },
        chip,
    ))
}

/// The speaker in `chip`: a circle with a cone and two waves in it.
fn speaker(t: &Tokens, saying: bool, chip: Rect, out: &mut Vec<Shape>) {
    let (fill, tone) = match saying {
        true => (t.accent_soft, t.accent),
        false => (t.track, t.muted),
    };
    let c = chip.center();
    let u = chip.width();
    out.push(Shape::circle_filled(c, chip.width() / 2.0, fill));
    let cone = [
        c + vec2(-0.30, -0.09) * u,
        c + vec2(-0.16, -0.09) * u,
        c + vec2(0.02, -0.25) * u,
        c + vec2(0.02, 0.25) * u,
        c + vec2(-0.16, 0.09) * u,
        c + vec2(-0.30, 0.09) * u,
    ];
    out.push(Shape::convex_polygon(cone.to_vec(), tone, Stroke::NONE));
    for radius in [0.17, 0.28] {
        let arc = (0..=8u8).map(|step| {
            let t = -0.85 + 1.7 * f32::from(step) / 8.0;
            c + vec2(0.04 + radius * t.cos(), radius * t.sin()) * u
        });
        out.push(Shape::line(arc.collect(), Stroke::new(1.2, tone)));
    }
}

impl Cards {
    /// The front: the word, the sound under it, and the corner pills.
    pub(super) fn front(&self, faces: &Faces, out: &mut Vec<Shape>) {
        self.say.set(None);
        let r = self.local();
        let t = &self.t;
        let (_, side) = margins(r.width());
        let room = r.width() - 2.0 * side - 8.0;
        let high = r.height() - 2.0 * band_room(t, faces, r.width());
        let sound = sound(&self.painter, t, faces);
        let below = sound.as_ref().map_or(0.0, |(p, _)| p.height + SOUND_GAP);
        let mut word = self.text(&faces.word, theme::medium(46.0), t.ink, f32::INFINITY);
        let fit = (room / word.rect.width()).min((high - below).max(20.0) / word.rect.height());
        if fit < 1.0 {
            let size = (46.0 * fit).max(14.0);
            word = self.text(&faces.word, theme::medium(size), t.ink, room + 1.0);
        }
        let top = -((word.rect.height() + below) / 2.0);
        out.push(centred(pos2(0.0, top), word.clone(), t.ink));
        let Some((piece, chip)) = sound else {
            self.pills(faces, out, false);
            return;
        };
        let at = (-piece.width / 2.0, top + word.rect.height() + SOUND_GAP);
        piece.placed(at, out);
        self.say.set(Some(chip.translate(vec2(at.0, at.1))));
        self.pills(faces, out, false);
    }

    /// The back; one too long for the card even at the smallest step
    /// scrolls by `scroll` under the pills, its text kept apart to clip.
    pub(super) fn back(&self, faces: &Faces, out: &mut Vec<Shape>, scroll: f32) -> Option<Long> {
        let r = self.local();
        let t = &self.t;
        let (inset, side) = margins(r.width());
        let width = r.width() - 2.0 * side;
        // Corner pills float; the text area spans the card.
        let area = Rect::from_min_max(
            pos2(r.left() + side, r.top() + inset),
            pos2(r.right() - side, r.bottom() - inset),
        );
        let mut chosen = None;
        for &(size, notes, gap) in &STEPS {
            let back = parts(&self.painter, t, faces, (width, size, notes));
            let air = if back.notes.height > 0.0 { gap } else { 0.0 };
            let total = back.hero.height + air + back.notes.height;
            chosen = Some((back, air, total));
            if total <= area.height() {
                break;
            }
        }
        self.pills(faces, out, true);
        let (back, air, total) = chosen?;
        let over = total - area.height();
        let (hero_y, notes_y) = match over > 0.0 {
            true => {
                let top = area.top() - scroll.clamp(0.0, over);
                (top, top + back.hero.height + air)
            }
            // Centre the meaning; keep notes at the bottom.
            false => {
                let notes_y = area.bottom() - back.notes.height;
                (centred_hero(back.hero.height), notes_y)
            }
        };
        let x = area.left();
        let mut text = Vec::new();
        back.hero.placed((x, hero_y), &mut text);
        back.notes.placed((x, notes_y), &mut text);
        if over <= 0.0 {
            out.extend(text);
            return None;
        }
        let fade = self.fades(area, scroll.clamp(0.0, over), over);
        Some(Long {
            text,
            fade,
            window: area,
            over,
        })
    }

    /// Soft edges where a long back's text runs on past `window`.
    fn fades(&self, window: Rect, scroll: f32, over: f32) -> Vec<Shape> {
        shared::edge_fade_shapes(
            window,
            scroll > 0.5,
            scroll < over - 0.5,
            FADE,
            self.t.surface,
        )
    }

    /// The band top right with the word's kind beside it on the back; the
    /// time left top left, which card it is between while there is room.
    fn pills(&self, faces: &Faces, out: &mut Vec<Shape>, kind: bool) {
        let r = self.local();
        let (inset, _) = margins(r.width());
        let t = &self.t;
        let font = theme::medium(t.text_small);
        let mut taken = 2.0 * inset;
        let mut x = r.right() - inset;
        // The word's kind, quietly before the band, on the back alone.
        if kind && !faces.class.is_empty() {
            let galley = self.text(&faces.class, font.clone(), t.muted, f32::INFINITY);
            let width = galley.rect.width();
            taken += width + 10.0;
            let at = pos2(x - width / 2.0, r.top() + inset + 3.0);
            out.push(centred(at, galley, t.muted));
            x -= width + 10.0;
        }
        if !faces.badge.is_empty() {
            let galley = self.text(&faces.badge, font.clone(), t.accent, f32::INFINITY);
            let pill = galley.rect.size() + vec2(14.0, 6.0);
            x -= pill.x;
            taken += pill.x + 6.0;
            let rect = Rect::from_min_size(pos2(x, r.top() + inset), pill);
            out.push(Shape::rect_filled(rect, pill.y / 2.0, t.track));
            let at = pos2(rect.center().x, rect.top() + 3.0);
            out.push(centred(at, galley, t.accent));
        }
        let clock = &faces.clock;
        if !clock.is_empty() {
            let galley = self.text(clock, font.clone(), t.ink, f32::INFINITY);
            let pill = galley.rect.size() + vec2(14.0, 6.0);
            taken += pill.x;
            let at = r.left_top() + vec2(inset, inset);
            let rect = Rect::from_min_size(at, pill);
            out.push(Shape::rect_filled(rect, pill.y / 2.0, t.track));
            let at = pos2(rect.center().x, rect.top() + 3.0);
            out.push(centred(at, galley, t.ink));
        }
        if faces.count.is_empty() {
            return;
        }
        let galley = self.text(&faces.count, font, t.muted, f32::INFINITY);
        if taken + galley.rect.width() + 16.0 <= r.width() {
            out.push(centred(pos2(0.0, r.top() + inset + 3.0), galley, t.muted));
        }
    }

    fn text(&self, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
        styled(&self.painter, text, (font, color, false), width)
    }
}

/// `text` laid out centred, `width` at most, in its font, colour and slant.
fn styled(
    painter: &Painter,
    text: &str,
    (font_id, color, italics): (FontId, Color32, bool),
    width: f32,
) -> Arc<Galley> {
    laid_as(
        painter,
        text,
        (font_id, color, italics),
        width,
        Align::Center,
    )
}

/// `text` laid out from its left edge, `width` at most.
fn laid(
    painter: &Painter,
    text: &str,
    (font_id, color, italics): (FontId, Color32, bool),
    width: f32,
) -> Arc<Galley> {
    laid_as(painter, text, (font_id, color, italics), width, Align::LEFT)
}

fn laid_as(
    painter: &Painter,
    text: &str,
    (font_id, color, italics): (FontId, Color32, bool),
    width: f32,
    halign: Align,
) -> Arc<Galley> {
    let format = TextFormat {
        font_id,
        color,
        italics,
        ..TextFormat::default()
    };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = width;
    job.halign = halign;
    painter.layout_job(job)
}

/// `galley` with its top middle at `top`.
fn centred(top: Pos2, galley: Arc<Galley>, color: Color32) -> Shape {
    let at = pos2(top.x - galley.rect.center().x, top.y - galley.rect.top());
    Shape::galley(at, galley, color)
}

#[cfg(test)]
mod tests {
    use egui::{LayerId, RawInput, Rect, vec2};

    use super::{Cards, Faces, centred_hero, need, noted};
    use crate::theme::{self, Tokens};

    fn cards(width: f32) -> Cards {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        // One frame: the named families must be up before a face is laid out.
        let mut first = ctx.run_ui(RawInput::default(), |_| {});
        first.textures_delta.clear();
        let at = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 300.0));
        Cards {
            painter: egui::Painter::new(ctx.clone(), LayerId::background(), at),
            tess: super::super::tessellator(&ctx),
            size: vec2(width, 300.0),
            depth: width * 3.0,
            t: Tokens::get(&ctx),
            say: std::cell::Cell::new(None),
        }
    }

    fn sounding() -> Faces {
        let line = mareader_engine::sounds::Line {
            tag: "",
            words: vec![vec![mareader_engine::sounds::Beat {
                text: "ɡɔːnt".into(),
                stressed: false,
            }]],
            slashed: true,
            why: None,
        };
        Faces {
            word: "gaunt".into(),
            meaning: "very thin".into(),
            sound: vec![line],
            ..Faces::default()
        }
    }

    #[test]
    fn the_front_offers_a_speaker_only_when_the_word_sounds() {
        let cards = cards(440.0);
        let mut out = Vec::new();
        cards.front(&sounding(), &mut out);
        let say = cards.say.get().expect("a speaker beside the sound");
        let flat = Rect::from_center_size(egui::Pos2::ZERO, vec2(440.0, 300.0));
        assert!(flat.contains_rect(say), "{say:?}");
        let mut quiet = Vec::new();
        cards.front(&Faces::default(), &mut quiet);
        assert!(cards.say.take().is_none(), "nothing to say");
    }

    #[test]
    fn the_meaning_centres_on_the_whole_card() {
        let height = 42.0;
        let top = centred_hero(height);
        assert_eq!(top + height / 2.0, 0.0);
    }

    #[test]
    fn a_back_of_one_field_draws_no_rule() {
        let cards = cards(440.0);
        let t = Tokens::get(cards.painter.ctx());
        let bare = Faces {
            meaning: "very thin".into(),
            ..Faces::default()
        };
        let full = Faces {
            meaning: "very thin".into(),
            synonyms: "lean, spare".into(),
            usage: "A gaunt face.".into(),
            ..Faces::default()
        };
        assert!(!noted(&bare), "the meaning alone keeps no notes column");
        assert!(noted(&full), "kin and an example are notes");
        let (small, tall) = (
            need(&cards.painter, &t, &bare, 440.0),
            need(&cards.painter, &t, &full, 440.0),
        );
        assert!(tall > small, "full {tall} bare {small}");
    }

    #[test]
    fn a_longer_meaning_needs_a_taller_card() {
        let cards = cards(440.0);
        let t = Tokens::get(cards.painter.ctx());
        let short = Faces {
            meaning: "very thin".into(),
            ..Faces::default()
        };
        let long = Faces {
            meaning: "very thin, as from illness or hunger, and drawn about \
                      the eyes and cheeks besides, which is to say the whole \
                      of the face seems to have gone some days without food"
                .into(),
            ..Faces::default()
        };
        let short = need(&cards.painter, &t, &short, 440.0);
        let long = need(&cards.painter, &t, &long, 440.0);
        assert!(long > short, "long {long} short {short}");
    }
}
