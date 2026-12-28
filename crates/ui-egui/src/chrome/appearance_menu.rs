//! The Appearance popover: presets, mode and colour, overlay and grain.

use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Id, Layout, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use mareader_appearance::{
    Appearance, BackdropReadability, BaseMode, NoiseMode, OverlayMode, Preset, Rgb, group_presets,
};
use mareader_settings::TextSettings;

use crate::dial_deck::{mode_icon, noise_label, split_summary};
use crate::gpu::Gpu;
use crate::icons::Icon;
use crate::preset_cards::{self, DeleteStyle, Draft, DraftStyle};
use crate::preset_pills;
use crate::shared;
use crate::shared::engine;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};
use mareader_choreo::Ease;
use mareader_engine::command::{Command, Independence};

pub const WIDTH: f32 = 300.0;
/// A slider row's name and value boxes: fixed, so no value widens it.
const NAME_W: f32 = 64.0;
const VALUE_W: f32 = 52.0;
/// A group's fold header.
const HEADER: f32 = 24.0;
/// A sub-group's header sits in from its parent's.
const SUB_INDENT: f32 = 12.0;
/// Grain switched on at zero intensity would read as a dead control.
const INTENSITY_ON: u8 = 25;
/// The tallest the popover grows before it scrolls, as mareader's 32 rem.
pub const MAX_HEIGHT: f32 = 512.0;
/// Kept clear between the popover and the window's foot.
const FOOT_MARGIN: f32 = 16.0;
const SWATCH: f32 = 20.0;
/// Named landmarks on the hue circle, as mareader's.
const HUES: [(u16, &str); 7] = [
    (34, "Sepia"),
    (14, "Rose"),
    (104, "Green"),
    (160, "Mint"),
    (200, "Sky"),
    (240, "Blue"),
    (290, "Violet"),
];
const DRAFT: &str = "appearance-preset-draft";
/// Folded groups, persisted so a fold outlives a restart.
const FOLDS: &str = "appearance-folds";
/// The pinned pane switches' height, measured the frame before.
const FOOTER: &str = "appearance-footer";

/// What the popover reads besides the look it edits.
pub struct MenuContext<'a> {
    pub current: &'a Appearance,
    /// The window accent for the window-owned dim picker.
    pub window_accent: Rgb,
    /// The per-pane modes, while the workspace is split.
    pub independence: Option<Independence>,
    /// Every preset, built-ins first.
    pub presets: &'a [Preset],
    /// The user's own, which can be deleted and name sections.
    pub user: &'a [Preset],
    /// Draws cards as real pages; without it they are flat.
    pub gpu: Option<&'a Gpu>,
    /// The ink dial's value while a book is active; none hides it.
    pub ink: Option<f32>,
    /// Offers the page overlay; the library has no page.
    pub overlay: bool,
    /// A book's quick text dials while one is active; none hides them.
    pub text: Option<QuickText>,
    /// Backdrop pictures to offer: bundled first, then the user's own.
    pub pics: &'a [crate::backdrops::MenuPic],
    /// Which formats stand open, for the backdrop cutout rows.
    pub formats: crate::documents::Formats,
    /// PDF colours is Transparent: its row shows even with no picture.
    pub transparent: bool,
}

use mareader_engine::appearance_menu::{
    QuickText, STRENGTH_ON_HUE, percent_strength, strength_percent,
};

