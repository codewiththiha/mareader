//! Pinned single- and multi-book reading sessions at the front of Library.

use egui::text::{LayoutJob, TextWrapping};
use egui::{FontId, Id, Rect, Sense, Stroke, StrokeKind, TextFormat, Ui, pos2, vec2};
use mareader_engine::command::Command;
use mareader_engine::history::ReaderSession;
use mareader_library::{Book, Library};

use super::{
    A4, Cx, ROW_GAP, ROW_H, ROW_INSET, backing, card_ring, cover, face, hatch, line, ribbon,
};
use crate::icons::Icon;
use crate::shared::{self, engine};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};

/// One valid pinned recent reading session resolved against `Library`.
pub(super) struct Pinned<'a> {
    pub index: usize,
    pub books: Vec<&'a Book>,
    pub title: String,
    pub detail: String,
    pub badge: Option<String>,
}

/// Resolves up to `limit` valid recent reading sessions for the Library view.
pub(super) fn collect<'a>(
    model: &'a Library,
    sessions: &[ReaderSession],
    limit: u8,
) -> Vec<Pinned<'a>> {
    let cap = usize::from(limit);
    if cap == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cap);
    for (index, session) in sessions.iter().enumerate() {
        if out.len() >= cap {
            break;
        }
        let mut books = Vec::with_capacity(session.panes.len());
        for slot in &session.panes {
            let found = slot
                .doc
                .book
                .and_then(|id| model.book(id))
                .or_else(|| model.book_at(&slot.doc.path).and_then(|id| model.book(id)))
                .filter(|b| !b.missing());
            if let Some(book) = found {
                books.push(book);
            }
        }
        if books.is_empty() {
            continue;
        }
        let (title, detail, badge) = describe(model, &books);
        out.push(Pinned {
            index,
            books,
            title,
            detail,
            badge,
        });
    }
    out
}

fn describe(model: &Library, books: &[&Book]) -> (String, String, Option<String>) {
    if let [book] = books {
        let place = model
            .position(book.id)
            .and_then(|p| (p.pages > 0).then(|| format!("Page {} of {}", p.page + 1, p.pages)));
        let author = book
            .author
            .value
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty());
        let detail = match (place, author) {
            (Some(p), _) => format!("Recent · {p}"),
            (None, Some(a)) => format!("Recent · {a}"),
            (None, None) => "Recent session".to_owned(),
        };
        return (book.title.value.clone(), detail, None);
    }
    let names: Vec<&str> = books.iter().map(|b| b.title.value.as_str()).collect();
    let title = names.join(" · ");
    let n = books.len();
    let badge = format!("{n} panes");
    let detail = format!("Recent · {badge}");
    (title, detail, Some(badge))
}

fn hit(ui: &mut Ui, rect: Rect, pinned: &Pinned<'_>, out: &mut Commands) -> egui::Response {
    let key = ui.id().with(("recent-session", pinned.index));
    let resp = ui.interact(rect, key, Sense::click());
    let label = format!("Recent session: {}", pinned.title);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    if resp.clicked() {
        out.push(Sent::Engine(Command::OpenRecentSession(pinned.index)));
    }
    shared::context_menu(&resp, |ui| menu(ui, pinned.index, out));
    resp
}

fn menu(ui: &mut Ui, index: usize, out: &mut Commands) {
    if shared::menu_row(ui, Icon::Book, "Open session", None, false).clicked() {
        out.push(Sent::Engine(Command::OpenRecentSession(index)));
        ui.close();
    }
    shared::menu_rule(ui);
    if shared::menu_row_danger(ui, Icon::Remove, "Remove from recent").clicked() {
        out.push(Sent::Engine(Command::RemoveRecentSession(index)));
        ui.close();
    }
}

/// Draws a pinned recent reading session card in the Library grid.
pub(super) fn card(ui: &mut Ui, rect: Rect, pinned: &Pinned<'_>, cx: &mut Cx<'_>) {
    let resp = hit(ui, rect, pinned, cx.out);
    let t = cx.t;
    let pad = rect.expand2(vec2(8.0, 8.0));
    let multi = pinned.books.len() > 1;
    let hovered = resp.hovered();
    backing(ui, pad, t.radius_lg, (multi && hovered, false, false), t);
    card_ring(&resp, t);
    let bounds = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width() * A4));
    if let [book] = pinned.books.as_slice() {
        let lift_id = Id::new(("recent-lift", pinned.index));
        let lift = engine::follow_bool(ui.ctx(), lift_id, hovered, 0.12);
        let look = face::Look {
            fit: Some(cx.fit),
            fade: 1.0,
            lift,
        };
        let shown = bounds.translate(vec2(0.0, -3.0 * lift));
        let face_at = face::paint(ui, shown, book, (cx.covers, t), look);
        let done = cx.model.position(book.id).and_then(|p| p.fraction());
        if let Some(done) = done.filter(|d| *d > 0.0) {
            ribbon::ribbon(ui.painter(), face_at, done, t, 1.0);
        }
    } else {
        session_plate(ui, bounds, &pinned.books, cx);
    }
    if let Some(badge) = &pinned.badge {
        paint_badge(ui, bounds, badge, t);
    }
    let p = ui.painter();
    let width = rect.width();
    let mut y = bounds.bottom() + 8.0;
    y += line(
        p,
        &pinned.title,
        theme::medium(13.0),
        t.ink,
        (rect.left(), y),
        width,
    );
    line(
        p,
        &pinned.detail,
        FontId::proportional(12.0),
        t.muted,
        (rect.left(), y + 1.0),
        width,
    );
}

