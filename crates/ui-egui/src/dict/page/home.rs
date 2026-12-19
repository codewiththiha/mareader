use super::*;

pub(super) fn home(
    ui: &mut Ui,
    t: &Tokens,
    ready: Shelf<'_>,
    s: &mut DictionarySettings,
) -> Option<Act> {
    let mut act = None;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space((ui.available_height() * 0.08).max(8.0));
        look::disc(ui, Icon::Dictionary, 56.0, t);
        ui.add_space(4.0);
        let title = RichText::new("Look up any word").font(theme::medium(19.0));
        ui.label(title.color(t.ink));
        ui.label(RichText::new(scope(ready, s)).color(t.muted));
        ui.add_space(4.0);
        let keys: [(&[&str], &str); 3] = [
            (&["↑", "↓"], "choose"),
            (&["Enter"], "keep"),
            (&["Esc"], "clear"),
        ];
        look::keys(ui, &keys, t);
        if s.recent.is_empty() {
            return;
        }
        ui.add_space(20.0);
        let width = ui.available_width().min(440.0);
        ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
            act = recent(ui, t, s);
        });
    });
    act
}

/// The recent searches as chips, under a heading that clears them.
pub(super) fn recent(ui: &mut Ui, t: &Tokens, s: &mut DictionarySettings) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add(Icon::Clock.image(ui, 14.0).tint(t.muted));
        let head = RichText::new("Recent").font(theme::medium(t.text_small));
        ui.label(head.color(t.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clear = RichText::new("Clear").size(t.text_small).color(t.muted);
            let button = Button::new(clear).frame_when_inactive(false);
            if ui.add(button).clicked() {
                s.recent.clear();
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for word in &s.recent {
            let chip = Button::new(RichText::new(word).color(t.ink))
                .corner_radius(CornerRadius::same(255))
                .stroke(Stroke::new(1.0, t.line))
                .fill(t.surface)
                .min_size(vec2(0.0, 28.0));
            let r = ui.add(chip);
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if r.clicked() {
                act = Some(Act::Search(word.clone()));
            }
        }
    });
    act
}

/// "Searching English → Burmese and English → French", or the pair.
fn scope(ready: Shelf<'_>, s: &DictionarySettings) -> String {
    if s.pair {
        let from = s
            .from
            .as_deref()
            .map_or("any language".to_owned(), language);
        let to = s.to.as_deref().map_or("your language".to_owned(), language);
        return format!("Translating from {from} to {to}");
    }
    let labels: Vec<String> = match ready.chosen(s) {
        Some(label) => vec![label],
        None => ready.each().into_iter().map(|(_, label)| label).collect(),
    };
    format!("Searching {}", labels.join(", "))
}

/// Nothing found: other source languages, or every dictionary.
pub(super) fn nothing(
    ui: &mut Ui,
    t: &Tokens,
    asked: &str,
    draft: &mut DictionarySettings,
    ready: Shelf<'_>,
    reply: &Reply,
) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space((ui.available_height() * 0.08).max(8.0));
        look::disc(ui, Icon::Search, 48.0, t);
        let line = format!("Nothing found for “{asked}”.");
        shaped::label(ui, &line, t.text, t.ink);
        let hint = "Check the spelling, or search somewhere else:";
        let others = draft.pair || !draft.langs.is_empty();
        if others {
            ui.label(RichText::new(hint).size(t.text_small).color(t.muted));
        }
        if !draft.pair && !draft.langs.is_empty() && ui.link("Search every dictionary").clicked() {
            draft.langs.clear();
        }
        if !draft.pair {
            return;
        }
        let from = reply.from.as_deref().unwrap_or(HUB);
        let others: Vec<&str> = ready
            .languages()
            .into_iter()
            .filter(|l| *l != from)
            .collect();
        for l in others {
            if ui.link(format!("Search as {}", language(l))).clicked() {
                draft.from = Some(l.to_owned());
                if draft.to.as_deref() == Some(l) {
                    draft.to = None;
                }
            }
        }
    });
}

/// An empty page: icon, title, a line of why, maybe an action.
pub(super) fn empty(
    ui: &mut Ui,
    t: &Tokens,
    title: &str,
    line: &str,
    action: Option<&str>,
) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space((ui.available_height() * 0.25).max(24.0));
        look::disc(ui, Icon::Dictionary, 56.0, t);
        ui.add_space(4.0);
        let title = RichText::new(title).font(theme::medium(17.0));
        ui.label(title.color(t.ink));
        ui.label(RichText::new(line).color(t.muted));
        if let Some(action) = action {
            ui.add_space(6.0);
            let button = shared::primary_button(ui, Some(Icon::Download), action, t.accent, t);
            clicked = ui.add(button.min_size(vec2(0.0, 32.0))).clicked();
        }
    });
    clicked
}