/// Edits a copy and pushes one command when anything changed.
pub fn show(ui: &mut Ui, cx: &MenuContext<'_>, out: &mut Commands) {
    let mut a = *cx.current;
    ui.set_width(WIDTH);
    let mut split = cx.independence;
    let mut text = cx.text;
    // The pane switches stay pinned below, so the scroll gives up their room.
    let footer = match split {
        Some(_) => ui
            .data(|d| d.get_temp::<f32>(Id::unique(FOOTER)))
            .unwrap_or(96.0),
        None => 0.0,
    };
    // The room down to the window's foot holds the body and the switches.
    let room = ui.ctx().content_rect().bottom() - ui.cursor().top() - FOOT_MARGIN;
    let max = (room - footer).clamp(160.0, MAX_HEIGHT);
    // egui caps a popup's first frame; claiming the height lifts it.
    let t = Tokens::get(ui.ctx());
    let body = egui::ScrollArea::vertical()
        .max_height(max)
        .min_scrolled_height(max)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            // A smaller interact height keeps slider knobs in proportion.
            ui.spacing_mut().interact_size.y = 20.0;
            presets_group(ui, cx, &mut a, out);
            ui.separator();
            colour_group(ui, cx, &mut a, out);
            if let Some(q) = &mut text {
                ui.separator();
                text_group(ui, q);
            }
            if cx.overlay {
                ui.separator();
                texture_group(ui, &mut a);
                ui.separator();
                backdrop_group(ui, cx, &mut a, out);
            }
            ui.separator();
            grain_group(ui, &mut a);
        });
    // Rows past the edge fade, so the cut reads as more to scroll.
    shared::scroll_fades(ui, &body, t.surface);
    if let Some(i) = &mut split {
        let top = ui.cursor().top();
        panes(ui, i, cx.overlay, a.backdrop.is_some());
        let height = ui.cursor().top() - top;
        ui.data_mut(|d| d.insert_temp(Id::unique(FOOTER), height));
    }
    if split != cx.independence
        && let Some(i) = split
    {
        out.push(Sent::Engine(Command::SetIndependence(i)));
    }
    if a != *cx.current {
        out.push(Sent::Engine(Command::SetAppearance(a)));
    }
    if text != cx.text
        && let Some(q) = text
    {
        out.push(Sent::Engine(Command::SetQuickText(q)));
    }
}

/// A book's size, spacing and overrides; the rest are in Settings.
fn text_group(ui: &mut Ui, q: &mut QuickText) {
    let summary = format!("{:.0}% · {:.1}×", q.size_pct, q.line_height);
    if !fold(ui, "text", "Text", &summary, 0.0, |_| {}) {
        return;
    }
    let pct = |v: f32| format!("{v:.0}%");
    dial(
        ui,
        "Size",
        &mut q.size_pct,
        TextSettings::SIZE_PCT,
        5.0,
        pct,
    );
    let times = |v: f32| format!("{v:.1}×");
    let lines = &mut q.line_height;
    dial(ui, "Lines", lines, TextSettings::LINE_HEIGHT, 0.1, times);
    let ems = |v: f32| format!("{v:.2}");
    let gaps = &mut q.paragraph_margin;
    dial(ui, "Gaps", gaps, TextSettings::PARAGRAPH, 0.25, ems);
    let hint = "Your fonts and text size for all of a book's text";
    pane_switch(ui, "Override book font", hint, &mut q.override_font);
    let hint = "Your spacing, indent and justification for its paragraphs";
    pane_switch(ui, "Override book layout", hint, &mut q.override_layout);
}

/// Label left, a stepped slider, then its value in a fixed box on the right.
fn dial(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    (lo, hi): (f32, f32),
    step: f32,
    show: impl Fn(f32) -> String,
) {
    ui.horizontal(|ui| {
        let named = name_box(ui, label);
        let gap = ui.spacing().item_spacing.x;
        ui.spacing_mut().slider_width = (ui.available_width() - VALUE_W - gap).max(40.0);
        shared::labelled(ui, named, |ui| {
            let slider = egui::Slider::new(value, lo..=hi).step_by(f64::from(step));
            ui.add(slider.show_value(false));
        });
        value_box(ui, &show(*value));
    });
}

/// The presets, with Save current look on the header.
fn presets_group(ui: &mut Ui, cx: &MenuContext<'_>, a: &mut Appearance, out: &mut Commands) {
    let picked = cx.presets.iter().find(|p| p.appearance == *a);
    let summary = picked.map_or("Unsaved look", |p| p.name.as_str());
    let mut save = false;
    let open = fold(ui, "presets", "Presets", summary, 0.0, |ui| {
        save = shared::small_icon_button(ui, Icon::Plus, "Save current look").clicked();
    });
    if save {
        start_draft(ui.ctx());
        ui.data_mut(|d| d.insert_persisted(fold_id("presets"), true));
    }
    if open || save {
        presets(ui, cx, a, out);
        save_form(ui, cx.user, a, out);
    }
}

