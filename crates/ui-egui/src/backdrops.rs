//! Backdrop pictures: bundled bytes and user-imported ones.
//!
//! Customs use `<id>-<slug>.jpg` in `<state>/backdrops/`; the folder
//! is the registry. A `.title` sidecar preserves exact captions.

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use mareader_appearance::{BUILTINS, BackdropChoice, Rgb};

use crate::gpu::{Gpu, GpuPage};
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent, UiCommand};

/// Longest side kept for a backdrop texture, in pixels.
const MAX_SIDE: u32 = 1600;
/// Smallest picture accepted on import, in pixels per side.
const MIN_SIDE: u32 = 32;
/// Largest picture accepted on import, in pixels per side.
const LIMIT_SIDE: u32 = 8192;
/// Largest encoded picture read into memory, in bytes.
const MAX_ENCODED_BYTES: u64 = 64 * 1024 * 1024;
const DELETE_BADGE_INSET: f32 = 5.0;
const DELETE_BADGE_SIZE: f32 = 18.0;
/// Captions and their editor occupy the same row in every grid cell. The extra
/// room keeps the editor's frame inside the row instead of over the next one.
const CAPTION_H: f32 = 28.0;
const CAPTION_RENAME: &str = "backdrop-caption-rename";

/// One imported picture, as the picker lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custom {
    pub id: u32,
    pub title: String,
    pub file: PathBuf,
}

/// A decoded picture in straight RGBA8, ready for either texture kind.
pub struct Pic {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The store behind every backdrop choice this launch has decoded.
#[derive(Default)]
pub struct Store {
    dir: Option<PathBuf>,
    customs: Vec<Custom>,
    listed: bool,
    pics: HashMap<BackdropChoice, Arc<Pic>>,
    failed_pics: HashSet<BackdropChoice>,
    egui: HashMap<BackdropChoice, TextureHandle>,
    gpu: HashMap<BackdropChoice, Arc<GpuPage>>,
    grounds: HashMap<BackdropChoice, Arc<[Rgb]>>,
}

impl Store {
    /// Points the store at the state folder; first call there lists customs.
    pub fn attach(&mut self, state: Option<&Path>) {
        let dir = state.map(|s| s.join("backdrops"));
        if self.dir != dir {
            self.dir = dir;
            self.listed = false;
            self.clear_caches();
        }
        if !self.listed {
            self.listed = true;
            self.customs = scan(self.dir.as_deref());
        }
    }

    /// Drops every decoded and uploaded representation of one choice.
    fn clear_choice(&mut self, choice: BackdropChoice) {
        self.pics.remove(&choice);
        self.failed_pics.remove(&choice);
        self.egui.remove(&choice);
        self.gpu.remove(&choice);
        self.grounds.remove(&choice);
    }

    /// Drops every cache, including built-ins, when the state folder changes.
    fn clear_caches(&mut self) {
        self.pics.clear();
        self.failed_pics.clear();
        self.egui.clear();
        self.gpu.clear();
        self.grounds.clear();
    }

    /// The imported pictures, by id.
    pub fn customs(&self) -> &[Custom] {
        &self.customs
    }

    /// The picture for `choice`, decoded once and kept.
    pub fn pic(&mut self, choice: BackdropChoice) -> Option<Arc<Pic>> {
        if let Some(p) = self.pics.get(&choice) {
            return Some(Arc::clone(p));
        }
        if self.failed_pics.contains(&choice) {
            return None;
        }
        let bytes: Vec<u8> = match choice {
            BackdropChoice::None => return None,
            BackdropChoice::Builtin(i) => BUILTINS.get(usize::from(i))?.bytes.to_vec(),
            BackdropChoice::Custom(id) => {
                let file = self.customs.iter().find(|c| c.id == id)?.file.clone();
                match read_encoded(&file) {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        self.failed_pics.insert(choice);
                        return None;
                    }
                }
            }
        };
        let pic = match decode(&bytes) {
            Some(pic) => Arc::new(pic),
            None => {
                self.failed_pics.insert(choice);
                return None;
            }
        };
        self.failed_pics.remove(&choice);
        self.pics.insert(choice, Arc::clone(&pic));
        Some(pic)
    }

    /// The choice's frame texture for picker thumbnails and interface art.
    pub fn egui(&mut self, ctx: &Context, choice: BackdropChoice) -> Option<TextureHandle> {
        if let Some(handle) = self.egui.get(&choice) {
            return Some(handle.clone());
        }
        let pic = Arc::clone(&self.pic(choice)?);
        let image = ColorImage::from_rgba_unmultiplied(
            [pic.width as usize, pic.height as usize],
            &pic.pixels,
        );
        let handle = ctx.load_texture("backdrop", image, TextureOptions::LINEAR);
        self.egui.insert(choice, handle.clone());
        Some(handle)
    }

    /// The choice uploaded for the page pass; none without a GPU.
    pub fn gpu(&mut self, gpu: &Gpu, choice: BackdropChoice) -> Option<Arc<GpuPage>> {
        if let Some(page) = self.gpu.get(&choice) {
            return Some(Arc::clone(page));
        }
        let pic = Arc::clone(&self.pic(choice)?);
        let (gsize, ground) = blurred(&pic);
        let page = gpu.upload_px(pic.width, pic.height, &pic.pixels, Some((gsize, &ground)))?;
        self.gpu.insert(choice, Arc::clone(&page));
        Some(page)
    }

    /// Representative grounds of a picture: mean, dark and bright quartiles.
    pub fn grounds(&mut self, choice: BackdropChoice) -> Option<Arc<[Rgb]>> {
        if let Some(g) = self.grounds.get(&choice) {
            return Some(Arc::clone(g));
        }
        let pic = self.pic(choice)?;
        let grounds: Arc<[Rgb]> = Arc::from(grounds_of(&pic));
        self.grounds.insert(choice, Arc::clone(&grounds));
        Some(grounds)
    }

    /// Validates and keeps a picked picture; returns its registry entry.
    pub fn import(&mut self, path: &Path) -> Result<Custom, String> {
        let Some(dir) = self.dir.clone() else {
            return Err("Backdrops need a state folder.".to_owned());
        };
        let bytes = read_encoded(path)?;
        let decoded = decode_limited(&bytes)?;
        let dyn_img = image::DynamicImage::ImageRgba8(decoded);
        let dyn_img = fit(dyn_img);
        check_dimensions(dyn_img.width(), dyn_img.height())?;
        let mut jpg = Vec::new();
        dyn_img
            .write_to(
                &mut std::io::Cursor::new(&mut jpg),
                image::ImageFormat::Jpeg,
            )
            .map_err(|e| format!("Couldn't keep it as a picture: {e}"))?;
        let id = self
            .customs
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| "No backdrop ids remain.".to_owned())?;
        if self.customs.iter().any(|c| c.id == id) {
            return Err("That backdrop id is already in use.".to_owned());
        }
        let slug = slug_of(path);
        let file = dir.join(format!("{id}-{slug}.jpg"));
        if file.exists() || title_file(&file).exists() {
            return Err("That backdrop id is already in use.".to_owned());
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't keep it: {e}"))?;
        mareader_library::disk::write_atomic(&file, &jpg)
            .map_err(|e| format!("Couldn't keep it: {e}"))?;
        let entry = Custom {
            id,
            title: title_of(&slug),
            file,
        };
        self.clear_choice(BackdropChoice::Custom(id));
        self.customs.push(entry.clone());
        self.customs.sort_by_key(|c| c.id);
        Ok(entry)
    }

