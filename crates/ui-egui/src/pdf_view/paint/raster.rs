use egui::{Rect, Ui, Vec2};

use super::*;

pub(super) fn backdrop(cx: &mut ShowContext<'_>, ui: &mut Ui) {
    let view_cx = cx.view_cx;
    let Some(input) = cx.input.as_ref() else {
        return;
    };
    let Some(pass) = cx.pass else {
        return;
    };
    let view = &mut *cx.view;
    let Some(layout) = view.layout.as_ref() else {
        return;
    };
    let frame = cx.frame;
    // A backdrop picture needs its sheet even without blend paper or bands.
    let has_bands = cx.bands.is_some() || view_cx.backdrop.is_some();
    let direct = input.direct;
    let drawn = &mut *cx.drawn;
    // One sheet under every page, so patterns run across seams.
    let anchor = Anchor {
        origin: ui.max_rect().min,
        zoom: layout.zoom(),
    };
    let rect = (frame, view_cx.corner);
    let make =
        |paper: Option<Rgb>, t: &Tokens| backdrop_quad(rect, anchor, (direct, has_bands), paper, t);
    let to = make(view_cx.paper, &input.t);
    let quads = match input.fade {
        None => to.into_iter().collect(),
        Some(fade) => blend_backdrop(make(fade.paper, &fade.t), to, fade.progress),
    };
    let mut quads = quads;
    attach_backdrop(&mut quads, &view_cx.backdrop);
    // Window mode: frame the sheet on the window, not the pane.
    pane_uv(&mut quads, view_cx.backdrop_window.unwrap_or(frame));
    if !quads.is_empty() {
        let shape = PagesCallback::shape(pass.clone(), frame, quads.clone());
        ui.painter().add(shape);
        drawn.extend(quads);
    }
}

/// Coverage under this share of tolerance counts as paper grain, not ink.
const KNOCK_TOLERANCE: f32 = 0.24;

/// Puts the pane's one picture on the sheet quad, under a tone that asks.
fn attach_backdrop(quads: &mut [Quad], image: &Option<Arc<GpuPage>>) {
    for quad in quads {
        if !quad.tone.backdrop {
            continue;
        }
        match image {
            Some(image) => quad.backdrop = Some(Arc::clone(image)),
            None => quad.tone.backdrop = false,
        }
    }
}

/// Knocks a page's whites to transparent; over a picture it rides each
/// page quad so ink can read the pixel behind its glyph. Over a plain
/// sheet the recoloured ink floats on the sheet colour alone, in the
/// plain-ink band: no picture ground to repaint against.
fn attach_knock(
    quads: &mut [Quad],
    image: &Option<Arc<GpuPage>>,
    knock: [f32; 4],
    shadow: [f32; 3],
    stroke: [f32; 4],
) {
    for quad in quads {
        if !quad.tone.backdrop {
            continue;
        }
        let knock = if knock[3] < 0.0 {
            quad.texture
                .as_ref()
                .and_then(|page| page.paper)
                .map_or(knock, |paper| {
                    [paper[0], paper[1], paper[2], -knock[3]]
                })
        } else {
            knock
        };
        match image {
            Some(image) => {
                quad.backdrop = Some(Arc::clone(image));
                quad.tone.shadow = shadow;
                quad.tone.stroke = stroke;
            }
            None => {
                quad.tone.shadow = shadow;
                quad.tone.stroke = stroke;
            }
        }
        // A blank page's raw is white; a raster's is its detected paper.
        quad.knock = if quad.texture.is_some() {
            knock
        } else {
            [1.0, 1.0, 1.0, knock[3]]
        };
    }
}

/// Lets a book page's own alpha through over the sheet, picture unsampled.
fn attach_alpha(
    quads: &mut [Quad],
    image: &Option<Arc<GpuPage>>,
    band: f32,
    shadow_color: [f32; 3],
    stroke: [f32; 4],
    stamp: bool,
) {
    for quad in quads {
        if !quad.tone.backdrop {
            continue;
        }
        if stamp {
            quad.knock = [1.0, 1.0, 1.0, -(band * 2.0 + 1.0)];
            quad.tone.shadow = shadow_color;
            quad.tone.stroke = stroke;
        }
        match image {
            // Alpha kept; the picture rides along for glyph repaint.
            Some(image) => quad.backdrop = Some(Arc::clone(image)),
            None => {
                if quad.knock[3] == 0.0 {
                    quad.tone.backdrop = false;
                }
            }
        }
    }
}

/// Takes the picture off page quads: the sheet behind carries it alone.
fn detach_backdrop(quads: &mut [Quad]) {
    for quad in quads {
        quad.tone.backdrop = false;
    }
}

