//! Render a reproducible frame sequence for the shared colour-picker checks.

use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui::{Event, Key, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_appearance::Rgb;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::titlebar::APPEARANCE_POPOVER;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

struct Frames {
    dir: PathBuf,
    next: usize,
    manifest: String,
}

impl Frames {
    fn new(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        Ok(Self {
            dir: dir.to_owned(),
            next: 0,
            manifest: String::new(),
        })
    }

    fn snap(&mut self, h: &mut Harness<'static, MareaderApp>, hold: u32) -> Result<(), String> {
        let name = format!("{:04}.png", self.next);
        h.render()?
            .save(self.dir.join(&name))
            .map_err(|e| e.to_string())?;
        self.manifest.push_str(&format!("{name} {hold}\n"));
        self.next += 1;
        Ok(())
    }

    fn finish(self) -> Result<(), String> {
        std::fs::write(self.dir.join("frames.txt"), self.manifest).map_err(|e| e.to_string())
    }
}

fn reader(options: &[(&str, &str)]) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    for (key, value) in options {
        app.set_option(key, value)
            .expect("valid verification option");
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1200.0, 800.0))
        .with_pixels_per_point(1.0)
        .with_render_cursor(true)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(1000)
        .wgpu()
        .build_eframe(|_| app);
    h.run_steps(6);
    h
}

fn run_captured(
    h: &mut Harness<'static, MareaderApp>,
    frames: &mut Frames,
    steps: usize,
) -> Result<(), String> {
    for _ in 0..steps {
        h.run_steps(1);
        frames.snap(h, 2)?;
    }
    Ok(())
}

fn click_label_setup(h: &mut Harness<'static, MareaderApp>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run();
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn well_rect(h: &Harness<'static, MareaderApp>) -> Result<Rect, String> {
    Ok(h.get_by_role_and_label(Role::ColorWell, "Stroke colour")
        .rect())
}

fn pointer(h: &mut Harness<'static, MareaderApp>, at: egui::Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
}

fn click_well(h: &mut Harness<'static, MareaderApp>, frames: &mut Frames) -> Result<(), String> {
    h.get_by_role_and_label(Role::ColorWell, "Stroke colour")
        .scroll_to_me();
    h.run();
    let at = well_rect(h)?.center();
    h.hover_at(at);
    h.run_steps(1);
    frames.snap(h, 2)?;
    pointer(h, at, true);
    pointer(h, at, false);
    h.run_steps(1);
    frames.snap(h, 2)?;
    run_captured(h, frames, 8)
}

fn click_close(h: &mut Harness<'static, MareaderApp>, frames: &mut Frames) -> Result<(), String> {
    let at = h
        .get_by_role_and_label(Role::Button, "Close colour picker")
        .rect()
        .center();
    h.hover_at(at);
    h.run_steps(1);
    frames.snap(h, 2)?;
    pointer(h, at, true);
    pointer(h, at, false);
    h.run_steps(1);
    frames.snap(h, 2)?;
    run_captured(h, frames, 12)
}

fn paste_hex(h: &mut Harness<'static, MareaderApp>, frames: &mut Frames) -> Result<(), String> {
    h.get_by_role_and_label(Role::TextInput, "HEX").click();
    run_captured(h, frames, 2)?;
    h.event(Event::Paste("#12ab34".to_owned()));
    run_captured(h, frames, 6)?;
    assert_eq!(
        h.state().settings().appearance.backdrop_stroke_color,
        Rgb(0x12, 0xab, 0x34),
        "the pasted value updates the backdrop tint"
    );
    Ok(())
}

fn host_open(h: &Harness<'static, MareaderApp>, appearance: bool) -> bool {
    if appearance {
        egui::Popup::is_id_open(&h.ctx, egui::Id::unique(APPEARANCE_POPOVER))
    } else {
        h.state().settings_window().is_open()
    }
}

fn press_escape(h: &mut Harness<'static, MareaderApp>, frames: &mut Frames) -> Result<(), String> {
    h.key_press(Key::Escape);
    run_captured(h, frames, 6)
}

fn record_host(base: &Path, appearance: bool) -> Result<(), String> {
    let mut h = if appearance {
        reader(&[
            ("pdf", "sample:3"),
            ("backdrop", "misty-pine"),
            ("appearance_menu", "classic"),
        ])
    } else {
        reader(&[
            ("settings", "appearance"),
            ("pdf", "sample:3"),
            ("backdrop", "misty-pine"),
        ])
    };
    if appearance {
        h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
        h.run_steps(4);
        click_label_setup(&mut h, "Backdrop");
        click_label_setup(&mut h, "Stroke");
    } else {
        click_label_setup(&mut h, "Stroke");
    }
    let dir = base.join(if appearance { "appearance" } else { "settings" });
    let mut frames = Frames::new(&dir)?;
    frames.snap(&mut h, 20)?;
    click_well(&mut h, &mut frames)?;
    assert!(mareader_ui_egui::shared::feedback::custom_color_popup_open(
        &h.ctx
    ));
    paste_hex(&mut h, &mut frames)?;
    click_close(&mut h, &mut frames)?;
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "the compact close button closes the chooser"
    );
    assert!(host_open(&h, appearance), "the host stays open after close");
    click_well(&mut h, &mut frames)?;
    press_escape(&mut h, &mut frames)?;
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "the first Escape closes only the chooser"
    );
    assert!(
        host_open(&h, appearance),
        "the first Escape keeps the host open"
    );
    press_escape(&mut h, &mut frames)?;
    assert!(
        !host_open(&h, appearance),
        "the second Escape closes the host"
    );
    frames.finish()?;
    println!("{}", dir.display());
    Ok(())
}

fn main() -> Result<(), String> {
    let base = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".agent-out/color-picker-verify"));
    record_host(&base, true)?;
    record_host(&base, false)?;
    Ok(())
}