    /// Changes an imported picture's caption without touching its pixels or
    /// its registry id. The sidecar keeps the exact spelling across launches;
    /// the image filename remains a stable fallback for older imports.
    pub fn rename(&mut self, id: u32, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("A backdrop caption cannot be empty.".to_owned());
        }
        let at = self
            .customs
            .iter()
            .position(|custom| custom.id == id)
            .ok_or_else(|| "That backdrop is no longer available.".to_owned())?;
        let sidecar = title_file(&self.customs[at].file);
        mareader_library::disk::write_atomic(&sidecar, title.as_bytes())
            .map_err(|error| format!("Couldn't keep the caption: {error}"))?;
        self.customs[at].title = title.to_owned();
        Ok(())
    }

    /// Removes the JPEG first; failure leaves entries and caches intact.
    pub fn delete(&mut self, id: u32) -> Result<(), String> {
        let choice = BackdropChoice::Custom(id);
        let Some(entry) = self.customs.iter().find(|c| c.id == id).cloned() else {
            self.clear_choice(choice);
            return Ok(());
        };
        match std::fs::remove_file(&entry.file) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Couldn't remove the picture: {error}")),
        }
        // Optional sidecars are cleaned up after JPEG removal.
        let _ = std::fs::remove_file(title_file(&entry.file));
        if let Some(at) = self.customs.iter().position(|c| c.id == id) {
            self.customs.remove(at);
        }
        self.clear_choice(choice);
        Ok(())
    }
}

/// One picker entry: a bundled picture, or a custom with its delete id.
pub struct MenuPic {
    pub choice: BackdropChoice,
    pub title: String,
    pub texture: Option<TextureHandle>,
    pub custom: Option<u32>,
}

impl Store {
    /// Lists pictures; loads thumbnails only for an open picker.
    pub fn menu(&mut self, ctx: &Context, load: bool) -> Vec<MenuPic> {
        let mut pics: Vec<MenuPic> = Vec::new();
        for (i, builtin) in BUILTINS.iter().enumerate() {
            let choice = BackdropChoice::Builtin(i as u16);
            pics.push(MenuPic {
                choice,
                title: builtin.title.to_owned(),
                texture: if load { self.egui(ctx, choice) } else { None },
                custom: None,
            });
        }
        for custom in self.customs.clone() {
            let choice = BackdropChoice::Custom(custom.id);
            pics.push(MenuPic {
                choice,
                title: custom.title.clone(),
                texture: if load { self.egui(ctx, choice) } else { None },
                custom: Some(custom.id),
            });
        }
        pics
    }
}

/// A picker's name for a choice: the bundled title, or the custom's own.
pub fn title(choice: BackdropChoice, pics: &[MenuPic]) -> String {
    match choice {
        BackdropChoice::None => "None".to_owned(),
        BackdropChoice::Builtin(i) => BUILTINS
            .get(usize::from(i))
            .map_or_else(|| "None".to_owned(), |b| b.title.to_owned()),
        BackdropChoice::Custom(id) => pics
            .iter()
            .find(|p| p.custom == Some(id))
            .map_or_else(|| "My picture".to_owned(), |p| p.title.clone()),
    }
}

/// The picture grid: none first, then every pic, then the add tile.
pub fn picker(
    ui: &mut Ui,
    pics: &[MenuPic],
    choice: &mut BackdropChoice,
    out: &mut Commands,
    cols: usize,
    captions: bool,
) {
    let gap = 6.0;
    let tile_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(40.0);
    let tile_h = tile_w * 0.62;
    let none = MenuPic {
        choice: BackdropChoice::None,
        title: "None".to_owned(),
        texture: None,
        custom: None,
    };
    enum Cell<'a> {
        Pic(&'a MenuPic),
        Add,
    }
    let mut cells: Vec<Cell> = std::iter::once(&none)
        .chain(pics.iter())
        .map(Cell::Pic)
        .collect();
    cells.push(Cell::Add);
    for chunk in cells.chunks(cols.max(1)) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for cell in chunk {
                match cell {
                    Cell::Pic(pic) => {
                        let (picked, remove_requested) = tile(
                            ui,
                            pic,
                            *choice == pic.choice,
                            tile_w,
                            tile_h,
                            captions,
                            out,
                        );
                        if let (true, Some(id)) = (remove_requested, pic.custom) {
                            out.push(Sent::Ui(UiCommand::BackdropAskDelete(id)));
                        }
                        if picked && !remove_requested {
                            *choice = pic.choice;
                        }
                    }
                    Cell::Add => add_tile(ui, tile_w, tile_h, captions, out),
                }
            }
        });
        ui.add_space(gap);
    }
}

#[derive(Clone, Debug)]
struct CaptionRename {
    id: u32,
    text: String,
    original: String,
    fresh: bool,
}

fn caption_rename(ctx: &Context) -> Option<CaptionRename> {
    ctx.data(|data| data.get_temp::<CaptionRename>(egui::Id::unique(CAPTION_RENAME)))
}

fn set_caption_rename(ctx: &Context, draft: Option<CaptionRename>) {
    let key = egui::Id::unique(CAPTION_RENAME);
    ctx.data_mut(|data| {
        if let Some(draft) = draft {
            data.insert_temp(key, draft);
        } else {
            data.remove::<CaptionRename>(key);
        }
    });
}

/// Commits a draft when its host goes away, just like a blur in the field.
/// Escape clears the draft first, so it never reaches this path.
pub fn settle_caption_rename(ctx: &Context, out: &mut Commands) {
    let Some(draft) = caption_rename(ctx) else {
        return;
    };
    set_caption_rename(ctx, None);
    let title = draft.text.trim();
    if !title.is_empty() && title != draft.original {
        out.push(Sent::Ui(UiCommand::BackdropRename {
            id: draft.id,
            title: title.to_owned(),
        }));
    }
}

/// Reserves the same caption row as a picture name, including while editing.
fn blank_caption(ui: &mut Ui, width: f32) {
    ui.allocate_exact_size(vec2(width, CAPTION_H), Sense::hover());
}