/// Stamps the readability sentinel without a picture: colour Mode 2 glyphs.
fn stamp_sentinel(quads: &mut [Quad], band: f32, shadow_color: [f32; 3], stroke: [f32; 4]) {
    for quad in quads {
        quad.tone.backdrop = true;
        quad.knock = [1.0, 1.0, 1.0, -(band * 2.0 + 1.0)];
        quad.tone.shadow = shadow_color;
        quad.tone.stroke = stroke;
    }
}

/// Frames a quad's uv on the pane, so the shader samples the sheet behind it.
fn pane_uv(quads: &mut [Quad], frame: Rect) {
    let (w, h) = (frame.width(), frame.height());
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    for quad in quads {
        quad.page_uv = [
            (quad.rect.min.x - frame.min.x) / w,
            (quad.rect.min.y - frame.min.y) / h,
            (quad.rect.max.x - frame.min.x) / w,
            (quad.rect.max.y - frame.min.y) / h,
        ];
    }
}

fn backdrop_quad(
    (frame, corner): (Rect, f32),
    anchor: Anchor,
    (direct, has_bands): (bool, bool),
    blend_paper: Option<Rgb>,
    t: &Tokens,
) -> Option<Quad> {
    // A book or recoloured PDF keeps its own paper across the sheet.
    let white = Rgb(255, 255, 255);
    let paper = match direct {
        true => Some(white),
        false => blend_paper.or(has_bands.then_some(white)),
    }?;
    let tone = t.page.backdrop(paper.to_unit());
    Some(Quad::backdrop(frame, corner, tone, anchor))
}

fn blend_backdrop(from: Option<Quad>, to: Option<Quad>, progress: f32) -> Vec<Quad> {
    match (from, to) {
        (Some(old), Some(mut new)) if old.tone != new.tone => {
            new.tint = fade_tint(progress);
            vec![old, new]
        }
        (Some(old), Some(_)) => vec![old],
        (Some(mut old), None) => {
            old.tint = fade_tint(1.0 - progress);
            vec![old]
        }
        (None, Some(mut new)) => {
            new.tint = fade_tint(progress);
            vec![new]
        }
        (None, None) => Vec::new(),
    }
}

pub(super) fn pages(cx: &mut ShowContext<'_>, ui: &mut Ui, viewport: Rect) {
    let origin = ui.max_rect().min.to_vec2();
    let view = &mut *cx.view;
    let Some(layout) = view.layout.as_ref() else {
        return;
    };
    let shown = layout.visible(viewport);
    cx.paint.shown_pages = shown.clone();
    for page in shown.clone() {
        paint_one(cx, ui, origin, page);
    }
    let frame = cx.frame;
    let view_cx = cx.view_cx;
    let pass = cx.pass;
    let drawn = &mut *cx.drawn;
    cx.paint.paper_at = mareader_pdf::position(cx.paint.sheets.iter().map(|s| {
        let seen = s.shown;
        (s.page, if seen.is_positive() { seen.area() } else { 0.0 })
    }));
    // One callback draws every GPU page, over the shadows.
    for quad in &mut cx.paint.quads {
        quad.round_to(frame, view_cx.corner);
    }
    if let (Some(pass), false) = (pass, cx.paint.quads.is_empty()) {
        let shape = PagesCallback::shape(pass.clone(), ui.clip_rect(), cx.paint.quads.clone());
        ui.painter().add(shape);
        drawn.extend(cx.paint.quads.iter().cloned());
    }
}