/// Base mode, hue, strength and, for a book, its ink.
fn colour_group(ui: &mut Ui, cx: &MenuContext<'_>, a: &mut Appearance, out: &mut Commands) {
    if !fold(
        ui,
        "colour",
        "Mode & colour",
        &colour_summary(a),
        0.0,
        |_| {},
    ) {
        return;
    }
    shared::segments(ui, &mut a.base, &BaseMode::ALL, 4, |b| {
        (Some(mode_icon(b)), b.label())
    });
    hue(ui, a);
    strength(ui, a);
    if let Some(ink) = cx.ink {
        ink_dial(ui, ink, out);
    }
}

/// The page overlay; its dials show once there is a overlay to dial.
fn texture_group(ui: &mut Ui, a: &mut Appearance) {
    let summary = match a.overlay {
        OverlayMode::None => "None".to_owned(),
        m => format!("{} · {}%", m.label(), a.overlay_opacity),
    };
    if !fold(ui, "overlay", "Overlays", &summary, 0.0, |_| {}) {
        return;
    }
    shared::choices(ui, &mut a.overlay, &OverlayMode::ALL, OverlayMode::label, 3);
    if a.overlay != OverlayMode::None {
        slider(ui, "Opacity", &mut a.overlay_opacity, 0..=100);
        slider(ui, "Scale", &mut a.overlay_scale, 25..=400);
    }
}

/// The backdrop picture; its fold starts shut (only sometimes wanted).
fn backdrop_group(ui: &mut Ui, cx: &MenuContext<'_>, a: &mut Appearance, out: &mut Commands) {
    let id = fold_id("backdrop");
    ui.ctx().data_mut(|d| {
        d.get_persisted_mut_or(id, false);
    });
    let summary = crate::backdrops::title(a.backdrop, cx.pics);
    if !fold(ui, "backdrop", "Backdrop", &summary, 0.0, |_| {}) {
        return;
    }
    crate::backdrops::picker(ui, cx.pics, &mut a.backdrop, out, 4, false);
    ui.add_space(2.0);
    let pic = a.backdrop.is_some();
    if pic {
        let hint = "The picture also sits behind bars and panels";
        pane_switch(ui, "Picture behind the interface", hint, &mut a.backdrop_ui);
        ui.horizontal(|ui| {
            ui.label("Dim color");
            shared::dim_swatches(ui, a, cx.window_accent);
        });
        let mut dim = a.backdrop_dim_strength;
        slider_with_name_width(ui, "Dim strength", &mut dim, 0..=100u8, 96.0);
        a.backdrop_dim_strength = dim;
    }
    if pic || cx.transparent {
        ui.label("Readability");
        shared::choices(
            ui,
            &mut a.backdrop_readability,
            &BackdropReadability::ALL,
            |mode| mode.label_for(pic),
            2,
        );
        if a.backdrop_readability == BackdropReadability::Shadow {
            ui.horizontal(|ui| {
                ui.label("Shadow color");
                shared::custom_color_button(ui, &mut a.backdrop_shadow_color);
                for (c, name) in [(Rgb(0, 0, 0), "Black"), (Rgb(255, 255, 255), "White")] {
                    let on = a.backdrop_shadow_color == c;
                    if shared::swatch_dot(ui, crate::theme::color(c), on, true, name, name) {
                        a.backdrop_shadow_color = c;
                    }
                }
            });
        }
        if a.backdrop_readability == BackdropReadability::Stroke {
            ui.horizontal(|ui| {
                ui.label("Stroke color");
                shared::custom_color_button(ui, &mut a.backdrop_stroke_color);
                for (c, name) in [(Rgb(0, 0, 0), "Black"), (Rgb(255, 255, 255), "White")] {
                    let on = a.backdrop_stroke_color == c;
                    if shared::swatch_dot(ui, crate::theme::color(c), on, true, name, name) {
                        a.backdrop_stroke_color = c;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Stroke size");
                for px in [1u8, 2, 3, 4] {
                    ui.selectable_value(&mut a.backdrop_stroke_size, px, px.to_string());
                }
            });
        }
    }
    if cx.transparent {
        if cx.formats.pdf {
            pdf_cutout_switch(ui, a);
        }
        cutout_rows(ui, cx.formats, a);
    }
}

/// Mode 2's PDF pictures switch: cut them out with the glyphs, or solid.
fn pdf_cutout_switch(ui: &mut Ui, a: &mut Appearance) {
    cutout_switch(ui, "PDF", &mut a.cut_pdf_images);
}

/// Per-format cutouts, in Mode 2 over picture or sheet colour.
fn cutout_rows(ui: &mut Ui, formats: crate::documents::Formats, a: &mut Appearance) {
    if formats.epub {
        cutout_switch(ui, "EPUB", &mut a.knock_pictures);
    }
    if formats.comic {
        cutout_switch(ui, "Comic", &mut a.knock_comics);
    }
}

/// One format's cut-out switch: Cut out, or Solid.
fn cutout_switch(ui: &mut Ui, label: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(label);
        for value in [true, false] {
            let text = if value { "Cut out" } else { "Solid" };
            ui.selectable_value(on, value, text);
        }
    });
}