/// A single-line, ellipsised caption. Only imported pictures opt into editing;
/// bundled names deliberately remain labels rather than buttons.
fn caption(ui: &mut Ui, pic: &MenuPic, ink: Color32, t: &Tokens, width: f32, out: &mut Commands) {
    let custom = pic.custom;
    let editing =
        custom.is_some_and(|id| caption_rename(ui.ctx()).is_some_and(|draft| draft.id == id));
    if editing {
        rename_caption(ui, pic, t, width, out);
        return;
    }

    let font = FontId::proportional(t.text_small);
    let full = ui
        .painter()
        .layout_no_wrap(pic.title.clone(), font.clone(), ink);
    let truncated = full.size().x > width.max(1.0) + 0.5;
    let sense = if custom.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, CAPTION_H), sense);
    if custom.is_some() && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), t.hover.gamma_multiply(0.45));
    }
    let mut job = egui::text::LayoutJob::simple_singleline(pic.title.clone(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    let galley = ui.painter().layout_job(job);
    let at = pos2(rect.left(), rect.center().y - galley.size().y * 0.5);
    ui.painter().with_clip_rect(rect).galley(at, galley, ink);
    let (role, label) = if custom.is_some() {
        (egui::Role::Button, format!("Rename backdrop {}", pic.title))
    } else {
        (egui::Role::Label, pic.title.clone())
    };
    response.widget_info(|| WidgetInfo::labeled(role, true, label.clone()));
    if let Some(id) = custom {
        if response.clicked() {
            set_caption_rename(
                ui.ctx(),
                Some(CaptionRename {
                    id,
                    text: pic.title.clone(),
                    original: pic.title.clone(),
                    fresh: true,
                }),
            );
            ui.ctx().request_repaint();
        }
        if truncated {
            tooltip_below_rect(&response, rect, &pic.title);
        }
    }
}

/// Edits a custom caption in its original fixed-height row. The draft lives in
/// egui's temporary data, so opening another surface cannot leave a stale edit.
fn rename_caption(ui: &mut Ui, pic: &MenuPic, t: &Tokens, width: f32, out: &mut Commands) {
    let Some(id) = pic.custom else {
        set_caption_rename(ui.ctx(), None);
        return;
    };
    let Some(mut draft) = caption_rename(ui.ctx()) else {
        return;
    };
    if draft.id != id {
        return;
    }
    let field_id = ui.make_persistent_id(("backdrop-caption-edit", id));
    let escape = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let (rect, _) = ui.allocate_exact_size(vec2(width, CAPTION_H), Sense::hover());
    let field_rect = rect.shrink2(vec2(1.0, 1.0));
    let focused = ui.memory(|memory| memory.has_focus(field_id));
    let mut field_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(field_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    // Do not let the global control height make this small editor overflow.
    field_ui.spacing_mut().interact_size.y = field_rect.height();
    let mut output = egui::TextEdit::singleline(&mut draft.text)
        .id(field_id)
        .font(FontId::proportional(t.text_small))
        .desired_width(field_rect.width())
        .min_size(field_rect.size())
        .align(egui::Align2::LEFT_CENTER)
        .margin(egui::Margin::symmetric(4, 0))
        .frame(
            egui::Frame::new()
                .fill(t.card)
                .stroke(Stroke::new(1.0, if focused { t.accent } else { t.line }))
                .corner_radius(4),
        )
        .show(&mut field_ui);
    output
        .response
        .widget_info(|| WidgetInfo::labeled(egui::Role::TextInput, true, "Backdrop caption"));
    if escape {
        output.response.surrender_focus();
        set_caption_rename(ui.ctx(), None);
        return;
    }
    if draft.fresh {
        draft.fresh = false;
        output.response.request_focus();
        let all = egui::text::CCursorRange::select_all_str(&draft.text);
        output.state.cursor.set_char_range(Some(all));
        output.state.store(ui.ctx(), field_id);
        set_caption_rename(ui.ctx(), Some(draft));
        return;
    }
    if enter || output.response.lost_focus() {
        let title = draft.text.trim().to_owned();
        output.response.surrender_focus();
        set_caption_rename(ui.ctx(), None);
        if !title.is_empty() && title != draft.original {
            out.push(Sent::Ui(UiCommand::BackdropRename { id, title }));
        }
        return;
    }
    set_caption_rename(ui.ctx(), Some(draft));
}

/// One grid cell: the picture, its name, and a custom's confirmation button.
fn tile(
    ui: &mut Ui,
    pic: &MenuPic,
    on: bool,
    width: f32,
    height: f32,
    captions: bool,
    out: &mut Commands,
) -> (bool, bool) {
    let t = Tokens::get(ui.ctx());
    let mut picked = false;
    let mut remove_requested = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, &pic.title));
        let tile_hover = resp.hovered();
        let tile_focus = resp.has_focus();
        let badge_id = resp.id.with("backdrop-delete");
        let badge = Rect::from_min_size(
            pos2(
                rect.right() - DELETE_BADGE_INSET - DELETE_BADGE_SIZE,
                rect.top() + DELETE_BADGE_INSET,
            ),
            vec2(DELETE_BADGE_SIZE, DELETE_BADGE_SIZE),
        );
        let custom = pic.custom.is_some();
        let badge_focus = custom && ui.ctx().memory(|m| m.has_focus(badge_id));
        let badge_pointer = custom && pointer_in_rect(ui, badge);
        let tile_hot = tile_hover || tile_focus || badge_focus || badge_pointer;
        let show_badge = custom && tile_hot;
        if !captions && !badge_pointer && !badge_focus {
            tooltip_below(&resp, &pic.title);
        }
        let painter = ui.painter();
        match &pic.texture {
            Some(texture) => {
                let res = texture.resolution();
                let uv = cover_uv(vec2(res[0] as f32, res[1] as f32), rect.size());
                // Rounded texture clipping matches the outline below.
                painter.add(
                    egui::epaint::RectShape::filled(rect, CornerRadius::same(4), Color32::WHITE)
                        .with_texture(texture.id(), uv),
                );
            }
            None if pic.choice == BackdropChoice::None => {
                painter.rect_filled(rect, CornerRadius::same(4), t.card);
                let ink = if on { t.ink } else { t.muted };
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "None",
                    FontId::proportional(t.text_small),
                    ink,
                );
            }
            None => {
                painter.rect_filled(rect, CornerRadius::same(4), t.card);
                let font = FontId::proportional(t.text_small);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &pic.title,
                    font,
                    t.muted,
                );
            }
        }
        let (stroke_w, ring) = if on || tile_focus {
            (2.0, t.accent)
        } else if tile_hot {
            (1.5, t.line)
        } else {
            (1.0, t.line)
        };
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(stroke_w, ring),
            StrokeKind::Outside,
        );
        let delete_pointer = show_badge && badge_pointer && ui.is_enabled();
        if show_badge {
            painter.circle_filled(
                badge.center(),
                DELETE_BADGE_SIZE * 0.5,
                Color32::from_black_alpha(220),
            );
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(12.0),
                Color32::WHITE,
            );
            if badge_focus {
                painter.circle_stroke(
                    badge.center(),
                    DELETE_BADGE_SIZE * 0.5 + 1.0,
                    Stroke::new(1.0, Color32::WHITE),
                );
            }
        }
        let badge_resp = if show_badge {
            let badge_resp = ui.interact(badge, badge_id, Sense::click());
            badge_resp
                .widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Remove picture"));
            tooltip_below_rect(&badge_resp, rect, "Remove picture");
            Some(badge_resp)
        } else {
            None
        };
        if captions {
            if pic.choice.is_some() {
                let ink = if on { t.ink } else { t.muted };
                caption(ui, pic, ink, &t, width, out);
            } else {
                // Reserve a blank caption row.
                blank_caption(ui, width);
            }
        }
        let badge_clicked = badge_resp.as_ref().is_some_and(|r| r.clicked());
        remove_requested =
            badge_clicked || (delete_pointer && ui.input(|i| i.pointer.primary_clicked()));
        picked = resp.clicked() && !delete_pointer && !badge_clicked;
    });
    (picked, remove_requested)
}

