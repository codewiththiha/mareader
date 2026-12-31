use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AdaptiveInkCache {
    first: Option<(Rgb, Vec<Rgb>, Rgb)>,
    second: Option<(Rgb, Vec<Rgb>, Rgb)>,
    replace_first: bool,
    #[cfg(test)]
    computations: u32,
}

impl AdaptiveInkCache {
    fn corrected(&mut self, ink: Rgb, paper: Rgb) -> Rgb {
        self.corrected_multi(ink, &[paper])
    }

    fn corrected_multi(&mut self, ink: Rgb, grounds: &[Rgb]) -> Rgb {
        for entry in [&self.first, &self.second].into_iter().flatten() {
            if entry.0 == ink && entry.1.as_slice() == grounds {
                return entry.2;
            }
        }
        let result = mareader_appearance::legible(ink, grounds);
        #[cfg(test)]
        {
            self.computations += 1;
        }
        let entry = Some((ink, grounds.to_vec(), result));
        if self.replace_first {
            self.first = entry;
        } else {
            self.second = entry;
        }
        self.replace_first = !self.replace_first;
        result
    }
}

pub(super) fn run(cx: &mut ShowContext<'_>) {
    prepare(cx);
    refit(cx);
    rebuild(cx);
    reveal(cx);
    finish(cx);
}

fn prepare(cx: &mut ShowContext<'_>) {
    let view = &mut *cx.view;
    let doc = cx.doc;
    let view_cx = cx.view_cx;
    let ctx = &cx.ctx;
    let now = cx.now;
    let frame = cx.frame;
    let sizes = cx.sizes;
    let bands = cx.bands;
    let Some(ui) = cx.ui.as_deref_mut() else {
        return;
    };
    view.ease = motion::zoom(ctx);
    cx.place.rtl = doc.right_to_left();
    cx.place.lead = doc.lead();
    // A book's vertical strip is a stream: each page cut to its text.
    if ui.rect_contains_pointer(frame) {
        let (factor, pointer) = ctx.input(|i| (i.zoom_delta(), i.pointer.hover_pos()));
        if let (Some(p), true) = (pointer, factor != 1.0) {
            let at = p - frame.min - vec2(0.0, view_cx.top_inset);
            view.zoom.pinch(factor, at, now);
            // A zoom set by hand is measured from the page read.
            view.zoom.fit_page = cx.place.current;
        }
    }
    if std::mem::take(&mut view.fresh) && view.zoom.fit.is_some() {
        view.zoom.fit = Some(view_cx.page.fit);
    }
    // A book's set zoom is its type size: the pane reflows it instead.
    let keep = view_cx.page.auto_resize && !doc.is_reflowable();
    // Remembered on the page it was set on, before a turn moves it.
    let set_on = layout::fit_box(cx.place.mode, sizes, (view.zoom.fit_page, cx.place.lead));
    view.zoom.hold(keep, set_on);
    if let Some(wait) = view.follow_size(cx.place, sizes, keep, now) {
        ctx.request_repaint_after_secs(wait as f32);
    }
    let margin = if cx.place.mode == ViewMode::Horizontal {
        MARGIN
    } else if bands.is_some() {
        // A stream's column never touches the pane's edge.
        view_cx.page.margin.max(MARGIN)
    } else {
        view_cx.page.margin
    };
    let mut room = frame.size() - vec2(2.0 * margin, 2.0 * MARGIN + view_cx.top_inset);
    // The strip fits a page's height alone: it scrolls sideways.
    if cx.place.mode == ViewMode::Horizontal && view.zoom.measure() == Fit::Page {
        room.x = f32::INFINITY;
    }
    if let Some(wait) = view.settle_sheet(sheet_for(view, cx.place, doc, room), now) {
        ctx.request_repaint_after_secs(wait as f32);
    }
    cx.margin = margin;
    cx.room = room;
}

fn refit(cx: &mut ShowContext<'_>) {
    let view = &mut *cx.view;
    let ctx = &cx.ctx;
    let now = cx.now;
    let sizes = cx.sizes;
    let room = cx.room;
    let fit_box = layout::fit_box(cx.place.mode, sizes, (view.zoom.fit_page, cx.place.lead));
    let follow = motion::follow(ctx);
    if let Some(wait) = view
        .zoom
        .refit(fit_box, room, view.layout.is_some(), follow, now)
    {
        ctx.request_repaint_after_secs(wait);
    }
    let (shown, gliding) = view.zoom.advance(now);
    if gliding {
        ctx.request_repaint();
    }
    cx.shown = Some(shown);
    cx.gliding = gliding;
}