/// Film grain; its intensity shows once the grain is on.
fn grain_group(ui: &mut Ui, a: &mut Appearance) {
    let summary = match a.noise {
        NoiseMode::Off => "Off".to_owned(),
        n => format!("{} · {}%", noise_label(n), a.noise_intensity),
    };
    if !fold(ui, "grain", "Film grain", &summary, 0.0, |_| {}) {
        return;
    }
    let before = a.noise;
    let grain = [NoiseMode::Off, NoiseMode::Static, NoiseMode::Animated];
    shared::segments(ui, &mut a.noise, &grain, 3, |n| (None, noise_label(n)));
    if a.noise != before && a.noise != NoiseMode::Off && a.noise_intensity == 0 {
        a.noise_intensity = INTENSITY_ON;
    }
    if a.noise != NoiseMode::Off {
        slider(ui, "Intensity", &mut a.noise_intensity, 0..=100);
    }
}

/// While split: each pane's own theme and overlay, pinned at the foot.
fn panes(ui: &mut Ui, i: &mut Independence, overlay: bool, pic: bool) {
    let t = Tokens::get(ui.ctx());
    ui.separator();
    ui.spacing_mut().item_spacing.y = 6.0;
    let summary = split_summary(i);
    if fold(ui, "split", "Split view", &summary, 0.0, |_| {}) {
        let hint = "Each pane keeps its own colour; grain stays shared.";
        pane_switch(ui, "Theme per pane", hint, &mut i.themes);
        if overlay {
            let hint = "Each pane keeps its own overlay and dials.";
            pane_switch(ui, "Separate overlay per pane", hint, &mut i.overlays);
            ui.add_enabled_ui(pic, |ui| {
                let was_pics = i.backdrops;
                let hint = "Each pane keeps its own backdrop picture.";
                pane_switch(ui, "Picture per pane", hint, &mut i.backdrops);
                if i.backdrops && !was_pics {
                    i.backdrop_window = false;
                }
            });
            let was_window = i.backdrop_window;
            let hint = "One picture behind the whole window.";
            pane_switch(
                ui,
                "One picture for all panes",
                hint,
                &mut i.backdrop_window,
            );
            if i.backdrop_window && !was_window {
                i.backdrops = false;
            }
        }
        let note = RichText::new("Film grain stays shared.").size(t.text_small);
        ui.label(note.color(t.muted));
    }
}