fn pointer_in_rect(ui: &Ui, rect: Rect) -> bool {
    let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) else {
        return false;
    };
    rect.contains(pointer)
        && ui.clip_rect().contains(pointer)
        && ui.ctx().rect_contains_pointer(ui.layer_id(), rect)
}

/// Shows text below the widget without flipping above a tile.
fn tooltip_below(resp: &egui::Response, text: &str) {
    tooltip_below_rect(resp, resp.rect, text);
}

/// Shows text below an anchor, even when the hovered widget is a small badge.
fn tooltip_below_rect(resp: &egui::Response, anchor: Rect, text: &str) {
    let mut tooltip = egui::Tooltip::for_enabled(resp);
    let anchor = resp
        .ctx
        .layer_transform_to_global(resp.layer_id)
        .map_or(anchor, |to_global| to_global * anchor);
    tooltip.popup = tooltip
        .popup
        .anchor(anchor)
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[]);
    tooltip.show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(text);
    });
}

/// The add tile: a dashed cell at the grid's end, asking for a picture file.
fn add_tile(ui: &mut Ui, width: f32, height: f32, captions: bool, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Add your picture…"));
        let resp = resp.on_hover_text("Add your picture…");
        let hover = resp.hovered();
        let ink = if hover { t.accent } else { t.muted };
        dashed_rect(ui.painter(), rect, ink);
        let font = FontId::proportional(t.text_small);
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, "+ Add", font, ink);
        if resp.clicked() {
            out.push(Sent::Ui(UiCommand::BackdropAskImport));
        }
        if captions {
            blank_caption(ui, width);
        }
    });
}

/// A dashed rectangle border, dashes along each edge.
fn dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.2, color);
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    for pair in corners
        .windows(2)
        .chain(std::iter::once([corners[3], corners[0]].as_slice()))
    {
        let (a, b) = (pair[0], pair[1]);
        let len = a.distance(b);
        let dir = (b - a) / len;
        let mut d = 0.0;
        while d < len {
            let e = (d + 5.0).min(len);
            painter.line_segment([a + dir * d, a + dir * e], stroke);
            d += 9.0;
        }
    }
}

/// The uv rect that cover-crops a `size` texture into a `rect` box.
fn cover_uv(size: Vec2, rect: Vec2) -> Rect {
    let img_aspect = size.x / size.y.max(1.0);
    let rect_aspect = rect.x / rect.y.max(1.0);
    if img_aspect > rect_aspect {
        let k = rect_aspect / img_aspect;
        Rect::from_min_max(pos2((1.0 - k) * 0.5, 0.0), pos2(1.0 - (1.0 - k) * 0.5, 1.0))
    } else {
        let k = img_aspect / rect_aspect;
        Rect::from_min_max(pos2(0.0, (1.0 - k) * 0.5), pos2(1.0, 1.0 - (1.0 - k) * 0.5))
    }
}

fn dim_wash(dim: [f32; 4]) -> Color32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(byte(dim[0]), byte(dim[1]), byte(dim[2]), byte(dim[3]))
}

/// Paints the picture unchanged, then its dim colour at the requested opacity.
///
/// Painted behind everything, clipped to the screen; callers paint first.
pub fn behind_ui(ctx: &Context, store: &mut Store, choice: BackdropChoice, dim: [f32; 4]) {
    if !choice.is_some() {
        return;
    }
    let Some(texture) = store.egui(ctx, choice) else {
        return;
    };
    let screen = ctx.content_rect();
    let res = texture.resolution();
    let uv = cover_uv(vec2(res[0] as f32, res[1] as f32), screen.size());
    let painter = crate::z_order::canvas_painter(ctx);
    painter.image(texture.id(), screen, uv, Color32::WHITE);
    let wash = dim_wash(dim);
    if wash.a() > 0 {
        painter.rect_filled(screen, CornerRadius::ZERO, wash);
    }
}

/// The optional exact-caption sidecar for an imported picture.
fn title_file(file: &Path) -> PathBuf {
    file.with_extension("title")
}

/// A stored picture's file name: `<id>-<slug>.jpg`.
fn scan(dir: Option<&Path>) -> Vec<Custom> {
    let Some(dir) = dir else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut customs: Vec<Custom> = Vec::new();
    for entry in entries.flatten() {
        let file = entry.path();
        if file.extension().is_none_or(|e| e != "jpg") {
            continue;
        }
        let Some(stem) = file.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some((id, slug)) = stem.split_once('-') else {
            continue;
        };
        let Ok(id) = id.parse::<u32>() else { continue };
        let title = std::fs::read_to_string(title_file(&file))
            .ok()
            .map(|title| title.trim().to_owned())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| title_of(slug));
        customs.push(Custom { id, title, file });
    }
    customs.sort_by(|a, b| a.file.cmp(&b.file));
    let mut seen = HashSet::new();
    customs.retain(|custom| seen.insert(custom.id));
    customs.sort_by_key(|c| c.id);
    customs
}

/// Decodes bytes to straight RGBA8 with the longest side capped.
fn decode(bytes: &[u8]) -> Option<Pic> {
    // Cached pictures need the same header and allocation preflight.
    let img = decode_limited(bytes).ok()?;
    let img = fit(image::DynamicImage::ImageRgba8(img));
    let rgba = img.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    check_dimensions(width, height).ok()?;
    Some(Pic {
        width,
        height,
        pixels: rgba.into_raw(),
    })
}

/// Box-downscaled copy of a picture, sampled as ink ground in the shader.
fn blurred(pic: &Pic) -> ([u32; 2], Vec<u8>) {
    let (w, h) = (pic.width.max(1), pic.height.max(1));
    let tw = w.clamp(1, 192);
    let th = ((u64::from(h) * u64::from(tw) + u64::from(w) / 2) / u64::from(w)).max(1) as u32;
    let cells = (tw as usize).saturating_mul(th as usize);
    let mut sums = vec![(0u64, 0u64, 0u64); cells];
    let mut counts = vec![0u64; cells];
    for (i, px) in pic.pixels.as_chunks::<4>().0.iter().enumerate() {
        let x = (i as u64 % u64::from(w)) as u32;
        let y = (i as u64 / u64::from(w)) as u32;
        let [r, g, b, _] = px;
        let at = ((y * th / h).min(th - 1) as usize).saturating_mul(tw as usize)
            + (x * tw / w).min(tw - 1) as usize;
        if let Some(s) = sums.get_mut(at) {
            *s = (
                s.0 + u64::from(*r),
                s.1 + u64::from(*g),
                s.2 + u64::from(*b),
            );
        }
        if let Some(c) = counts.get_mut(at) {
            *c += 1;
        }
    }
    let mut out = Vec::with_capacity(cells.saturating_mul(4));
    for i in 0..cells {
        let c = counts.get(i).copied().unwrap_or(0).max(1);
        let s = sums.get(i).copied().unwrap_or_default();
        out.push(((s.0 + c / 2) / c) as u8);
        out.push(((s.1 + c / 2) / c) as u8);
        out.push(((s.2 + c / 2) / c) as u8);
        out.push(255);
    }
    ([tw, th], out)
}