fn rebuild(cx: &mut ShowContext<'_>) {
    let view = &mut *cx.view;
    let view_cx = cx.view_cx;
    let frame = cx.frame;
    let sizes = cx.sizes;
    let bands = cx.bands;
    let Some(shown) = cx.shown else {
        return;
    };
    let margin = cx.margin;
    let viewport = frame.size() - vec2(0.0, view_cx.top_inset);
    let inputs = Inputs {
        mode: cx.place.mode,
        frame: frame.size(),
        inset: view_cx.top_inset,
        zoom: shown,
        focus: if cx.place.mode.paged() { view.focus } else { 0 },
        gap: if bands.is_some() {
            0.0
        } else {
            view_cx.page.gap
        },
        margin,
        align: match bands {
            Some(_) => view_cx.page.column,
            None => egui::Align::Center,
        },
        rtl: cx.place.rtl,
        lead: cx.place.lead,
    };
    let rebuilt = view.layout.as_ref().is_none_or(|l| l.inputs != inputs);
    if rebuilt {
        let new = match bands {
            Some(bands) => {
                let cut = |b: &Band| PageSize {
                    width: b.width,
                    height: b.height,
                };
                Layout::new(&bands.iter().map(cut).collect::<Vec<_>>(), inputs)
            }
            None => Layout::new(sizes, inputs),
        };
        match view.layout.take() {
            // Zooms and resizes keep the reading spot in place.
            Some(old) if view.reveal.is_none() && old.inputs.mode == cx.place.mode => {
                let pivot = view.zoom.pivot;
                let pivots = (
                    pivot.unwrap_or(view.viewport / 2.0),
                    pivot.unwrap_or(viewport / 2.0),
                );
                if let Some(to) = hold(&old, &new, view.offset, pivots) {
                    view.scroll_to = Some((to, 2));
                }
            }
            _ => {
                view.reveal.get_or_insert(cx.place.current);
            }
        }
        view.layout = Some(new);
        // Results laid in or out: the strip stays on what was read.
        let keep = view.keep.take();
        let spot = keep.and_then(|(p, at)| view.layout.as_ref()?.place(p, at));
        if let Some(spot) = spot {
            let to = (spot - viewport / 2.0).to_vec2().max(Vec2::ZERO);
            view.reveal = None;
            view.scroll_to = Some((to, 2));
        }
    }
    cx.rebuilt = rebuilt;
    cx.viewport = viewport;
}

fn reveal(cx: &mut ShowContext<'_>) {
    let view = &mut *cx.view;
    let ctx = &cx.ctx;
    let now = cx.now;
    let rebuilt = cx.rebuilt;
    let viewport = cx.viewport;
    if let Some(page) = view.reveal.take()
        && let Some(to) = view.layout.as_ref().and_then(|l| l.reveal(page))
    {
        view.landed_at = None;
        cx.place.landed = (!cx.place.mode.paged()).then_some(page);
        // A strip glides to the page; a new layout or a turn lands there.
        let glide = motion::jump(ctx);
        if !rebuilt && !cx.place.mode.paged() && glide.duration.max > 0.0 {
            let until = now + f64::from(glide.duration.max) + 0.2;
            let end = view.layout.as_ref().map_or(Vec2::ZERO, |l| l.size) - viewport;
            let to = to.min(end.max(Vec2::ZERO));
            // Along the strip it glides with the keys' glide; across, it lands.
            let pick = |v: Vec2| {
                if cx.place.mode == ViewMode::Horizontal {
                    v.x
                } else {
                    v.y
                }
            };
            view.aim = Some(Glide::new(pick(view.offset), pick(to), now, glide));
            view.jump = Some(Jump {
                to,
                started: false,
                until,
            });
        } else {
            view.scroll_to = Some((to, 2));
            view.jump = None;
        }
        view.aimed = view.layout.as_ref().map(|l| (page, l.size));
    }
}