fn session_plate(ui: &Ui, bounds: Rect, books: &[&Book], cx: &mut Cx<'_>) {
    let t = cx.t;
    let radius = t.radius.min(6.0);
    ui.painter().rect_filled(bounds, radius, t.hover);
    let edge = Stroke::new(1.0, t.line);
    ui.painter()
        .rect_stroke(bounds, radius, edge, StrokeKind::Inside);
    let pad = (bounds.width() * 0.07).max(2.0);
    let cell = vec2(
        (bounds.width() - 3.0 * pad) / 2.0,
        (bounds.height() - 3.0 * pad) / 2.0,
    );
    for n in 0..4 {
        let (col, row) = ((n % 2) as f32, (n / 2) as f32);
        let min = bounds.min + vec2(pad + col * (cell.x + pad), pad + row * (cell.y + pad));
        let at = Rect::from_min_size(min, cell);
        match books.get(n) {
            Some(book) => {
                cover(ui, at, book, cx, 1.0, true);
            }
            None => hatch(ui.painter(), at, t),
        }
    }
}

fn paint_badge(ui: &Ui, bounds: Rect, text: &str, t: &Tokens) {
    let p = ui.painter();
    let galley = p.layout_no_wrap(text.to_owned(), theme::medium(10.5), t.ink);
    let size = galley.size() + vec2(10.0, 4.0);
    let chip = Rect::from_min_size(
        pos2(bounds.right() - size.x - 8.0, bounds.top() + 8.0),
        size,
    );
    p.rect_filled(chip, chip.height() / 2.0, t.surface);
    p.rect_stroke(
        chip,
        chip.height() / 2.0,
        Stroke::new(1.0, t.line),
        StrokeKind::Inside,
    );
    p.galley(chip.min + vec2(5.0, 2.0), galley, t.ink);
}

/// Draws a pinned recent reading session row in the Library list.
pub(super) fn row(ui: &mut Ui, pinned: &Pinned<'_>, cx: &mut Cx<'_>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let resp = hit(ui, rect, pinned, cx.out);
    let t = cx.t;
    backing(
        ui,
        rect.shrink2(ROW_GAP),
        t.radius,
        (resp.hovered(), false, false),
        t,
    );
    let thumb = Rect::from_center_size(
        pos2(rect.left() + ROW_INSET + 17.0, rect.center().y),
        vec2(34.0, 34.0 * A4),
    );
    if let [book] = pinned.books.as_slice() {
        cover(ui, thumb, book, cx, 1.0, true);
    } else {
        session_plate(ui, thumb, &pinned.books, cx);
    }
    let p = ui.painter();
    let right = rect.right() - ROW_INSET;
    let tag = pinned.badge.as_deref().unwrap_or("Recent");
    let g_tag = p.layout_no_wrap(tag.to_owned(), FontId::proportional(12.0), t.muted);
    let tag_at = pos2(
        right - g_tag.size().x,
        rect.center().y - g_tag.size().y / 2.0,
    );
    p.galley(tag_at, g_tag, t.muted);

    let x = thumb.right() + 14.0;
    let wide = (right - x - 96.0).max(40.0);
    let trunc = |s: &str, font: FontId, color: egui::Color32| {
        let mut job = LayoutJob::single_section(s.to_owned(), TextFormat::simple(font, color));
        job.wrap = TextWrapping::truncate_at_width(wide);
        p.layout_job(job)
    };
    let g_title = trunc(&pinned.title, theme::medium(14.0), t.ink);
    p.galley(
        pos2(x, rect.center().y - 9.0 - g_title.size().y / 2.0),
        g_title,
        t.ink,
    );
    let g_sub = trunc(&pinned.detail, FontId::proportional(12.0), t.muted);
    p.galley(
        pos2(x, rect.center().y + 10.0 - g_sub.size().y / 2.0),
        g_sub,
        t.muted,
    );
    p.hline(
        rect.x_range().shrink(ROW_INSET),
        rect.bottom(),
        Stroke::new(1.0, t.line),
    );
}