/// A picture's ink grounds: overall mean and its luminance quartile means.
fn grounds_of(pic: &Pic) -> Vec<Rgb> {
    let total = (pic.width as usize).saturating_mul(pic.height as usize);
    let stride = (total / 4096).max(1);
    let mut samples: Vec<(f64, [u32; 3])> = Vec::new();
    let mut i = 0usize;
    while i < total {
        let at = i.saturating_mul(4);
        if let Some(&[r, g, b, _]) = pic.pixels.get(at..at.saturating_add(4)) {
            let rgb = [u32::from(r), u32::from(g), u32::from(b)];
            samples.push((Rgb(r, g, b).luminance(), rgb));
        }
        i = i.saturating_add(stride);
    }
    if samples.is_empty() {
        return vec![Rgb(255, 255, 255)];
    }
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mean = |part: &[(f64, [u32; 3])]| {
        let n = u32::try_from(part.len()).unwrap_or(u32::MAX).max(1);
        let sum = |ch: usize| {
            part.iter()
                .map(|s| s.1.get(ch).copied().unwrap_or(0))
                .sum::<u32>()
        };
        Rgb(
            ((sum(0) + n / 2) / n).min(255) as u8,
            ((sum(1) + n / 2) / n).min(255) as u8,
            ((sum(2) + n / 2) / n).min(255) as u8,
        )
    };
    let q = (samples.len() / 4).max(1);
    let n = samples.len();
    vec![
        mean(&samples),
        mean(samples.get(..q).unwrap_or(&samples)),
        mean(samples.get(n - q..).unwrap_or(&samples)),
    ]
}

/// Reads at most the encoded-byte limit before allocating the buffer.
fn read_encoded(path: &Path) -> Result<Vec<u8>, String> {
    read_encoded_limited(path, MAX_ENCODED_BYTES)
}