/// A title on the left, its switch on the right; the hint on hover.
fn pane_switch(ui: &mut Ui, title: &str, hint: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(title).on_hover_text(hint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            shared::switch(ui, on, title).on_hover_text(hint);
        });
    });
}

/// A group's title row; a click folds or unfolds what follows it.
fn fold(
    ui: &mut Ui,
    key: &str,
    title: &str,
    summary: &str,
    indent: f32,
    trailing: impl FnOnce(&mut Ui),
) -> bool {
    let t = Tokens::get(ui.ctx());
    let id = fold_id(key);
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, true));
    let size = vec2(ui.available_width(), HEADER);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    let hot = resp.hovered();
    resp.widget_info(|| WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, title));
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), t.hover);
    }
    // Laid first and later in the pass, the control wins its own clicks.
    let room = rect.shrink2(vec2(2.0, 0.0));
    let layout = Layout::right_to_left(Align::Center);
    let mut right = ui.new_child(UiBuilder::new().max_rect(room).layout(layout));
    trailing(&mut right);
    let used = right.min_rect().width();
    let end = room.right() - if used.is_finite() { used + 6.0 } else { 0.0 };
    let ink = match (hot, indent > 0.0) {
        (false, true) => t.muted,
        _ => t.ink,
    };
    let y = rect.center().y;
    let x = rect.left() + indent;
    let how = engine::follow_bool_with(
        ui.ctx(),
        id,
        open,
        ui.ctx().global_style().animation_time,
        Ease::Out,
    );
    crate::fold::paint_chevron_turn(ui, pos2(x + 8.0, y), how, t.muted);
    let font = FontId::proportional(t.text_small);
    let painter = ui.painter();
    let named = painter.text(
        pos2(x + 18.0, y),
        Align2::LEFT_CENTER,
        title,
        font.clone(),
        ink,
    );
    // The row always tells what the group is set to.
    let width = (end - named.right() - 12.0).max(0.0);
    let galley = preset_cards::elided(ui, summary, font, t.muted, width);
    let size = galley.size();
    painter.galley(pos2(end - size.x, y - size.y / 2.0), galley, t.muted);
    open
}

fn fold_id(key: &str) -> Id {
    Id::unique(FOLDS).with(key)
}

/// Drops a half-typed preset once the popover has closed.
pub fn forget_draft(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Draft>(Id::unique(DRAFT)));
}

/// A row's muted name in its fixed box; returns its id to label by.
fn name_box(ui: &mut Ui, name: &str) -> Id {
    name_box_width(ui, name, NAME_W)
}

fn name_box_width(ui: &mut Ui, name: &str, width: f32) -> Id {
    let t = Tokens::get(ui.ctx());
    let text = egui::Label::new(RichText::new(name).color(t.muted)).truncate();
    // Left-aligned, so every row's name starts on one edge.
    let size = vec2(width, 20.0);
    let layout = Layout::left_to_right(Align::Center);
    let named = ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_size(size);
        ui.add(text).id
    });
    named.inner
}

/// Painted and clipped in a fixed box: a widget here could outgrow it.
fn value_box(ui: &mut Ui, shown: &str) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(VALUE_W, 20.0), Sense::hover());
    let font = FontId::monospace(t.text);
    ui.painter_at(rect).text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        shown,
        font,
        t.ink,
    );
}

/// Label left, slider, then its percent in a fixed box on the right.
fn slider<N: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
) {
    slider_with_name_width(ui, label, value, range, NAME_W);
}

fn slider_with_name_width<N: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    name_w: f32,
) {
    ui.horizontal(|ui| {
        let named = name_box_width(ui, label, name_w);
        let gap = ui.spacing().item_spacing.x;
        ui.spacing_mut().slider_width = (ui.available_width() - VALUE_W - gap).max(40.0);
        shared::labelled(ui, named, |ui| {
            ui.add(egui::Slider::new(value, range).show_value(false));
        });
        value_box(ui, &format!("{:.0}%", value.to_f64()));
    });
}