fn finish(cx: &mut ShowContext<'_>) {
    let view = &mut *cx.view;
    let doc = cx.doc;
    let view_cx = cx.view_cx;
    let ctx = &cx.ctx;
    let now = cx.now;
    let frame = cx.frame;
    let Some(ui) = cx.ui.as_deref_mut() else {
        return;
    };
    let viewport = cx.viewport;
    land(view);
    if let Some(wait) = view.zoom.sharpen(now) {
        ctx.request_repaint_after_secs(wait);
    }
    // Keys move along the strip: sideways in the horizontal one.
    let sideways = cx.place.mode == ViewMode::Horizontal;
    let len = if sideways { viewport.x } else { viewport.y };
    // Auto-scroll belongs to the focused pane, as in mareader.
    if !view_cx.active {
        view.drift = None;
    }
    let keyed = keyed_scroll(view, cx.place, ctx, len, now);

    let Some(layout) = &view.layout else {
        return;
    };
    let ppp = ctx.pixels_per_point();
    let wanted = Scale::covering(view.zoom.sharp() * ppp);
    let max_side = ctx.input(|i| i.max_texture_side) as f32;
    view.ppp = ppp;
    view.max_side = max_side;
    // Past the GPU's and hayro's limits, a page is drawn in tiles.
    let resting = now - view.moved_at >= TILE_REST;
    let urgency = if view_cx.active {
        Urgency::ActivePane
    } else {
        Urgency::OtherPane
    };
    let reflow = doc.is_reflowable();
    let pdf = doc.is_pdf();
    let direct = reflow || view_cx.page.pdf_direct(pdf);
    let cache = &mut view.ink_cache;
    let (t, picture_tone, emoji_tone, fixed_tone) = resolve_tones(
        view_cx.tokens,
        view_cx.paper,
        view_cx.backdrop_grounds.as_deref(),
        &view_cx.page,
        reflow,
        pdf,
        cache,
    );
    let fade = view_cx.fade.map(|f| {
        let (t, picture_tone, emoji_tone, fixed_tone) = resolve_tones(
            f.tokens,
            f.paper,
            view_cx.backdrop_grounds.as_deref(),
            &view_cx.page,
            reflow,
            pdf,
            cache,
        );
        FadeTones {
            t,
            fixed_tone,
            picture_tone,
            emoji_tone,
            paper: f.paper,
            progress: f.progress,
        }
    });
    // egui turns a plain wheel sideways only if that's the sole direction.
    let down = cx.place.mode != ViewMode::Horizontal || layout.size.y > frame.height() + 0.5;
    ui.style_mut().always_scroll_the_only_direction = true;
    let viewport = frame.size() - vec2(0.0, view_cx.top_inset);
    cx.input = Some(InputState {
        viewport,
        keyed,
        sideways,
        down,
        ppp,
        scale: wanted,
        max_side,
        resting,
        urgency,
        t,
        fixed_tone,
        reflow,
        direct,
        picture_tone,
        emoji_tone,
        fade,
    });
}