fn read_encoded_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let too_large = || "That picture is too large to sit behind pages.".to_owned();
    let file = std::fs::File::open(path).map_err(|e| format!("Couldn't read it: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("Couldn't read it: {e}"))?
        .len();
    if len > limit {
        return Err(too_large());
    }
    let capacity = usize::try_from(len)
        .unwrap_or(usize::MAX)
        .min(usize::try_from(limit).unwrap_or(usize::MAX));
    let mut bytes = Vec::with_capacity(capacity);
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Couldn't read it: {e}"))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

fn check_dimensions(w: u32, h: u32) -> Result<(), String> {
    if w < MIN_SIDE || h < MIN_SIDE {
        return Err("That picture is too small to sit behind pages.".to_owned());
    }
    if w > LIMIT_SIDE || h > LIMIT_SIDE {
        return Err("That picture is too large to sit behind pages.".to_owned());
    }
    Ok(())
}

/// Decodes an import, refusing unreadable and unreasonable pictures.
fn decode_limited(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    let unreadable = || "That file is not a readable picture.".to_owned();
    let too_large = || "That picture is too large to sit behind pages.".to_owned();

    // Read dimensions before a decoder can allocate pixels.
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let (w, h) = reader.into_dimensions().map_err(|_| unreadable())?;
    check_dimensions(w, h)?;

    // Decode with a fresh reader and strict allocation limits.
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(LIMIT_SIDE);
    limits.max_image_height = Some(LIMIT_SIDE);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| unreadable())?;
    let (w, h) = (img.width(), img.height());
    check_dimensions(w, h)?;
    let pixels = u64::from(w) * u64::from(h);
    if pixels > u64::from(LIMIT_SIDE) * u64::from(LIMIT_SIDE)
        || pixels.saturating_mul(4) > 512 * 1024 * 1024
    {
        return Err(too_large());
    }
    Ok(img.to_rgba8())
}

/// Caps the longest side, keeping the aspect.
fn fit(img: image::DynamicImage) -> image::DynamicImage {
    let long = img.width().max(img.height());
    if long <= MAX_SIDE {
        return img;
    }
    let scale = f64::from(MAX_SIDE) / f64::from(long);
    let w = (f64::from(img.width()) * scale).max(1.0) as u32;
    let h = (f64::from(img.height()) * scale).max(1.0) as u32;
    img.resize_exact(w, h, image::imageops::FilterType::Triangle)
}

/// A file-name safe slug from a picked path's stem.
fn slug_of(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("picture");
    let slug: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-');
    slug.split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Picker title from a slug: words spaced, first letter capitalised.
fn title_of(slug: &str) -> String {
    let mut title = slug.replace('-', " ");
    if let Some(first) = title.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if title.is_empty() {
        "My picture".to_owned()
    } else {
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable as _;
    use std::io::Write;

    fn png_bytes(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn visit_shapes(shape: &egui::Shape, visit: &mut impl FnMut(&egui::Shape)) {
        visit(shape);
        if let egui::Shape::Vec(children) = shape {
            for child in children {
                visit_shapes(child, visit);
            }
        }
    }

    fn temp_store() -> Result<(Store, tempfile::TempDir, PathBuf), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let state = dir.path().join("state");
        let mut store = Store::default();
        store.attach(Some(&state));
        Ok((store, dir, state))
    }

    #[test]
    fn an_imported_picture_persists_and_deletes() -> Result<(), String> {
        let (mut store, dir, state) = temp_store()?;
        let src = dir.path().join("My Lake Photo.png");
        std::fs::write(&src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        let entry = store.import(&src)?;
        assert_eq!(entry.id, 1);
        assert_eq!(entry.title, "My lake photo");
        assert!(entry.file.is_file(), "kept under the state folder");
        assert_eq!(entry.file.parent(), Some(state.join("backdrops").as_path()));
        // A fresh store over the same folder lists it again.
        let mut again = Store::default();
        again.attach(Some(&state));
        assert_eq!(again.customs(), store.customs());
        let pic = again.pic(BackdropChoice::Custom(1)).ok_or("decodes")?;
        assert_eq!((pic.width, pic.height), (64, 48));
        again.delete(1)?;
        assert!(again.customs().is_empty());
        assert!(!entry.file.exists(), "file goes with the entry");
        Ok(())
    }

    #[test]
    fn deleting_removes_ground_and_upload_caches_too() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let src = dir.path().join("remove.png");
        std::fs::write(&src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        let entry = store.import(&src)?;
        let choice = BackdropChoice::Custom(entry.id);
        let _ = store.grounds(choice).ok_or("summarizes")?;
        let _ = store.pic(choice).ok_or("decodes")?;
        let ctx = Context::default();
        let _ = store.egui(&ctx, choice).ok_or("uploads")?;
        store.delete(entry.id)?;
        assert!(!store.pics.contains_key(&choice));
        assert!(!store.egui.contains_key(&choice));
        assert!(!store.grounds.contains_key(&choice));
        assert!(
            store.pic(choice).is_none(),
            "the deleted file must not decode"
        );
        Ok(())
    }

    #[test]
    fn custom_caption_rename_persists_exactly() -> Result<(), String> {
        let (mut store, dir, state) = temp_store()?;
        let src = dir.path().join("Lake Photo.png");
        std::fs::write(&src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        let entry = store.import(&src)?;
        let sidecar = title_file(&entry.file);
        store.rename(entry.id, "  Misty Pine ✓  ")?;
        assert_eq!(store.customs()[0].title, "Misty Pine ✓");
        assert_eq!(
            std::fs::read_to_string(&sidecar).map_err(|e| e.to_string())?,
            "Misty Pine ✓"
        );
        assert!(store.rename(entry.id, "   ").is_err(), "empty names revert");

        let mut again = Store::default();
        again.attach(Some(&state));
        assert_eq!(again.customs()[0].title, "Misty Pine ✓");
        assert_eq!(again.customs()[0].id, entry.id);
        again.delete(entry.id)?;
        assert!(
            !sidecar.exists(),
            "the caption sidecar goes with the picture"
        );
        Ok(())
    }

    #[test]
    fn failed_delete_keeps_the_entry_and_decoded_caches() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let src = dir.path().join("keep.png");
        std::fs::write(&src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        let entry = store.import(&src)?;
        let choice = BackdropChoice::Custom(entry.id);
        let _ = store.pic(choice).ok_or("decodes the original")?;
        let _ = store.grounds(choice).ok_or("summarizes the original")?;
        let ctx = Context::default();
        let _ = store.egui(&ctx, choice).ok_or("uploads the original")?;
        let before = store.customs().to_vec();

        // A directory at the JPEG path makes remove_file fail on every host.
        std::fs::remove_file(&entry.file).map_err(|e| e.to_string())?;
        std::fs::create_dir(&entry.file).map_err(|e| e.to_string())?;
        assert!(store.delete(entry.id).is_err(), "the JPEG removal failed");
        assert_eq!(store.customs(), before.as_slice());
        assert!(store.pics.contains_key(&choice));
        assert!(store.egui.contains_key(&choice));
        assert!(store.grounds.contains_key(&choice));
        assert!(entry.file.exists(), "the failed path was not mutated");
        Ok(())
    }

    #[test]
    fn deleting_an_already_missing_jpeg_cleans_the_registry() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let src = dir.path().join("missing.png");
        std::fs::write(&src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        let entry = store.import(&src)?;
        let choice = BackdropChoice::Custom(entry.id);
        let _ = store.pic(choice).ok_or("decodes the original")?;
        let _ = store.grounds(choice).ok_or("summarizes the original")?;
        std::fs::write(title_file(&entry.file), "Caption").map_err(|e| e.to_string())?;
        std::fs::remove_file(&entry.file).map_err(|e| e.to_string())?;

        store.delete(entry.id)?;
        assert!(store.customs().is_empty());
        assert!(!title_file(&entry.file).exists());
        assert!(!store.pics.contains_key(&choice));
        assert!(!store.grounds.contains_key(&choice));
        assert!(!store.failed_pics.contains(&choice));
        Ok(())
    }

    #[test]
    fn reimport_and_directory_switch_do_not_reuse_cached_pictures() -> Result<(), String> {
        let (mut store, dir, state) = temp_store()?;
        let first_src = dir.path().join("first.png");
        std::fs::write(&first_src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        let first = store.import(&first_src)?;
        let choice = BackdropChoice::Custom(first.id);
        let old_pixels = store
            .pic(choice)
            .ok_or("decodes the original")?
            .pixels
            .clone();
        let _ = store.grounds(choice).ok_or("summarizes the first")?;
        store.delete(first.id)?;

        // Reuse both the id and filename after deletion.
        std::fs::write(&first_src, png_bytes(64, 48, [200, 210, 220]))
            .map_err(|e| e.to_string())?;
        let second = store.import(&first_src)?;
        assert_eq!(second.id, first.id, "the id is reused deliberately");
        assert_eq!(second.file, first.file, "the picture path is reused too");
        assert!(
            !title_file(&second.file).exists(),
            "the old caption was removed"
        );
        let pic = store.pic(choice).ok_or("decodes the replacement")?;
        assert_ne!(
            pic.pixels.as_slice(),
            old_pixels.as_slice(),
            "the deleted pixels were reused"
        );
        let want = grounds_of(&pic);
        let got = store.grounds(choice).ok_or("summarizes the replacement")?;
        assert_eq!(got.as_ref(), want.as_slice(), "old grounds were reused");
        // Both caches must agree on the replacement's decoded pixels.
        assert_eq!(got.len(), 3, "mean plus two luminance quartile means");

        let other_state = dir.path().join("other-state");
        let mut other = Store::default();
        other.attach(Some(&other_state));
        let other_src = dir.path().join("other.png");
        std::fs::write(&other_src, png_bytes(64, 48, [1, 2, 3])).map_err(|e| e.to_string())?;
        let other_entry = other.import(&other_src)?;
        let other_choice = BackdropChoice::Custom(other_entry.id);
        let other_pic = other.pic(other_choice).ok_or("decodes the other folder")?;

        store.attach(Some(&other_state));
        assert_eq!(store.customs(), other.customs());
        let switched = store.pic(other_choice).ok_or("decodes after attach")?;
        assert_eq!(
            switched.pixels, other_pic.pixels,
            "old folder pixels survived"
        );
        assert_eq!(switched.width, other_pic.width);
        assert_eq!(switched.height, other_pic.height);
        assert_ne!(state, other_state);
        Ok(())
    }

    fn oversized_bmp() -> Vec<u8> {
        let mut bytes = vec![0u8; 54];
        bytes[0..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&54u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&20_000i32.to_le_bytes());
        bytes[22..26].copy_from_slice(&20_000i32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        bytes
    }

    #[test]
    fn oversized_dimensions_are_refused_before_decode() {
        assert!(
            decode(&oversized_bmp()).is_none(),
            "cached decode bypassed preflight"
        );
        let error = match decode_limited(&oversized_bmp()) {
            Ok(_) => panic!("an oversized header decoded"),
            Err(error) => error,
        };
        assert!(error.contains("too large"), "{error}");
    }

    #[test]
    fn imports_refuse_panoramas_that_fit_below_the_minimum() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let panorama = dir.path().join("panorama.png");
        let bytes = png_bytes(8192, 32, [10, 20, 30]);
        std::fs::write(&panorama, &bytes).map_err(|e| e.to_string())?;
        assert!(decode(&bytes).is_none(), "cached decode rejects the fit");
        let error = store.import(&panorama).unwrap_err();
        assert!(error.contains("too small"), "{error}");
        assert!(store.customs().is_empty());
        Ok(())
    }

    #[test]
    fn encoded_reads_stop_at_their_limit() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let large = dir.path().join("large.bin");
        std::fs::write(&large, [0u8; 9]).map_err(|e| e.to_string())?;
        let error = read_encoded_limited(&large, 8).unwrap_err();
        assert!(error.contains("too large"), "{error}");
        assert_eq!(read_encoded_limited(&large, 9)?, vec![0; 9]);
        Ok(())
    }

    #[test]
    fn duplicate_registry_ids_are_not_listed() -> Result<(), String> {
        let (_store, _dir, state) = temp_store()?;
        let registry = state.join("backdrops");
        std::fs::create_dir_all(&registry).map_err(|e| e.to_string())?;
        for name in ["1-a.jpg", "1-b.jpg", "2-c.jpg"] {
            std::fs::write(registry.join(name), b"picture").map_err(|e| e.to_string())?;
        }
        let mut store = Store::default();
        store.attach(Some(&state));
        let ids: Vec<u32> = store.customs().iter().map(|custom| custom.id).collect();
        assert_eq!(ids, [1, 2], "only one deterministic entry per id");
        assert!(store.customs()[0].file.ends_with("1-a.jpg"));
        Ok(())
    }

    #[test]
    fn import_refuses_id_overflow() -> Result<(), String> {
        let (_store, dir, state) = temp_store()?;
        let registry = state.join("backdrops");
        std::fs::create_dir_all(&registry).map_err(|e| e.to_string())?;
        std::fs::write(registry.join("4294967295-max.jpg"), b"picture")
            .map_err(|e| e.to_string())?;
        let mut store = Store::default();
        store.attach(Some(&state));
        let src = dir.path().join("next.png");
        std::fs::write(&src, png_bytes(64, 48, [1, 2, 3])).map_err(|e| e.to_string())?;
        let error = store.import(&src).unwrap_err();
        assert!(error.contains("ids"), "{error}");
        assert_eq!(store.customs().len(), 1);
        Ok(())
    }

    #[test]
    fn import_never_overwrites_an_existing_target_or_caption() -> Result<(), String> {
        let (mut store, dir, state) = temp_store()?;
        let src = dir.path().join("lake.png");
        std::fs::write(&src, png_bytes(64, 48, [1, 2, 3])).map_err(|e| e.to_string())?;
        let registry = state.join("backdrops");
        std::fs::create_dir_all(&registry).map_err(|e| e.to_string())?;
        let target = registry.join("1-lake.jpg");
        std::fs::write(&target, b"keep").map_err(|e| e.to_string())?;
        std::fs::write(title_file(&target), b"keep caption").map_err(|e| e.to_string())?;
        assert!(store.import(&src).is_err());
        assert_eq!(
            std::fs::read(&target).map_err(|e| e.to_string())?,
            b"keep".to_vec()
        );
        std::fs::remove_file(&target).map_err(|e| e.to_string())?;
        assert!(
            store.import(&src).is_err(),
            "an orphan caption is not overwritten"
        );
        assert!(title_file(&target).exists());
        Ok(())
    }

    #[test]
    fn imports_refuse_bad_and_tiny_files() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let bad = dir.path().join("notes.txt");
        let mut f = std::fs::File::create(&bad).map_err(|e| e.to_string())?;
        f.write_all(b"not a picture").map_err(|e| e.to_string())?;
        assert!(store.import(&bad).is_err(), "unreadable refused");
        let tiny = dir.path().join("tiny.png");
        std::fs::write(&tiny, png_bytes(8, 8, [0, 0, 0])).map_err(|e| e.to_string())?;
        assert!(store.import(&tiny).is_err(), "tiny refused");
        assert!(store.customs().is_empty(), "nothing kept");
        Ok(())
    }

    #[test]
    fn a_menus_titles_are_every_pic() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let src = dir.path().join("lake.jpg");
        std::fs::write(&src, png_bytes(64, 48, [10, 20, 30])).map_err(|e| e.to_string())?;
        store.import(&src)?;
        let ctx = Context::default();
        let metadata = store.menu(&ctx, false);
        assert!(metadata.iter().all(|pic| pic.texture.is_none()));
        assert!(store.egui.is_empty(), "closed menus do not decode pictures");
        let pics = store.menu(&ctx, true);
        assert_eq!(pics.len(), BUILTINS.len() + 1, "bundled plus customs");
        assert_eq!(pics[0].choice, BackdropChoice::Builtin(0));
        assert_eq!(pics[0].title, BUILTINS[0].title);
        let last = pics.last().unwrap();
        assert_eq!(last.choice, BackdropChoice::Custom(1));
        assert_eq!(last.custom, Some(1));
        assert!(last.texture.is_some());
        assert_eq!(title(BackdropChoice::None, &pics), "None");
        assert_eq!(title(BackdropChoice::Custom(1), &pics), "Lake");
        assert_eq!(title(BackdropChoice::Builtin(99), &pics), "None");
        Ok(())
    }

    #[test]
    fn failed_custom_decodes_stay_cached_until_invalidation() -> Result<(), String> {
        let (mut store, dir, _state) = temp_store()?;
        let src = dir.path().join("broken.png");
        std::fs::write(&src, png_bytes(64, 48, [1, 2, 3])).map_err(|e| e.to_string())?;
        let entry = store.import(&src)?;
        let choice = BackdropChoice::Custom(entry.id);
        std::fs::remove_file(&entry.file).map_err(|e| e.to_string())?;
        assert!(store.pic(choice).is_none());
        assert!(store.failed_pics.contains(&choice));
        std::fs::write(&entry.file, png_bytes(64, 48, [4, 5, 6])).map_err(|e| e.to_string())?;
        assert!(store.pic(choice).is_none(), "the failed read was retried");
        store.clear_choice(choice);
        assert!(
            store.pic(choice).is_some(),
            "invalidation permits a fresh read"
        );
        Ok(())
    }

    #[test]
    fn dim_wash_uses_the_selected_colour_and_opacity() {
        let wash = dim_wash([0.2, 0.4, 0.6, 0.5]);
        // Color32 stores premultiplied sRGBA, so 50% alpha scales RGB too.
        assert_eq!((wash.r(), wash.g(), wash.b(), wash.a()), (26, 51, 77, 128));
        assert_eq!(dim_wash([0.2, 0.4, 0.6, 0.0]).a(), 0);
        assert_eq!(dim_wash([0.2, 0.4, 0.6, 1.0]).a(), 255);
    }

    #[test]
    fn slugs_and_titles_are_plain() {
        assert_eq!(slug_of(Path::new("/x/My Lake (2).JPG")), "my-lake-2");
        assert_eq!(slug_of(Path::new("/x/---.png")), "");
        assert_eq!(title_of("my-lake-2"), "My lake 2");
        assert_eq!(title_of(""), "My picture");
    }

    struct PickerState {
        pics: Vec<MenuPic>,
        choice: BackdropChoice,
        out: Vec<crate::ui_command::Sent>,
        cols: usize,
    }

    fn picker_harness(choice: BackdropChoice) -> egui_kittest::Harness<'static, PickerState> {
        let pics = vec![
            MenuPic {
                choice: BackdropChoice::Builtin(0),
                title: "Built in".into(),
                texture: None,
                custom: None,
            },
            MenuPic {
                choice: BackdropChoice::Custom(7),
                title: "Custom".into(),
                texture: None,
                custom: Some(7),
            },
        ];
        crate::testing::ui_harness(
            egui::vec2(400.0, 320.0),
            PickerState {
                pics,
                choice,
                out: Vec::new(),
                cols: 2,
            },
            |ui, state| {
                let PickerState {
                    pics,
                    choice,
                    out,
                    cols,
                } = state;
                picker(ui, pics, choice, out, *cols, true);
            },
        )
    }

    #[test]
    fn thumbnail_texture_uses_the_rounded_clip() {
        let mut h = picker_harness(BackdropChoice::None);
        let texture = h.ctx.load_texture(
            "thumbnail-test",
            egui::ColorImage::new([2, 2], vec![egui::Color32::RED; 4]),
            egui::TextureOptions::LINEAR,
        );
        h.state_mut().pics[1].texture = Some(texture.clone());
        h.run_steps(2);
        let mut rounded = false;
        let mut rectangular_mesh = false;
        for clipped in &h.output().shapes {
            visit_shapes(&clipped.shape, &mut |shape| match shape {
                egui::Shape::Rect(rect)
                    if rect
                        .brush
                        .as_ref()
                        .is_some_and(|brush| brush.fill_texture_id == texture.id()) =>
                {
                    rounded = rect.corner_radius == CornerRadius::same(4);
                }
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => {
                    rectangular_mesh = true;
                }
                _ => {}
            });
        }
        assert!(rounded, "the thumbnail is not a rounded textured rectangle");
        assert!(
            !rectangular_mesh,
            "the thumbnail still paints a rectangular mesh"
        );
    }

    #[test]
    fn none_tile_paints_text_without_a_slash() {
        let h = picker_harness(BackdropChoice::None);
        let area = h.get_by_role_and_label(Role::Button, "None").rect();
        let (mut texts, mut slashes) = (Vec::new(), 0);
        for clipped in &h.output().shapes {
            visit_shapes(&clipped.shape, &mut |shape| match shape {
                egui::Shape::Text(text)
                    if text.galley.job.text == "None"
                        && text.visual_bounding_rect().intersects(area) =>
                {
                    texts.push(text.galley.job.text.clone());
                }
                egui::Shape::LineSegment { points, .. }
                    if points.iter().all(|point| area.contains(*point)) =>
                {
                    slashes += 1;
                }
                _ => {}
            });
        }
        assert!(texts.iter().any(|text| text == "None"), "{texts:?}");
        assert_eq!(slashes, 0, "the None tile must not draw a slash");
    }

    #[test]
    fn none_tile_preserves_caption_alignment() {
        let mut h = picker_harness(BackdropChoice::None);
        h.state_mut().cols = 1;
        h.run_steps(2);
        let none = h.get_by_role_and_label(Role::Button, "None").rect();
        let builtin = h.get_by_role_and_label(Role::Button, "Built in").rect();
        let custom = h.get_by_role_and_label(Role::Button, "Custom").rect();
        let add = h
            .get_by_role_and_label(Role::Button, "Add your picture…")
            .rect();
        let first = builtin.top() - none.bottom();
        let second = custom.top() - builtin.bottom();
        let third = add.top() - custom.bottom();
        assert!((first - second).abs() < 0.1, "None lost its caption slot");
        assert!((second - third).abs() < 0.1, "Add tile is misaligned");
    }

    #[test]
    fn caption_editor_fits_its_reserved_row() {
        let mut h = picker_harness(BackdropChoice::None);
        h.get_by_role_and_label(Role::Button, "Rename backdrop Custom")
            .click();
        h.run_steps(3);
        assert!(h.ctx.text_edit_focused(), "the caption editor takes focus");
        let picture = h.get_by_role_and_label(Role::Button, "Custom").rect();
        let editor = h
            .get_by_role_and_label(Role::TextInput, "Backdrop caption")
            .rect();
        assert!(
            editor.top() >= picture.bottom(),
            "the editor escaped above its caption row: {editor:?}"
        );
        assert!(
            editor.bottom() <= picture.bottom() + CAPTION_H,
            "the editor overlaps the next row or divider: {editor:?}"
        );
        assert!(
            (editor.height() - (CAPTION_H - 2.0)).abs() < 0.1,
            "the editor does not fill its reserved row: {editor:?}"
        );
        let output = h.output();
        let mut centres = Vec::new();
        for clipped in &output.shapes {
            visit_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::Text(text) = shape
                    && text.galley.job.text == "Custom"
                    && text.visual_bounding_rect().intersects(editor)
                {
                    centres.push(text.pos.y + text.galley.rect.height() * 0.5);
                }
            });
        }
        assert_eq!(
            centres.len(),
            1,
            "expected one painted caption: {centres:?}"
        );
        assert!(
            (centres[0] - editor.center().y).abs() <= 1.0,
            "caption text is not vertically centred: text {}, field {:?}",
            centres[0],
            editor
        );
    }

    #[test]
    fn custom_delete_asks_without_selecting_the_tile() {
        let mut h = picker_harness(BackdropChoice::Builtin(0));
        let tile = h.get_by_role_and_label(Role::Button, "Custom");
        let tile_rect = tile.rect();
        assert!(h.query_by_label("Remove picture").is_none());
        tile.hover();
        h.run_steps(2);
        let badge_rect = h.get_by_label("Remove picture").rect();
        assert!((tile_rect.right() - badge_rect.right() - DELETE_BADGE_INSET).abs() < 0.1);
        assert!((badge_rect.top() - tile_rect.top() - DELETE_BADGE_INSET).abs() < 0.1);
        h.hover_at(badge_rect.center());
        h.run_steps(2);
        assert_eq!(h.get_by_label("Remove picture").rect(), badge_rect);
        h.get_by_label("Remove picture").click();
        h.run_steps(2);
        assert_eq!(h.state().choice, BackdropChoice::Builtin(0));
        assert_eq!(
            h.state().out,
            [crate::ui_command::Sent::Ui(
                crate::ui_command::UiCommand::BackdropAskDelete(7)
            )]
        );
    }

    #[test]
    fn active_custom_delete_asks_and_focus_keeps_badge() {
        let mut h = picker_harness(BackdropChoice::Custom(7));
        h.get_by_role_and_label(Role::Button, "Custom").focus();
        h.run_steps(2);
        assert!(h.query_by_label("Remove picture").is_some());
        h.get_by_label("Remove picture").focus();
        h.run_steps(2);
        assert!(h.query_by_label("Remove picture").is_some());
        h.get_by_label("Remove picture").click();
        h.run_steps(2);
        assert_eq!(h.state().choice, BackdropChoice::Custom(7));
        assert_eq!(
            h.state().out,
            [crate::ui_command::Sent::Ui(
                crate::ui_command::UiCommand::BackdropAskDelete(7)
            )]
        );
    }

    #[test]
    fn non_custom_tiles_never_get_a_delete_badge() {
        let mut h = picker_harness(BackdropChoice::Builtin(0));
        for label in ["Built in", "None", "Add your picture…"] {
            h.get_by_role_and_label(Role::Button, label).hover();
            h.run_steps(2);
            assert!(h.query_by_label("Remove picture").is_none(), "{label}");
        }
    }
}
