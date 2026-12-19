use super::*;

/// The rows down the left: headword, its tags, the answer cut short.
pub(super) fn results_list(
    ui: &mut Ui,
    t: &Tokens,
    list: &[Entry],
    asked: &str,
    chosen: usize,
    reveal: bool,
) -> Option<Act> {
    let mut act = None;
    let body = ScrollArea::vertical()
        .id_salt("dict-results")
        .auto_shrink(false)
        .show(ui, |ui| {
            clear_of_bar(ui);
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut shown: Option<&str> = None;
            for (i, e) in list.iter().enumerate() {
                let near = entry::near(e, asked);
                if near.is_some()
                    && near != shown
                    && let Some(word) = near
                {
                    ui.add_space(8.0);
                    entry::heading(ui, word, t);
                }
                shown = near;
                let r = row(ui, e, i, i == chosen, t);
                if r.clicked() {
                    act = Some(Act::Choose(i));
                }
                if reveal && i == chosen {
                    r.scroll_to_me(None);
                }
            }
        });
    shared::scroll_fades(ui, &body, Tokens::get(ui.ctx()).paper);
    act
}

/// One result: lit when chosen, the whole row a button.
fn row(ui: &mut Ui, e: &Entry, i: usize, on: bool, t: &Tokens) -> Response {
    let bg = ui.painter().add(Shape::Noop);
    let inner = Frame::new()
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            // The headword leads; its part of speech sits at the end.
            ui.horizontal(|ui| {
                let tags = entry::tags(e);
                let first = tags.split(" · ").next().filter(|p| !p.is_empty());
                let tag = first.map(|p| RichText::new(p).italics().size(t.text_small));
                let room = ui.available_width() - if tag.is_some() { 72.0 } else { 0.0 };
                let lead = Layout::left_to_right(Align::Center);
                ui.allocate_ui_with_layout(vec2(room.max(0.0), 0.0), lead, |ui| {
                    let head = RichText::new(e.asked()).font(theme::medium(t.text));
                    shaped::line(ui, head, t.text, t.ink);
                });
                if let Some(tag) = tag {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(tag.color(t.muted));
                    });
                }
            });
            let size = entry::answer_size(e.answer(), t) * 0.9;
            shaped::line(ui, e.answer(), size, t.muted);
        });
    let rect = inner.response.rect;
    let resp = ui.interact(rect, ui.scope_id().with(("dict-row", i)), Sense::click());
    let lift = engine::follow_bool(ui.ctx(), resp.id, resp.hovered(), 0.1);
    let fill = match on {
        true => t.selected,
        false => t.hover.gamma_multiply(lift),
    };
    ui.painter()
        .set(bg, Shape::rect_filled(rect, t.radius, fill));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let label = format!("{} — {}", e.asked(), e.answer());
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, &label));
    resp
}

