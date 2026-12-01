use super::*;
use mareader_appearance::{Appearance, BaseMode};

fn old_undo_width(ctx: &Context, t: &Tokens) -> f32 {
    let mut job = LayoutJob::default();
    job.append("Undo", 0.0, TextFormat::simple(medium(ctx, 12.5), t.ink));
    let key = if cfg!(target_os = "macos") {
        "  ⌘Z"
    } else {
        "  Ctrl+Z"
    };
    job.append(
        key,
        0.0,
        TextFormat::simple(FontId::proportional(10.5), t.ink),
    );
    ctx.fonts_mut(|f| f.layout_job(job)).size().x + 22.0
}

#[test]
fn compact_cards_preserve_one_line_messages() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let t = Tokens::new(&Appearance::default());
        let mut toasts = super::super::Toasts::default();
        for message in [
            "Highlights saved",
            "Moved a book to the selected shelf",
            "The library is ready to use again",
            "Copied the text to the clipboard",
        ] {
            for undo in [false, true] {
                let toast = mareader_engine::toast::Toast::info(message);
                let toast = if undo {
                    let action = mareader_engine::study::Action::Restore(Vec::new());
                    toast.undo(mareader_engine::command::Command::Study(action))
                } else {
                    toast
                };
                toasts.push(toast);
                let live = toasts.live.last().unwrap();
                let card = measure(ui.ctx(), live, super::super::WIDTH, &t);
                let mut old = LayoutJob::simple_singleline(
                    message.to_owned(),
                    FontId::proportional(14.0),
                    t.ink,
                );
                old.wrap.max_width = 298.0
                    - if undo {
                        old_undo_width(ui.ctx(), &t)
                    } else {
                        0.0
                    };
                old.wrap.max_rows = 2;
                let old = ui.ctx().fonts_mut(|f| f.layout_job(old));
                if old.rows.len() == 1 {
                    assert_eq!(card.galley.rows.len(), 1, "{message}, undo={undo}");
                }
                assert_eq!(card.height, 44.0);
            }
        }
    });
    output.textures_delta.clear();
    let area = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(900.0, 700.0));
    let bed = super::super::bed(area, 0.0);
    assert_eq!(area.bottom() - bed.bottom(), crate::page_bar::COUNTER_INSET);
    assert_eq!(bed.width(), 320.0);
    assert_eq!(bed.height(), 44.0);
}

#[test]
fn action_buttons_fit_the_compact_card() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let t = Tokens::new(&Appearance::default());
        let mut toasts = super::super::Toasts::default();
        for label in ["Open cards", "Resume", "Undo"] {
            let action = mareader_engine::study::Action::Restore(Vec::new());
            let command = mareader_engine::command::Command::Study(action);
            toasts.push(mareader_engine::toast::Toast::info("A message").action(label, command));
            let live = toasts.live.last().unwrap();
            let card = measure(ui.ctx(), live, super::super::WIDTH, &t);
            let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(320.0, HEIGHT));
            let target = action_at(rect, &card);
            if label == mareader_engine::study_mode::OPEN_CARDS {
                assert_eq!(card.action, ARROW_W);
            } else {
                assert!(card.action > ARROW_W, "{label} should keep its text");
            }
            let shown = action_button(ui, target, live, t.ink).rect;
            assert!(
                target.contains_rect(shown),
                "{label}: {shown:?} exceeds {target:?}"
            );
            assert!(
                rect.contains_rect(shown),
                "{label}: {shown:?} outside {rect:?}"
            );
            assert!(shown.height() <= ACTION_H + 0.1, "{label}: {shown:?}");
        }
    });
    output.textures_delta.clear();
}

#[test]
fn tones_use_distinct_theme_inflected_swatches() {
    let light = Tokens::new(&Appearance::default());
    let sepia = Tokens::new(&Appearance {
        tint_hue: 34,
        tint_strength: 25,
        ..Appearance::default()
    });
    let dark = Tokens::new(&Appearance {
        base: BaseMode::Dark,
        ..Appearance::default()
    });
    let info = look(Tone::Info, &light);
    let warn = look(Tone::Warning, &light);
    let err = look(Tone::Error, &light);
    assert_ne!(info.mark, light.accent);
    assert_ne!(info.listed, light.surface);
    assert_ne!(info.mark, warn.mark);
    assert_ne!(warn.mark, err.mark);
    assert_ne!(info.mark, err.mark);
    assert_ne!(info.listed, look(Tone::Info, &sepia).listed);
    let mid = light.toward(&dark, 0.5);
    assert_ne!(mid.toast, light.toast);
    assert_ne!(mid.toast, dark.toast);
}

/// How far apart two colours are, channel by channel.
fn apart(a: Color32, b: Color32) -> i32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).abs();
    d(a.r(), b.r()) + d(a.g(), b.g()) + d(a.b(), b.b())
}

#[test]
fn a_card_s_time_is_a_bold_block_over_the_theme_s_paper() {
    let t = Tokens::new(&Appearance::default());
    let err = look(Tone::Error, &t);
    let fresh = paint_of(&err, Body::Front, 1.0, &t);
    let spent = paint_of(&err, Body::Front, 0.0, &t);
    assert_eq!(fresh, (t.surface, err.edge), "paper behind the block");
    assert_eq!(fresh, spent, "the paper itself never changes");
    let bold = err.block;
    let shade = apart(bold, t.surface);
    let old = theme::color(t.toast.error.fill);
    let bolder = shade > apart(old, t.surface) * 2;
    assert!(bolder, "bolder than the old tone: {shade}");
    assert!(apart(bold, t.ink) > 200, "the words still read on it");
    let dark = Tokens::new(&Appearance {
        base: BaseMode::Dark,
        ..Appearance::default()
    });
    let night = look(Tone::Warning, &dark).block;
    assert!(apart(night, dark.ink) > 200, "and on a dark theme");
}

#[test]
fn a_listed_card_drains_from_its_tone_into_the_theme() {
    let t = Tokens::new(&Appearance::default());
    let err = look(Tone::Error, &t);
    let fresh = paint_of(&err, Body::Listed, 1.0, &t);
    let spent = paint_of(&err, Body::Listed, 0.0, &t);
    assert_eq!(fresh.0, err.listed, "arrives in its tone");
    assert_ne!(fresh, spent, "and drains");
}
