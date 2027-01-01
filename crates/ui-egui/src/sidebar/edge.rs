//! The resizable sidebar's clickable edge.

use super::*;

const HIT_WIDTH: f32 = 8.0;

impl Sidebar {
    /// The clickable edge: a press toggles the rail, a drag resizes it.
    pub(super) fn edge(&mut self, ui: &mut Ui, rail: Rect, cx: &RailContext, out: &mut Commands) {
        let t = Tokens::get(ui.ctx());
        let mut line = Stroke::new(1.0, t.line);
        if self.open {
            let hit = Rect::from_min_max(pos2(rail.right() - HIT_WIDTH, rail.top()), rail.max);
            let r = ui.interact(
                hit,
                Id::unique("sidebar-toggle-edge"),
                Sense::click_and_drag(),
            );
            let (label, hint) = if self.docked {
                (
                    "Close sidebar at edge",
                    "Click to close sidebar · drag to resize",
                )
            } else {
                (
                    "Keep sidebar open at edge",
                    "Click to keep sidebar open · drag to resize",
                )
            };
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            let held = r.dragged_primary() || r.drag_stopped_primary();
            if r.hovered() || held {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter()
                    .rect_filled(hit, 0.0, t.accent.gamma_multiply(0.10));
                line = Stroke::new(2.0, t.accent.gamma_multiply(0.7));
            }
            let (lo, hi) = mareader_settings::ChromeSettings::SIDEBAR_WIDTH;
            if r.drag_started_primary() {
                self.drag_width = Some(self.full_width(cx));
                self.drag_dx = 0.0;
            }
            if r.dragged_primary() {
                self.drag_dx += r.drag_delta().x;
                let now = self.drag_width.unwrap_or(cx.width);
                self.drag_width = Some((now + r.drag_delta().x).clamp(lo, hi));
            }
            let travelled = self.drag_dx.abs();
            if r.drag_stopped_primary() {
                if let Some(w) = self.drag_width.take()
                    && travelled > 4.0
                    && (w - cx.width).abs() > 0.5
                {
                    super::set_width(out, w.round(), cx.space);
                }
                self.drag_dx = 0.0;
            }
            if r.clicked() && travelled <= 4.0 {
                let command = if self.docked {
                    UiCommand::ToggleSidebar
                } else {
                    UiCommand::OpenSidebar(None)
                };
                out.push(Sent::Ui(command));
            }
            r.on_hover_text_at_pointer(hint);
        }
        ui.painter().vline(rail.right() - 0.5, rail.y_range(), line);
    }
}