fn paint_one(cx: &mut ShowContext<'_>, ui: &mut Ui, origin: Vec2, page: usize) {
    let Some(plan) = plan(cx, page) else {
        return;
    };
    let Some(input) = cx.input.as_ref() else {
        return;
    };
    let (ppp, reflow, t) = (input.ppp, input.reflow, input.t);
    let (urgency, picture_tone, emoji_tone) = (input.urgency, input.picture_tone, input.emoji_tone);
    let fade = input.fade;
    let (view_cx, doc, sizes, bands, frame) = (cx.view_cx, cx.doc, cx.sizes, cx.bands, cx.frame);
    let doc_id = cx.place.doc;
    let view = &mut *cx.view;
    let (pages, demand, texts) = (&mut *cx.pages, &mut *cx.demand, &mut *cx.texts);
    let Some(scroll) = cx.scroll.as_ref() else {
        return;
    };
    let wanted = |page: usize| scroll.landing.as_ref().is_none_or(|r| r.contains(&page));
    let Some(rect) = view.layout.as_ref().and_then(|layout| layout.rect(page)) else {
        return;
    };
    let anchor = Anchor {
        origin: ui.max_rect().min,
        zoom: view.layout.as_ref().map_or(1.0, |layout| layout.zoom()),
    };
    let rect = rect.translate(origin).round_to_pixels(ppp);
    let (rect, clip) = match bands.and_then(|b| b.get(page)) {
        Some(band) => streamed(rect, band, sizes.get(page), anchor.zoom, ppp),
        None => (rect, ui.clip_rect()),
    };
    let clip = clip.intersect(ui.clip_rect());

    let look = pages.lookup(plan.base());
    if wanted(page) && !matches!(look, Lookup::Sharp(_) | Lookup::Failed) {
        demand.push((urgency, plan.base().into()));
    }
    if wanted(page) && !texts.touch(doc_id, page) {
        demand.push((Urgency::Text, Want::Text { doc: doc_id, page }));
    }
    let fixed_page = doc.is_fixed_page(page);
    // Comics knock out unless switched solid over the picture.
    let comic_off = doc.is_comic() && view_cx.backdrop.is_some() && !view_cx.knock_comics;
    let pdf_knock = doc.is_pdf()
        && view_cx.page.blend
        && (!view_cx.pdf_clear(doc.is_pdf()) || view_cx.cut_pdf_images);
    let knock_doc = pdf_knock
        || (doc.is_comic() && view_cx.knock_comics)
        || (fixed_page && view_cx.backdrop.is_some());
    let mut paged = page_tokens(t, input.fixed_tone, fixed_page);
    if (doc.is_pdf() || doc.is_comic()) && !view_cx.page.blend {
        paged.page = PageTone::NONE;
    } else if doc.is_pdf()
        && view_cx.page.blend
        && view_cx.page.pdf_mode == mareader_settings::PaperMode::Transparent
        && pdf_knock
    {
        paged.page.backdrop = true;
    }
    let round = (frame, view_cx.corner);
    let style = (&paged, view_cx.page.shadow && bands.is_none());
    let first = cx.paint.quads.len();
    paint_page(
        ui,
        ((rect, clip), anchor, round),
        look,
        style,
        &mut cx.paint.quads,
    );
    paint_tiles(cx, ui, page, plan, (rect, clip), anchor, paged.page);
    let width = sizes.get(page).map_or(1.0, |s| s.width);
    let (mut media_from, mut emoji_from) = (first, first);
    if reflow && !fixed_page {
        let tones = (picture_tone, emoji_tone);
        media_from = cx.paint.quads.len();
        let dest = (&mut cx.paint.quads, first);
        emoji_from = paint_media(doc, page, (rect, width), dest, tones);
    }
    let before_card = cx.paint.quads.len();
    let overlay = view_cx.ai.overlays.iter().find(|o| o.page == page);
    if let Some(shown) = overlay.and_then(|o| o.card.as_ref()) {
        let tones = (&t, picture_tone, emoji_tone);
        let place = ((rect, clip), anchor);
        page_ai::paint::card(ui, place, shown, tones, &mut cx.paint.quads);
        cx.paint.covered.push(page);
    }
    {
        // Unread paper knocks on local ground; readability rides past 3.5.
        let mode2 = view_cx.page.blend
            && view_cx.page.pdf_mode == mareader_settings::PaperMode::Transparent;
        let band = if view_cx.backdrop.is_some() || mode2 {
            view_cx.backdrop_readability.band()
        } else {
            3.0
        };
        let tol = KNOCK_TOLERANCE + band * 4.0;
        let (reference, tolerance) = match view_cx.knock_paper {
            Some(paper) => (paper.to_unit(), tol),
            None => ([1.0, 1.0, 1.0], -tol),
        };
        let knock = [reference[0], reference[1], reference[2], tolerance];
        let stroke = [
            view_cx.backdrop_stroke_color[0],
            view_cx.backdrop_stroke_color[1],
            view_cx.backdrop_stroke_color[2],
            view_cx.backdrop_stroke_size,
        ];
        // Backdrops knock out; plain books render alpha.
        match (knock_doc, fixed_page || comic_off) {
            (true, _) => {
                attach_knock(
                    &mut cx.paint.quads[first..before_card],
                    &view_cx.backdrop,
                    knock,
                    view_cx.backdrop_shadow_color,
                    stroke,
                );
                pane_uv(
                    &mut cx.paint.quads[first..before_card],
                    view_cx.backdrop_window.unwrap_or(frame),
                );
            }
            (_, true) => {
                if view_cx.backdrop.is_none()
                    && mode2
                    && view_cx.backdrop_readability != BackdropReadability::None
                {
                    stamp_sentinel(
                        &mut cx.paint.quads[first..before_card],
                        band,
                        view_cx.backdrop_shadow_color,
                        stroke,
                    );
                } else {
                    detach_backdrop(&mut cx.paint.quads[first..before_card]);
                }
            }
            _ => {
                let knock_pics = view_cx.knock_pictures
                    && (view_cx.backdrop.is_some() || mode2)
                    && media_from < emoji_from;
                let stamp = view_cx.backdrop.is_some()
                    || view_cx.backdrop_readability != BackdropReadability::None;
                if view_cx.backdrop.is_none()
                    && mode2
                    && view_cx.backdrop_readability != BackdropReadability::None
                {
                    for quad in &mut cx.paint.quads[first..media_from] {
                        quad.tone.backdrop = true;
                    }
                }
                if knock_pics {
                    attach_alpha(
                        &mut cx.paint.quads[first..media_from],
                        &view_cx.backdrop,
                        view_cx.backdrop_readability.band(),
                        view_cx.backdrop_shadow_color,
                        stroke,
                        stamp,
                    );
                    let pics = &mut cx.paint.quads[media_from..emoji_from];
                    for quad in pics.iter_mut() {
                        quad.tone.backdrop = true;
                        if picture_tone == PageTone::NONE {
                            quad.tone.blend = Some(mareader_appearance::Blend::Multiply);
                            quad.tone.paper = reference;
                        }
                    }
                    attach_knock(
                        pics,
                        &view_cx.backdrop,
                        knock,
                        view_cx.backdrop_shadow_color,
                        stroke,
                    );
                } else {
                    attach_alpha(
                        &mut cx.paint.quads[first..before_card],
                        &view_cx.backdrop,
                        view_cx.backdrop_readability.band(),
                        view_cx.backdrop_shadow_color,
                        stroke,
                        stamp,
                    );
                }
                pane_uv(
                    &mut cx.paint.quads[first..before_card],
                    view_cx.backdrop_window.unwrap_or(frame),
                );
            }
        }
    }
    if let Some(fade) = fade {
        let from_page = page_tokens(fade.t, fade.fixed_tone, fixed_page).page;
        let to = (paged.page, picture_tone, emoji_tone);
        let from = (from_page, fade.picture_tone, fade.emoji_tone);
        blend_quads(&mut cx.paint.quads, first, to, from, fade.progress);
    }
    cx.paint.sheets.push(Sheet {
        page,
        rect,
        shown: rect.intersect(clip),
        scale: rect.width() / width,
    });
}