fn resolve_tones(
    mut t: Tokens,
    paper: Option<Rgb>,
    backdrop: Option<&[Rgb]>,
    page: &PageLook,
    reflow: bool,
    pdf: bool,
    cache: &mut AdaptiveInkCache,
) -> (Tokens, PageTone, PageTone, PageTone) {
    // Pictures, emoji and fixed artwork keep their colours unless themed.
    if !reflow && !page.pdf_direct(pdf) && backdrop.is_none() {
        return (t, PageTone::NONE, PageTone::NONE, PageTone::NONE);
    }
    let mut text = t.book.inked(page.ink);
    if reflow {
        // Blend's paper, as the PDF beside it shows it.
        if let Some(raw) = paper {
            text.paper = t.page.apply(raw.to_unit());
        }
    }
    if let Some(ink) = text.ink {
        let ink = Rgb::from_unit(ink);
        // A backdrop forces adaptation, in every format.
        let adapted = match backdrop {
            Some(grounds) if reflow || page.pdf_direct(pdf) => cache.corrected_multi(ink, grounds),
            None if reflow && (paper.is_some() || page.adaptive_ink) => {
                cache.corrected(ink, Rgb::from_unit(text.paper))
            }
            _ => ink,
        };
        text.ink = Some(adapted.to_unit());
    }
    let themed = t.page.for_pictures(&text);
    if reflow || page.pdf_direct(pdf) {
        t.page = text;
    }
    if !reflow {
        return (t, PageTone::NONE, PageTone::NONE, PageTone::NONE);
    }
    let pick = |on: bool| if on { themed } else { PageTone::NONE };
    let (picture, emoji) = (pick(page.theme_pictures), pick(page.theme_emojis));
    // A fixed-layout page is a page like a PDF's: it takes the picture.
    let mut fixed = picture;
    fixed.backdrop = text.backdrop;
    (t, picture, emoji, fixed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_epub_ink_adapts_only_below_contrast_threshold_and_resets() {
        let look = mareader_appearance::Appearance {
            base: mareader_appearance::BaseMode::Dim,
            ..Default::default()
        };
        let tokens = Tokens::new(&look);
        let page = PageLook::default();
        let baseline = tokens.book.ink;
        let mut cache = AdaptiveInkCache::default();
        let (normal, _, _, _) = resolve_tones(tokens, None, None, &page, true, false, &mut cache);
        assert_eq!(normal.page.ink, baseline, "no shared PDF keeps theme ink");

        let (shared, _, _, _) = resolve_tones(
            tokens,
            Some(Rgb(255, 255, 255)),
            None,
            &page,
            true,
            false,
            &mut cache,
        );
        let ink = shared.page.ink.map(Rgb::from_unit).unwrap_or(Rgb(0, 0, 0));
        let paper = Rgb::from_unit(shared.page.paper);
        assert!(ink.contrast(paper) >= 4.5);
        if let Some(ink) = baseline.filter(|ink| Rgb::from_unit(*ink).contrast(paper) >= 4.5) {
            assert_eq!(
                shared.page.ink,
                Some(ink),
                "readable Dim ink stays unchanged"
            );
        }

        let (adapted, _, _, _) = resolve_tones(
            tokens,
            Some(Rgb(0, 0, 0)),
            None,
            &page,
            true,
            false,
            &mut cache,
        );
        let adapted_ink = adapted.page.ink.map(Rgb::from_unit).unwrap_or(Rgb(0, 0, 0));
        let adapted_paper = Rgb::from_unit(adapted.page.paper);
        assert!(adapted_ink.contrast(adapted_paper) >= 4.5);

        let (restored, _, _, _) = resolve_tones(tokens, None, None, &page, true, false, &mut cache);
        assert_eq!(
            restored.page.ink, baseline,
            "theme ink returns when PDF paper ends"
        );
    }

    #[test]
    fn adaptive_ink_cache_reuses_both_current_and_fade_pairs() {
        let ink = Rgb(18, 18, 18);
        let first_paper = Rgb(40, 40, 40);
        let second_paper = Rgb(220, 220, 220);
        let mut cache = AdaptiveInkCache::default();
        let first = cache.corrected(ink, first_paper);
        assert_eq!(cache.computations, 1);
        let second = cache.corrected(ink, second_paper);
        assert_eq!(cache.computations, 2);
        assert_eq!(cache.corrected(ink, first_paper), first);
        assert_eq!(cache.corrected(ink, second_paper), second);
        assert_eq!(cache.computations, 2);
    }

    #[test]
    fn readable_theme_ink_is_unchanged_on_shared_light_paper() {
        let tokens = Tokens::new(&mareader_appearance::Appearance::default());
        let page = PageLook::default();
        let mut cache = AdaptiveInkCache::default();
        let baseline = tokens.book.ink;
        let (shared, _, _, _) = resolve_tones(
            tokens,
            Some(Rgb(255, 255, 255)),
            None,
            &page,
            true,
            false,
            &mut cache,
        );
        let ground = Rgb::from_unit(shared.page.paper);
        let baseline = baseline.map(Rgb::from_unit);
        assert!(baseline.is_some_and(|ink| ink.contrast(ground) >= 4.5));
        assert_eq!(shared.page.ink.map(Rgb::from_unit), baseline);
    }

    #[test]
    fn adaptive_ink_selection_is_opt_in() {
        let look = mareader_appearance::Appearance {
            base: mareader_appearance::BaseMode::Dim,
            ..Default::default()
        };
        let tokens = Tokens::new(&look);
        let mut page = PageLook::default();
        let baseline = tokens.book.ink;
        let mut cache = AdaptiveInkCache::default();
        let (off, _, _, _) = resolve_tones(tokens, None, None, &page, true, false, &mut cache);
        assert_eq!(off.page.ink, baseline);
        page.adaptive_ink = true;
        let (on, _, _, _) = resolve_tones(tokens, None, None, &page, true, false, &mut cache);
        let ink = on.page.ink.map(Rgb::from_unit).unwrap_or(Rgb(0, 0, 0));
        let paper = Rgb::from_unit(on.page.paper);
        assert!(ink.contrast(paper) >= 4.5);
    }

    #[test]
    fn recoloured_pdf_takes_book_paper_and_ink_without_detection() {
        let look = mareader_appearance::Appearance {
            base: mareader_appearance::BaseMode::Dark,
            ..Default::default()
        };
        let tokens = Tokens::new(&look);
        let page = PageLook {
            pdf_mode: PaperMode::Transparent,
            ..Default::default()
        };
        let want = tokens.book.inked(page.ink);
        let mut cache = AdaptiveInkCache::default();
        let detected = Some(Rgb(250, 244, 232));
        let (direct, picture, emoji, fixed) =
            resolve_tones(tokens, detected, None, &page, false, true, &mut cache);
        assert_eq!(direct.page.paper, want.paper);
        assert_eq!(direct.page.ink, want.ink);
        assert_eq!(picture, PageTone::NONE);
        assert_eq!(emoji, PageTone::NONE);
        assert_eq!(fixed, PageTone::NONE);
    }

    #[test]
    fn blended_pdf_and_recoloured_comic_keep_the_filter_tone() {
        let tokens = Tokens::new(&mareader_appearance::Appearance::default());
        let page = PageLook {
            pdf_mode: PaperMode::Immerse,
            ..Default::default()
        };
        let mut cache = AdaptiveInkCache::default();
        let detected = Some(Rgb(250, 244, 232));
        let (pdf, ..) = resolve_tones(tokens, detected, None, &page, false, true, &mut cache);
        assert_eq!(pdf.page, tokens.page);
        let mut look = page;
        look.pdf_mode = PaperMode::Transparent;
        let (comic, ..) = resolve_tones(tokens, detected, None, &look, false, false, &mut cache);
        assert_eq!(comic.page, tokens.page);
    }

    #[test]
    fn backdrop_grounds_force_book_ink_adaptation() {
        let look = mareader_appearance::Appearance {
            base: mareader_appearance::BaseMode::Dim,
            ..Default::default()
        };
        let tokens = Tokens::new(&look);
        let page = PageLook::default();
        let baseline = tokens.book.ink.map(Rgb::from_unit);
        let mut cache = AdaptiveInkCache::default();
        let (plain, ..) = resolve_tones(tokens, None, None, &page, true, false, &mut cache);
        assert_eq!(plain.page.ink, tokens.book.ink);
        let ground = baseline.unwrap_or(Rgb(128, 128, 128));
        let (adapted, ..) = resolve_tones(
            tokens,
            None,
            Some(&[ground]),
            &page,
            true,
            false,
            &mut cache,
        );
        let ink = adapted.page.ink.map(Rgb::from_unit).unwrap_or(Rgb(0, 0, 0));
        assert_ne!(Some(ink), baseline);
        assert!(
            ink.contrast(ground) >= 4.5,
            "contrast {}",
            ink.contrast(ground)
        );
    }

    #[test]
    fn backdrop_grounds_force_recoloured_pdf_ink_adaptation() {
        let look = mareader_appearance::Appearance {
            base: mareader_appearance::BaseMode::Dark,
            ..Default::default()
        };
        let tokens = Tokens::new(&look);
        let page = PageLook {
            pdf_mode: PaperMode::Transparent,
            ..Default::default()
        };
        let baseline = tokens
            .book
            .ink
            .map(Rgb::from_unit)
            .unwrap_or(Rgb(128, 128, 128));
        let mut cache = AdaptiveInkCache::default();
        let (direct, ..) = resolve_tones(
            tokens,
            None,
            Some(&[baseline]),
            &page,
            false,
            true,
            &mut cache,
        );
        let ink = direct.page.ink.map(Rgb::from_unit).unwrap_or(Rgb(0, 0, 0));
        assert_ne!(Some(ink), Some(baseline));
        assert!(
            ink.contrast(baseline) >= 4.5,
            "contrast {}",
            ink.contrast(baseline)
        );
    }

    #[test]
    fn backdrop_keeps_blended_pdf_filter_tone() {
        let tokens = Tokens::new(&mareader_appearance::Appearance::default());
        let page = PageLook {
            pdf_mode: PaperMode::Immerse,
            ..Default::default()
        };
        let mut cache = AdaptiveInkCache::default();
        let grounds = [Rgb(30, 30, 30)];
        let (pdf, ..) = resolve_tones(tokens, None, Some(&grounds), &page, false, true, &mut cache);
        assert_eq!(pdf.page, tokens.page);
    }

    #[test]
    fn corrected_multi_reuses_ground_sets() {
        let ink = Rgb(18, 18, 18);
        let grounds = [Rgb(40, 40, 40), Rgb(220, 220, 220)];
        let mut cache = AdaptiveInkCache::default();
        let first = cache.corrected_multi(ink, &grounds);
        assert_eq!(cache.computations, 1);
        assert_eq!(cache.corrected_multi(ink, &grounds), first);
        assert_eq!(cache.computations, 1);
    }
}