/// The chosen entry large, its actions, then the word's other senses.
pub(super) fn full_entry(
    ui: &mut Ui,
    t: &Tokens,
    h: &Answers<'_>,
    chosen: usize,
    asked: &str,
    out: &mut Commands,
) -> Option<Act> {
    let list = &h.reply.entries;
    let e = list.get(chosen)?;
    let mut act = None;
    let body = ScrollArea::vertical()
        .id_salt("dict-entry")
        .auto_shrink(false)
        .show(ui, |ui| {
            clear_of_bar(ui);
            ui.spacing_mut().item_spacing.y = 8.0;
            let word = if e.via.is_some() { asked } else { e.asked() };
            hero(ui, word, (h.voice, &h.asked_in(Some(e))), 30.0, out);
            if e.fit != WordMatch::Exact {
                let note = format!("The nearest entry to “{asked}”");
                ui.label(RichText::new(note).size(t.text_small).color(t.muted));
            }
            crate::dict::sense::tag_row(ui, e, (true, false), t, out);
            ui.add_space(2.0);
            answer_panel(ui, t, e, h, out);
            let languages = [h.asked_in(Some(e)), h.answer_in(e)];
            offers(ui, h.voice, languages.into_iter(), out);
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let copy = Button::image_and_text(Icon::Copy.image(ui, 14.0), "Copy")
                    .image_tint_follows_text_color(true)
                    .corner_radius(t.radius);
                if ui.add(copy).clicked() {
                    ui.ctx().copy_text(e.answer().to_owned());
                    out.push(Sent::Ui(UiCommand::Notify(Toast::info("Copied"))));
                }
                act = look_again(ui, e, t);
            });
            let word = fold(e.asked());
            let others: Vec<(usize, &Entry)> = list
                .iter()
                .enumerate()
                .filter(|(i, o)| *i != chosen && fold(o.asked()) == word)
                .collect();
            if others.is_empty() {
                return;
            }
            ui.add_space(12.0);
            let title = format!("More for “{}”", e.asked());
            let title = RichText::new(title).font(theme::medium(t.text_small));
            ui.label(title.color(t.muted));
            for (i, o) in others {
                let said = look::Said {
                    voice: h.voice,
                    said_in: "",
                    way: h.packs,
                    click: true,
                    at: i,
                };
                if look::sense(ui, o, &said, t, out).clicked() {
                    act = Some(Act::Choose(i));
                }
            }
        });
    shared::scroll_fades(ui, &body, Tokens::get(ui.ctx()).paper);
    act
}

/// The answer on a soft panel, with its voice, romanization and gloss.
fn answer_panel(ui: &mut Ui, t: &Tokens, e: &Entry, h: &Answers<'_>, out: &mut Commands) {
    Frame::new()
        .fill(t.ink.gamma_multiply(0.035))
        .corner_radius(t.radius_lg)
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                let answer_in = h.answer_in(e);
                let speaks = h.voice.can_say(&answer_in) && !e.answer().trim().is_empty();
                let room = ui.available_width() - if speaks { 44.0 } else { 0.0 };
                let lead = Layout::left_to_right(Align::Center).with_main_wrap(true);
                ui.allocate_ui_with_layout(vec2(room.max(40.0), 0.0), lead, |ui| {
                    let size = entry::answer_size(e.answer(), t) * 1.5;
                    shaped::label(ui, e.answer(), size, t.ink);
                });
                if speaks {
                    let right = Layout::right_to_left(Align::Center);
                    let said = (e.answer(), answer_in.as_str());
                    ui.with_layout(right, |ui| look::say(ui, said, h.voice, 32.0, out));
                }
            });
            if let Some(r) = e.romanization.as_deref().filter(|r| !r.is_empty()) {
                shaped::label(ui, r, t.text, t.muted);
            }
            if let Some(said) = &e.ai {
                crate::ai_said::show(ui, ("", &said.synonyms, &said.usages), t);
            }
            if let Some(s) = e.sense.as_deref().filter(|s| !s.is_empty()) {
                if shaped::needs_shaping(s) {
                    shaped::label(ui, s, t.text, t.muted);
                } else {
                    ui.label(RichText::new(s).italics().color(t.muted));
                }
            }
        });
}

/// "Look up ⟨answer⟩", offered when the answer is a word or two.
fn look_again(ui: &mut Ui, e: &Entry, t: &Tokens) -> Option<Act> {
    let answer = e.answer().trim();
    let short = answer.chars().count() <= SHORT && answer.split_whitespace().count() <= 3;
    if !short || answer.is_empty() {
        return None;
    }
    let text = RichText::new(format!("Look up “{answer}”"));
    let button = Button::image_and_text(Icon::Search.image(ui, 14.0), text)
        .image_tint_follows_text_color(true)
        .corner_radius(t.radius)
        .frame_when_inactive(false);
    ui.add(button)
        .clicked()
        .then(|| Act::Search(answer.to_owned()))
}