fn plan(cx: &ShowContext<'_>, page: usize) -> Option<Plan> {
    let input = cx.input.as_ref()?;
    let wanted = input.scale;
    let max_side = input.max_side;
    let doc_id = cx.place.doc;
    let doc = cx.doc;
    let sizes = cx.sizes;
    let size = sizes.get(page).copied().unwrap_or(PageSize {
        width: 1.0,
        height: 1.0,
    });
    let long = size.width.max(size.height);
    let cap = Scale::within(doc.fitted_scale(page, max_side / long).unwrap_or(1.0));
    let whole = |scale| PageKey {
        doc: doc_id,
        page,
        scale,
        part: Part::Whole,
        clear: cx.view_cx.pdf_clear(doc.is_pdf()),
    };
    if wanted <= cap {
        return Some(Plan::Whole(whole(wanted)));
    }
    let backdrop = Scale::within((BACKDROP_SIDE / long).min(cap.value()));
    let tiling = Tiling::new(size, wanted.value());
    Some(Plan::Tiled {
        backdrop: whole(backdrop),
        tiling,
        scale: wanted,
    })
}

pub(super) fn key(cx: &ShowContext<'_>, page: usize) -> Option<PageKey> {
    Some(plan(cx, page)?.base())
}

fn paint_tiles(
    cx: &mut ShowContext<'_>,
    ui: &mut Ui,
    page: usize,
    plan: Plan,
    (rect, clip): (Rect, Rect),
    anchor: Anchor,
    tone: PageTone,
) {
    let Plan::Tiled {
        backdrop,
        tiling,
        scale,
    } = plan
    else {
        return;
    };
    let Some(input) = cx.input.as_ref() else {
        return;
    };
    let Some(scroll) = cx.scroll.as_ref() else {
        return;
    };
    let landing = &scroll.landing;
    let wanted = landing.as_ref().is_none_or(|r| r.contains(&page));
    let key = PageKey { scale, ..backdrop };
    let tiles = Tiles {
        page: rect,
        clip,
        anchor,
        tiling,
        key,
    };
    let ask = input.resting && wanted;
    tiles.paint(
        ui,
        &mut *cx.pages,
        ask.then_some((&mut *cx.demand, input.urgency)),
        (&mut cx.paint.quads, tone),
    );
}

