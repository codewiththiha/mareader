//! Touch long-press selection shared by vocabulary and Notes rows.

use std::hash::Hash;

use egui::{Response, Ui};

/// Whether this frame selected the item, or consumes the release click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Outcome {
    pub selected: bool,
    pub consume_click: bool,
}

/// Selects `item` after a still primary press; dragging cancels the hold.
pub(super) fn long_press<T>(ui: &Ui, response: &Response, item: T) -> Outcome
where
    T: Copy + Eq + Hash + Send + Sync + 'static,
{
    const HOLD: f64 = 0.45;
    let key = egui::Id::new("space-row-long-press");
    let (now, start, pressed, released, moved) = ui.input(|input| {
        let pointer = &input.pointer;
        (
            input.time,
            pointer.press_start_time(),
            pointer.button_pressed(egui::PointerButton::Primary),
            pointer.button_released(egui::PointerButton::Primary),
            pointer.is_decidedly_dragging(),
        )
    });
    if pressed {
        ui.data_mut(|data| data.remove::<T>(key));
    }
    let fired = ui.data(|data| data.get_temp::<T>(key)) == Some(item);
    if released {
        if fired {
            ui.data_mut(|data| data.remove::<T>(key));
        }
        return Outcome {
            consume_click: fired,
            ..Outcome::default()
        };
    }
    let held = response.is_pointer_button_down_on()
        && response.ctx.input(|i| i.pointer.primary_down())
        && !moved;
    let Some(start) = start.filter(|_| held && !fired) else {
        return Outcome::default();
    };
    let left = HOLD - (now - start);
    if left > 0.0 {
        ui.ctx().request_repaint_after_secs(left as f32);
        return Outcome::default();
    }
    ui.data_mut(|data| data.insert_temp(key, item));
    Outcome {
        selected: true,
        consume_click: false,
    }
}
