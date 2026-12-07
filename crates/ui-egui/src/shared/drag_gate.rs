//! Primary-button gating for drag and pointer-down.

//! egui 0.36 drag flags are not button-gated.
//! Extra1/Extra2 trigger them too.
//! This trait gates to Primary once, for all call sites.
//! Replace dragged() etc. with dragged_primary().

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