fn page_tokens(mut t: Tokens, fixed_tone: PageTone, fixed_page: bool) -> Tokens {
    if fixed_page {
        t.page = fixed_tone;
    }
    t
}

fn paint_media(
    doc: &Document,
    page: usize,
    (rect, width): (Rect, f32),
    (quads, first): (&mut Vec<Quad>, usize),
    (picture_tone, emoji_tone): (PageTone, PageTone),
) -> usize {
    let to_screen = |b: Bounds| {
        let k = rect.width() / width;
        Rect::from_min_max(
            rect.min + vec2(b.x0, b.y0) * k,
            rect.min + vec2(b.x1, b.y1) * k,
        )
    };
    let shown = doc.pictures(page).into_iter().map(to_screen);
    keep_pictures(quads, first, shown, picture_tone);
    let pics_end = quads.len();
    let emojis = doc.emojis(page).into_iter().map(to_screen);
    keep_pictures(quads, first, emojis, emoji_tone);
    pics_end
}

fn fade_tint(progress: f32) -> egui::Color32 {
    let a = (progress.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgba_premultiplied(a, a, a, a)
}

fn blend_quads(
    quads: &mut Vec<Quad>,
    first: usize,
    to: (PageTone, PageTone, PageTone),
    from: (PageTone, PageTone, PageTone),
    progress: f32,
) {
    let map = |tone: PageTone| {
        if tone == to.0 {
            from.0
        } else if tone == to.1 {
            from.1
        } else if tone == to.2 {
            from.2
        } else {
            tone
        }
    };
    if quads
        .get(first..)
        .is_none_or(|tail| tail.iter().all(|q| map(q.tone) == q.tone))
    {
        return;
    }
    let tint = fade_tint(progress);
    let tail = quads.split_off(first);
    for mut q in tail {
        let old_tone = map(q.tone);
        if old_tone != q.tone {
            let mut under = q.clone();
            under.tone = old_tone;
            quads.push(under);
            q.tint = tint;
        }
        quads.push(q);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_appearance::{Appearance, OverlayMode};

    #[test]
    fn a_standalone_book_paints_its_paper_across_the_sheet() {
        let appearance = Appearance {
            overlay: OverlayMode::Paper,
            ..Appearance::default()
        };
        let tokens = Tokens::new(&appearance);
        let mut book = tokens;
        book.page = book.book;
        let frame = Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0));
        let anchor = Anchor {
            origin: Pos2::ZERO,
            zoom: 1.0,
        };
        let quad = backdrop_quad((frame, 0.0), anchor, (true, false), None, &book);
        assert!(
            quad.is_some(),
            "book paper fills the sheet without PDF or bands"
        );
        assert_eq!(
            quad.map(|q| q.tone),
            Some(book.book.backdrop([1.0; 3])),
            "the full-sheet backdrop uses the same book paper and pattern"
        );
    }

    #[test]
    fn missing_picture_knock_keeps_the_plain_sheet_sentinel() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
        let mut quad = Quad::fill(rect, egui::Color32::WHITE);
        quad.tone.backdrop = true;
        attach_knock(
            std::slice::from_mut(&mut quad),
            &None,
            [1.0, 1.0, 1.0, 0.5],
            [0.1, 0.2, 0.3],
            [0.0, 0.0, 0.0, 2.0],
        );
        assert!(quad.backdrop.is_none());
        assert_eq!(quad.knock, [1.0, 1.0, 1.0, 0.5]);

        let mut plain = Quad::fill(rect, egui::Color32::WHITE);
        stamp_sentinel(std::slice::from_mut(&mut plain), 2.0, [0.1; 3], [0.0; 4]);
        assert!(plain.tone.backdrop);
        assert!(plain.backdrop.is_none());
    }

    #[test]
    fn a_window_framed_sheet_samples_its_window_slice() {
        let tokens = Tokens::new(&Appearance::default());
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0));
        let pane = Rect::from_min_size(pos2(800.0, 0.0), vec2(800.0, 900.0));
        let anchor = Anchor {
            origin: Pos2::ZERO,
            zoom: 1.0,
        };
        let mut sheet =
            backdrop_quad((pane, 0.0), anchor, (true, false), None, &tokens).expect("direct sheet");
        pane_uv(std::slice::from_mut(&mut sheet), window);
        assert_eq!(
            sheet.page_uv,
            [0.5, 0.0, 1.0, 1.0],
            "the right pane samples the window picture's right half"
        );
    }
}