/// Strength as a share of the whole tint, so all its travel shows.
fn strength(ui: &mut Ui, a: &mut Appearance) {
    let shown = strength_percent(a.tint_strength);
    let mut value = shown;
    slider(ui, "Strength", &mut value, 0..=100);
    if value != shown {
        a.tint_strength = percent_strength(value);
    }
}

/// mareader's text ink intensity: only a book's text takes it.
fn ink_dial(ui: &mut Ui, ink: f32, out: &mut Commands) {
    let (lo, hi) = TextSettings::INK;
    let shown = ink.round().clamp(lo, hi) as u8;
    let mut value = shown;
    slider(ui, "Text ink", &mut value, lo as u8..=hi as u8);
    if value != shown {
        out.push(Sent::Engine(Command::SetInkContrast(f32::from(value))));
    }
}

/// The folded colour group's line, as "Light · Sepia 60%".
fn colour_summary(a: &Appearance) -> String {
    if !a.has_tint() {
        return format!("{} · no tint", a.base.label());
    }
    let landmark = HUES.iter().find(|(h, _)| *h == a.tint_hue);
    let hue = landmark.map_or_else(|| format!("{}°", a.tint_hue), |(_, n)| (*n).to_owned());
    let share = strength_percent(a.tint_strength);
    format!("{} · {hue} {share}%", a.base.label())
}

/// The hue strip in a slider's row, its landmarks spread beneath it.
fn hue(ui: &mut Ui, a: &mut Appearance) {
    let mut changed = false;
    let gap = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        let named = name_box(ui, "Hue");
        let width = ui.available_width() - VALUE_W - gap;
        let strip = shared::labelled(ui, named, |ui| hue_strip(ui, &mut a.tint_hue, width));
        changed |= strip.changed();
        value_box(ui, &format!("{}°", a.tint_hue));
    });
    ui.horizontal(|ui| {
        ui.add_space(NAME_W + gap);
        let width = ui.available_width() - VALUE_W - gap;
        let n = HUES.len() as f32;
        ui.spacing_mut().item_spacing.x = ((width - n * SWATCH) / (n - 1.0)).max(2.0);
        for (h, name) in HUES {
            if hue_swatch(ui, h, name, a.tint_hue == h).clicked() {
                a.tint_hue = h;
                changed = true;
            }
        }
    });
    if changed && a.tint_strength == 0 {
        a.tint_strength = STRENGTH_ON_HUE;
    }
}

