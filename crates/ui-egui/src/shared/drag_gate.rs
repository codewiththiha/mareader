//! Single injection point for Primary-button gating of drag and pointer-down.

//! egui 0.36 `Response` flags for `drag_started`/`dragged`/`drag_stopped` and
//! `is_pointer_button_down_on` are NOT button-gated — back/forward (Extra1/Extra2)
//! buttons trigger them too. This trait defines the gating rule ONCE so every
//! call site goes through a Primary-only check. Replace `dragged()` etc. with
//! the corresponding `dragged_primary()` method.

use egui::{PointerButton, Response};

pub trait DragGate {
    fn drag_started_primary(&self) -> bool;
    fn dragged_primary(&self) -> bool;
    fn drag_stopped_primary(&self) -> bool;
    fn pointer_down_primary(&self) -> bool;
}

impl DragGate for Response {
    fn drag_started_primary(&self) -> bool {
        self.drag_started_by(PointerButton::Primary)
    }

    fn dragged_primary(&self) -> bool {
        self.dragged_by(PointerButton::Primary)
    }

    fn drag_stopped_primary(&self) -> bool {
        self.drag_stopped_by(PointerButton::Primary)
    }

    fn pointer_down_primary(&self) -> bool {
        self.is_pointer_button_down_on() && self.ctx.input(|i| i.pointer.primary_down())
    }
}