/// The swatch hue matches what the tint filter produces (HSL 60 %, 55 %).
fn hue_colour(h: f32) -> Color32 {
    let (s, l) = (0.6, 0.55);
    let c = (1.0 - (2.0 * l - 1.0_f32).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let byte = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(byte(r), byte(g), byte(b))
}

/// Click or drag along the hue circle.
fn hue_strip(ui: &mut Ui, hue: &mut u16, width: f32) -> Response {
    let t = Tokens::get(ui.ctx());
    let size = vec2(width.max(40.0), 18.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let strip = rect.shrink2(vec2(9.0, 3.0));
    if let Some(p) = resp.interact_pointer_pos() {
        let f = ((p.x - strip.left()) / strip.width()).clamp(0.0, 1.0);
        let h = (f * 359.0).round() as u16;
        if h != *hue {
            *hue = h;
            resp.mark_changed();
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    const STEPS: usize = 36;
    let w = strip.width() / STEPS as f32;
    let painter = ui.painter();
    for i in 0..STEPS {
        let seg = Rect::from_min_size(
            pos2(strip.left() + i as f32 * w, strip.top()),
            vec2(w + 0.5, strip.height()),
        );
        painter.rect_filled(seg, CornerRadius::ZERO, hue_colour(i as f32 * 10.0 + 5.0));
    }
    painter.rect_stroke(
        strip,
        CornerRadius::same(3),
        Stroke::new(1.0, t.line),
        StrokeKind::Outside,
    );
    let x = strip.left() + f32::from(*hue) / 359.0 * strip.width();
    let knob = pos2(x, rect.center().y);
    painter.circle(
        knob,
        8.0,
        hue_colour(f32::from(*hue)),
        Stroke::new(2.5, Color32::WHITE),
    );
    painter.circle_stroke(knob, 9.5, Stroke::new(1.0, t.shadow));
    let value = f64::from(*hue);
    resp.widget_info(|| WidgetInfo::slider(true, value, "Hue"));
    resp
}

/// A landmark hue; a ring marks it picked, so the row never shifts.
fn hue_swatch(ui: &mut Ui, h: u16, name: &str, on: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
    let painter = ui.painter();
    let (c, r) = (rect.center(), SWATCH / 2.0);
    painter.circle(
        c,
        r - 2.0,
        hue_colour(f32::from(h)),
        Stroke::new(1.0, t.line),
    );
    if on {
        painter.circle_stroke(c, r, Stroke::new(2.0, t.accent));
    } else if resp.hovered() {
        painter.circle_stroke(c, r, Stroke::new(2.0, t.line));
    }
    let label = format!("{name} hue");
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, &label));
    resp.on_hover_text(name)
}

/// Every preset as a small page; a section folds only beside others.
fn presets(ui: &mut Ui, cx: &MenuContext<'_>, a: &mut Appearance, out: &mut Commands) {
    let groups = group_presets(cx.presets);
    let named = groups.len() > 1;
    for group in groups {
        if named {
            let picked = group.presets.iter().find(|p| p.appearance == *a);
            let summary = match picked {
                Some(p) => p.name.clone(),
                None => format!("{} looks", group.presets.len()),
            };
            let key = format!("preset-group/{}", group.name);
            if !fold(ui, &key, group.name, &summary, SUB_INDENT, |_| {}) {
                continue;
            }
        }
        let t = Tokens::get(ui.ctx());
        let style = preset_pills::PillStyle {
            justify: preset_pills::fixed_group(cx.user, &group.presets),
            ..PILL
        };
        preset_pills::rows(ui, &group.presets, cx.user, a, out, &t, &style);
    }
}

const PILL: preset_pills::PillStyle = preset_pills::PillStyle {
    font: 11.0,
    pad_x: 7.0,
    height: 24.0,
    radius: 12,
    delete: DELETE,
    delete_always: false,
    justify: false,
};

const DELETE: DeleteStyle = DeleteStyle {
    id_salt: "delete-preset",
    offset: Vec2::new(-3.0, 3.0),
    size: 16.0,
    icon_size: 9.0,
    use_paper_fill: false,
    hover_cursor: false,
    tooltip: false,
};

const DRAFT_STYLE: DraftStyle = DraftStyle {
    fill: None,
    radius: 6,
    margin: 8.0,
    button_height: 24.0,
    muted_when_empty: false,
};

/// Opens the naming form; the header's + calls it.
fn start_draft(ctx: &Context) {
    ctx.data_mut(|m| {
        let d = m.get_temp_mut_or_default::<Draft>(Id::unique(DRAFT));
        d.open = true;
        d.focus = true;
    });
}

/// A preset being named: a name, an optional section, Enter or Save.
fn save_form(ui: &mut Ui, user: &[Preset], look: &Appearance, out: &mut Commands) {
    let id = Id::unique(DRAFT);
    let mut d = ui.data(|m| m.get_temp::<Draft>(id)).unwrap_or_default();
    if !d.open {
        return;
    }
    let t = Tokens::get(ui.ctx());
    preset_cards::draft_form(ui, user, look, &mut d, out, &DRAFT_STYLE, &t);
    ui.data_mut(|m| m.insert_temp(id, d));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_runs_round_the_hue_circle() {
        assert_eq!(hue_colour(0.0), hue_colour(360.0));
        let red = hue_colour(0.0);
        assert!(red.r() > red.g() && red.r() > red.b());
        let blue = hue_colour(240.0);
        assert!(blue.b() > blue.r() && blue.b() > blue.g());
    }
}
