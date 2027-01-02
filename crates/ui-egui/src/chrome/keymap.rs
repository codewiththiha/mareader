//! Keyboard shortcuts. One table drives the handler, tooltips and cheat sheet.

use egui::{Context, Key, KeyboardShortcut, ModifierNames, Modifiers};

use crate::platform::Platform;
use crate::ui_command::Allows;
use crate::ui_command::{Commands, Sent, UiCommand, WindowCommand};
use mareader_engine::command::Command;
use mareader_engine::documents::Placement;
use mareader_engine::pane::{Arrow, ViewMode};
use mareader_engine::pane::{Fit, Step, ZoomCommand};
use mareader_engine::route::Route;
use mareader_settings::{KeyCombo, ShortcutAdd, ShortcutRow};

pub struct Binding {
    pub label: &'static str,
    pub shortcut: KeyboardShortcut,
    pub command: Sent,
}

/// Every bound shortcut; features add theirs here as they land.
pub fn bindings(platform: Platform) -> [Binding; 45] {
    // Each desktop's own full-screen key.
    let fullscreen = match platform {
        Platform::Mac => KeyboardShortcut::new(Modifiers::CTRL | Modifiers::MAC_CMD, Key::F),
        Platform::Windows | Platform::Gnome => KeyboardShortcut::new(Modifiers::NONE, Key::F11),
    };
    let (back_alt, forward_alt) = match platform {
        Platform::Mac => (
            KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowLeft),
            KeyboardShortcut::new(Modifiers::COMMAND, Key::ArrowRight),
        ),
        Platform::Windows | Platform::Gnome => (
            KeyboardShortcut::new(Modifiers::ALT, Key::ArrowLeft),
            KeyboardShortcut::new(Modifiers::ALT, Key::ArrowRight),
        ),
    };
    let (back_primary, forward_primary) = match platform {
        Platform::Mac => (
            KeyboardShortcut::new(Modifiers::COMMAND, Key::OpenBracket),
            KeyboardShortcut::new(Modifiers::COMMAND, Key::CloseBracket),
        ),
        Platform::Windows | Platform::Gnome => (back_alt, forward_alt),
    };
    let (back_secondary, forward_secondary) = match platform {
        Platform::Mac => (back_alt, forward_alt),
        Platform::Windows | Platform::Gnome => (
            KeyboardShortcut::new(Modifiers::COMMAND, Key::OpenBracket),
            KeyboardShortcut::new(Modifiers::COMMAND, Key::CloseBracket),
        ),
    };
    [
        Binding {
            label: "Back",
            shortcut: back_primary,
            command: Sent::Engine(Command::NavigateBack),
        },
        Binding {
            label: "Forward",
            shortcut: forward_primary,
            command: Sent::Engine(Command::NavigateForward),
        },
        Binding {
            label: "Back",
            shortcut: back_secondary,
            command: Sent::Engine(Command::NavigateBack),
        },
        Binding {
            label: "Forward",
            shortcut: forward_secondary,
            command: Sent::Engine(Command::NavigateForward),
        },
        Binding {
            label: "Command palette",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::K),
            command: Sent::Ui(UiCommand::ShowPalette),
        },
        Binding {
            label: "Open a file",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::O),
            command: Sent::Ui(UiCommand::ShowOpenDialog(Placement::Into)),
        },
        zoom("Zoom in", Modifiers::COMMAND, Key::Plus, ZOOM_IN),
        zoom("Zoom in", Modifiers::COMMAND, Key::Equals, ZOOM_IN),
        zoom("Zoom out", Modifiers::COMMAND, Key::Minus, ZOOM_OUT),
        zoom("Fit width", Modifiers::COMMAND, Key::Num0, FIT_WIDTH),
        // mareader's bare keys too, while nothing takes typing.
        zoom("Zoom in", Modifiers::NONE, Key::Plus, ZOOM_IN),
        zoom("Zoom in", Modifiers::NONE, Key::Equals, ZOOM_IN),
        zoom("Zoom out", Modifiers::NONE, Key::Minus, ZOOM_OUT),
        view("Single page", Key::Num1, ViewMode::Single),
        view("Vertical scroll", Key::Num2, ViewMode::Vertical),
        // Arrows and vim's keys; the first of each names it.
        arrow("Previous page", Key::ArrowLeft, Arrow::Left),
        arrow("Next page", Key::ArrowRight, Arrow::Right),
        arrow(UP, Key::ArrowUp, Arrow::Up),
        arrow(DOWN, Key::ArrowDown, Arrow::Down),
        arrow("Previous page", Key::H, Arrow::Left),
        arrow("Next page", Key::L, Arrow::Right),
        arrow(UP, Key::K, Arrow::Up),
        arrow(DOWN, Key::J, Arrow::Down),
        // Shift+Space first: a bare pattern ignores Shift.
        page("Back a screen", Modifiers::NONE, Key::PageUp, false),
        page("Forward a screen", Modifiers::NONE, Key::PageDown, true),
        page("Back a screen", Modifiers::SHIFT, Key::Space, false),
        page("Forward a screen", Modifiers::NONE, Key::Space, true),
        Binding {
            label: "Auto-scroll",
            shortcut: KeyboardShortcut::new(Modifiers::SHIFT, Key::A),
            command: Sent::Engine(Command::AutoScroll),
        },
        Binding {
            label: "First page",
            shortcut: KeyboardShortcut::new(Modifiers::NONE, Key::Home),
            command: Sent::Engine(Command::FirstPage),
        },
        Binding {
            label: "Last page",
            shortcut: KeyboardShortcut::new(Modifiers::NONE, Key::End),
            command: Sent::Engine(Command::LastPage),
        },
        Binding {
            label: "Settings",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma),
            command: Sent::Ui(UiCommand::ShowSettings),
        },
        Binding {
            label: "Keyboard shortcuts",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash),
            command: Sent::Ui(UiCommand::ShowShortcuts),
        },
        Binding {
            label: "Full screen",
            shortcut: fullscreen,
            command: Sent::Ui(UiCommand::Window(WindowCommand::ToggleFullscreen)),
        },
        // Before Find, whose pattern would take Shift too.
        Binding {
            label: "Distraction-free",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::F),
            command: Sent::Ui(UiCommand::Chromeless),
        },
        // After full screen, which macOS puts on Ctrl+Cmd+F.
        Binding {
            label: "Find",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::F),
            command: Sent::Ui(UiCommand::ShowFind),
        },
        // Shift first again: the bare key would take Shift+F3 too.
        step("Previous match", Modifiers::SHIFT, Key::F3, false),
        step("Next match", Modifiers::NONE, Key::F3, true),
        step(
            "Previous match",
            Modifiers::COMMAND | Modifiers::SHIFT,
            Key::G,
            false,
        ),
        step("Next match", Modifiers::COMMAND, Key::G, true),
        // Before Bookmark, whose pattern would take Shift too.
        Binding {
            label: "Dictionary",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::D),
            command: Sent::Ui(UiCommand::ShowDictionary),
        },
        Binding {
            label: "Bookmark this page",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND, Key::D),
            command: Sent::Engine(Command::Bookmark(None)),
        },
        // Where browsers put their own read-aloud.
        Binding {
            label: "Read aloud, or pause",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::U),
            command: Sent::Engine(Command::ToggleReadAloud),
        },
        Binding {
            label: "Previous pane",
            shortcut: KeyboardShortcut::new(Modifiers::SHIFT, Key::F6),
            command: Sent::Engine(Command::CyclePane { forward: false }),
        },
        Binding {
            label: "Next pane",
            shortcut: KeyboardShortcut::new(Modifiers::NONE, Key::F6),
            command: Sent::Engine(Command::CyclePane { forward: true }),
        },
        Binding {
            label: "Toggle sidebar",
            shortcut: KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::Z),
            command: Sent::Ui(UiCommand::ToggleSidebar),
        },
    ]
}

const MOD_CTRL: u8 = 1;
const MOD_ALT: u8 = 2;
const MOD_SHIFT: u8 = 4;
const MOD_COMMAND: u8 = 8;
const MOD_MAC_CMD: u8 = 16;

/// A shortcut as saved rows hold it.
pub fn combo_of(shortcut: &KeyboardShortcut) -> KeyCombo {
    let m = shortcut.modifiers;
    let mut mods = 0;
    if m.ctrl {
        mods |= MOD_CTRL;
    }
    if m.alt {
        mods |= MOD_ALT;
    }
    if m.shift {
        mods |= MOD_SHIFT;
    }
    if m.command {
        mods |= MOD_COMMAND;
    }
    if m.mac_cmd {
        mods |= MOD_MAC_CMD;
    }
    KeyCombo {
        mods,
        key: shortcut.logical_key.name().to_owned(),
    }
}

/// A pressed key with its modifiers, as saved rows hold it.
pub fn combo_from(modifiers: Modifiers, key: Key) -> KeyCombo {
    combo_of(&KeyboardShortcut::new(modifiers, key))
}

/// The shortcut a saved combo names; an unknown key keeps the default.
pub fn shortcut_of(combo: &KeyCombo) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    if combo.mods & MOD_CTRL != 0 {
        modifiers.ctrl = true;
    }
    if combo.mods & MOD_ALT != 0 {
        modifiers.alt = true;
    }
    if combo.mods & MOD_SHIFT != 0 {
        modifiers.shift = true;
    }
    if combo.mods & MOD_COMMAND != 0 {
        modifiers.command = true;
    }
    if combo.mods & MOD_MAC_CMD != 0 {
        modifiers.mac_cmd = true;
    }
    Key::from_name(&combo.key).map(|key| KeyboardShortcut::new(modifiers, key))
}

/// Whether two shortcuts name the same keys, command spellings aside.
pub fn same_key(a: &KeyboardShortcut, b: &KeyboardShortcut) -> bool {
    fn canon(m: Modifiers) -> (bool, bool, bool, bool) {
        let command = m.command || m.mac_cmd;
        (m.alt, m.shift, command, m.ctrl && !command)
    }
    a.logical_key == b.logical_key && canon(a.modifiers) == canon(b.modifiers)
}

/// The table by row: `None` where a row is removed.
pub fn rows(platform: Platform, saved: &[Option<ShortcutRow>]) -> Vec<Option<Binding>> {
    bindings(platform)
        .into_iter()
        .enumerate()
        .map(|(i, b)| match saved.get(i) {
            Some(Some(ShortcutRow::Cleared)) => None,
            Some(Some(ShortcutRow::Set(combo))) => Some(Binding {
                shortcut: shortcut_of(combo).unwrap_or(b.shortcut),
                ..b
            }),
            _ => Some(b),
        })
        .collect()
}

/// The table as saved rows and adds leave it: retaken, removed, or default.
pub fn effective(
    platform: Platform,
    saved: &[Option<ShortcutRow>],
    adds: &[ShortcutAdd],
) -> Vec<Binding> {
    let mut table: Vec<Binding> = rows(platform, saved).into_iter().flatten().collect();
    table.extend(adds.iter().filter_map(|add| added_binding(platform, add)));
    table
}

fn added_binding(platform: Platform, add: &ShortcutAdd) -> Option<Binding> {
    let base = bindings(platform)
        .into_iter()
        .find(|b| b.label == add.action)?;
    let shortcut = shortcut_of(&add.combo)?;
    Some(Binding { shortcut, ..base })
}

/// Whether any row differs from its default, or an add stands.
pub fn customized(platform: Platform, saved: &[Option<ShortcutRow>], adds: &[ShortcutAdd]) -> bool {
    rows(platform, saved)
        .iter()
        .zip(bindings(platform))
        .any(|(row, d)| match row {
            None => true,
            Some(b) => !same_key(&b.shortcut, &d.shortcut),
        })
        || adds.iter().any(|a| added_binding(platform, a).is_some())
}

fn saved_id() -> egui::Id {
    egui::Id::unique("keymap-saved")
}

/// The saved rows, as last remembered for tooltips and the sheet.
pub fn stored(ctx: &Context) -> Vec<Option<ShortcutRow>> {
    ctx.data(|d| d.get_temp(saved_id())).unwrap_or_default()
}

fn adds_id() -> egui::Id {
    egui::Id::unique("keymap-adds")
}

/// The added shortcuts, as last remembered alongside the saved rows.
pub fn stored_adds(ctx: &Context) -> Vec<ShortcutAdd> {
    ctx.data(|d| d.get_temp(adds_id())).unwrap_or_default()
}

pub fn remember(ctx: &Context, saved: &[Option<ShortcutRow>], adds: &[ShortcutAdd]) {
    ctx.data_mut(|d| {
        d.insert_temp(saved_id(), saved.to_vec());
        d.insert_temp(adds_id(), adds.to_vec());
    });
}

/// What a capture is listening for: a row, an added chip, or a new add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    Slot(usize),
    AddChip(usize),
    NewAdd(&'static str),
}

#[derive(Clone, Copy)]
struct Capture {
    target: CaptureTarget,
    seen: f64,
}

fn capture_id() -> egui::Id {
    egui::Id::unique("keymap-capture")
}

/// Starts listening for the keys that retake `target`.
pub fn begin_capture(ctx: &Context, target: CaptureTarget) {
    let seen = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(capture_id(), Some(Capture { target, seen })));
}

pub fn end_capture(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(capture_id(), None::<Capture>));
}

/// The target being retaken, while its page still draws it.
pub fn capturing(ctx: &Context) -> Option<CaptureTarget> {
    let state = ctx
        .data(|d| d.get_temp::<Option<Capture>>(capture_id()))
        .flatten()?;
    let now = ctx.input(|i| i.time);
    (now - state.seen < 1.0).then_some(state.target)
}

/// Keeps a capture alive while its page draws.
pub fn touch_capture(ctx: &Context) {
    if let Some(target) = capturing(ctx) {
        let seen = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(capture_id(), Some(Capture { target, seen })));
    }
}

/// One action on the settings page, with its rows in the table.
pub struct Action {
    pub label: &'static str,
    pub slots: Vec<usize>,
}

/// Every action by section, for the settings page.
pub fn actions(platform: Platform) -> Vec<(&'static str, Vec<Action>)> {
    let table = bindings(platform);
    let mut sections: Vec<(&str, Vec<Action>)> =
        SECTIONS.iter().map(|&name| (name, Vec::new())).collect();
    for (i, b) in table.iter().enumerate() {
        let name = section_of(&b.command);
        let Some((_, acts)) = sections.iter_mut().find(|(n, _)| *n == name) else {
            continue;
        };
        let found = acts
            .iter_mut()
            .find(|a| a.label == b.label && table[a.slots[0]].command == b.command);
        match found {
            Some(a) => a.slots.push(i),
            None => acts.push(Action {
                label: b.label,
                slots: vec![i],
            }),
        }
    }
    sections.retain(|(_, acts)| !acts.is_empty());
    sections
}

/// Along a column the up and down arrows scroll; elsewhere they turn.
const UP: &str = "Scroll up, or previous page";
const DOWN: &str = "Scroll down, or next page";

const ZOOM_IN: ZoomCommand = ZoomCommand::Step(Step::In);
const ZOOM_OUT: ZoomCommand = ZoomCommand::Step(Step::Out);
const FIT_WIDTH: ZoomCommand = ZoomCommand::Fit(Fit::Width);

fn zoom(label: &'static str, modifiers: Modifiers, key: Key, z: ZoomCommand) -> Binding {
    Binding {
        label,
        shortcut: KeyboardShortcut::new(modifiers, key),
        command: Sent::Engine(Command::Zoom(z)),
    }
}

fn view(label: &'static str, key: Key, mode: ViewMode) -> Binding {
    Binding {
        label,
        shortcut: KeyboardShortcut::new(Modifiers::COMMAND, key),
        command: Sent::Engine(Command::View(mode)),
    }
}

fn arrow(label: &'static str, key: Key, arrow: Arrow) -> Binding {
    Binding {
        label,
        shortcut: KeyboardShortcut::new(Modifiers::NONE, key),
        command: Sent::Engine(Command::Arrow(arrow)),
    }
}

fn step(label: &'static str, modifiers: Modifiers, key: Key, forward: bool) -> Binding {
    Binding {
        label,
        shortcut: KeyboardShortcut::new(modifiers, key),
        command: Sent::Ui(UiCommand::FindStep { forward }),
    }
}

/// Page keys: nearly a screen along a strip, a turn when paged.
fn page(label: &'static str, modifiers: Modifiers, key: Key, forward: bool) -> Binding {
    Binding {
        label,
        shortcut: KeyboardShortcut::new(modifiers, key),
        command: Sent::Engine(Command::Page { forward }),
    }
}

/// Keys that a focused text field types or moves its cursor by.
fn types(shortcut: &KeyboardShortcut) -> bool {
    use Key::{
        A, ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Equals, H, Home, J, K, L, Minus,
        PageDown, PageUp, Plus, Space,
    };
    let bare = shortcut.modifiers.is_none() || shortcut.modifiers == Modifiers::SHIFT;
    let cmd_arrow = shortcut.modifiers == Modifiers::COMMAND
        && matches!(shortcut.logical_key, ArrowLeft | ArrowRight);
    cmd_arrow
        || (bare
            && matches!(
                shortcut.logical_key,
                Plus | Equals
                    | A
                    | Minus
                    | ArrowLeft
                    | ArrowRight
                    | ArrowUp
                    | ArrowDown
                    | H
                    | J
                    | K
                    | L
                    | Space
                    | PageUp
                    | PageDown
                    | Home
                    | End
            ))
}

/// Arrows move egui's focus and Space presses buttons, while one has it.
fn steers(b: &Binding) -> bool {
    matches!(b.command, Sent::Engine(Command::Arrow(_))) || b.shortcut.logical_key == Key::Space
}

/// Whether a key that sends `arrow` is still held down.
pub fn held(
    input: &egui::InputState,
    arrow: Arrow,
    saved: &[Option<ShortcutRow>],
    adds: &[ShortcutAdd],
) -> bool {
    let want = Sent::Engine(Command::Arrow(arrow));
    effective(Platform::current(), saved, adds)
        .iter()
        .any(|b| b.command == want && input.key_down(b.shortcut.logical_key))
}

/// Keys handled elsewhere, listed so the reference is complete.
const LISTED: [(&str, &str); 4] = [
    ("Close a popover, window or sidebar", "Esc"),
    ("Move between controls", "Tab  Shift+Tab"),
    ("Press the focused control, link or mark", "Enter  Space"),
    ("Open the focused item's menu", "Shift+F10"),
];

/// Consumes this frame's shortcuts and queues their commands.
pub fn read(
    ctx: &Context,
    platform: Platform,
    route: Route,
    saved: &[Option<ShortcutRow>],
    adds: &[ShortcutAdd],
    out: &mut Commands,
) {
    remember(ctx, saved, adds);
    // A settings row being retaken takes every key until it settles.
    if capturing(ctx).is_some() || crate::image_viewer::is_open(ctx) {
        return;
    }
    // Behind the cheat sheet or palette only its own key acts.
    let sheet = crate::shortcuts::is_open(ctx);
    let palette = crate::palette::is_open(ctx);
    let modal = crate::z_order::modal_open(ctx);
    // A focused button wants Space and the arrows, not every key.
    let typing = ctx.text_edit_focused();
    // An open side list steers the arrows even with no field of its own up.
    let focused = ctx.memory(|m| m.focused().is_some())
        || egui::Popup::is_any_open(ctx)
        || crate::side_list::holds_escape(ctx);
    // Keys the route ignores stay unconsumed, for the page's own widgets.
    for b in effective(platform, saved, adds)
        .into_iter()
        .filter(|b| route.allows(&b.command))
        .filter(|b| !sheet || b.command == Sent::Ui(UiCommand::ShowShortcuts))
        .filter(|b| !palette || b.command == Sent::Ui(UiCommand::ShowPalette))
        .filter(|b| !modal || is_modal_allowed(&b.command))
    {
        if (typing && types(&b.shortcut)) || (focused && steers(&b)) || (modal && steers(&b)) {
            continue;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&b.shortcut)) {
            out.push(b.command);
        }
    }
}

fn is_modal_allowed(cmd: &Sent) -> bool {
    matches!(
        cmd,
        Sent::Ui(
            UiCommand::ShowShortcuts
                | UiCommand::ShowSettings
                | UiCommand::CloseSettings
                | UiCommand::Window(_)
        )
    )
}

/// Modifier words with key symbols: `Ctrl+,`, not `Ctrl+Comma`.
const WORDS: ModifierNames<'static> = ModifierNames {
    is_short: true,
    concat: "+",
    ..ModifierNames::NAMES
};

/// `⌘,` on macOS, `Ctrl+,` elsewhere.
pub fn text(platform: Platform, shortcut: &KeyboardShortcut) -> String {
    let text = match platform {
        Platform::Mac => shortcut.format(&ModifierNames::SYMBOLS, true),
        Platform::Windows | Platform::Gnome => shortcut.format(&WORDS, false),
    };
    // egui's arrow glyphs are media triangles, tiny beside the letters.
    let arrows = [('⏴', '←'), ('⏵', '→'), ('⏶', '↑'), ('⏷', '↓')];
    arrows
        .iter()
        .fold(text, |t, (from, to)| t.replace(*from, &to.to_string()))
}

/// The shortcut that sends `command`, for its tooltip or menu row.
pub fn hint(ctx: &Context, platform: Platform, command: &Sent) -> Option<String> {
    effective(platform, &stored(ctx), &stored_adds(ctx))
        .iter()
        .find(|b| b.command == *command)
        .map(|b| text(platform, &b.shortcut))
}

/// One action on the cheat sheet, with every key that sends it.
pub struct Entry {
    pub label: &'static str,
    pub keys: Vec<String>,
}

/// A named group of the cheat sheet.
pub struct Section {
    pub name: &'static str,
    pub entries: Vec<Entry>,
}

/// The cheat sheet's groups, in reading order.
const SECTIONS: [&str; 6] = [
    "Moving around",
    "View",
    "Find",
    "General",
    "Panes",
    CONTROLS,
];
const CONTROLS: &str = "Controls";

fn section_of(command: &Sent) -> &'static str {
    use mareader_engine::command::Command as I;
    match command {
        Sent::Engine(
            I::NavigateBack
            | I::NavigateForward
            | I::Arrow(_)
            | I::Page { .. }
            | I::FirstPage
            | I::LastPage,
        ) => "Moving around",
        Sent::Engine(I::Zoom(_) | I::View(_) | I::AutoScroll) => "View",
        Sent::Ui(UiCommand::Chromeless | UiCommand::Window(_)) => "View",
        Sent::Ui(UiCommand::ShowFind | UiCommand::FindStep { .. }) => "Find",
        Sent::Engine(I::CyclePane { .. }) => "Panes",
        _ => "General",
    }
}

/// The cheat sheet: each action once, under its group, with all its keys.
pub fn sheet(ctx: &Context, platform: Platform) -> Vec<Section> {
    let saved = stored(ctx);
    let mut sections: Vec<Section> = SECTIONS
        .iter()
        .map(|&name| Section {
            name,
            entries: Vec::new(),
        })
        .collect();
    let mut listed = |b: &Binding| {
        let name = section_of(&b.command);
        let Some(section) = sections.iter_mut().find(|s| s.name == name) else {
            return;
        };
        let keys = text(platform, &b.shortcut);
        match section.entries.iter_mut().find(|e| e.label == b.label) {
            Some(e) if !e.keys.contains(&keys) => e.keys.push(keys),
            Some(_) => {}
            None => section.entries.push(Entry {
                label: b.label,
                keys: vec![keys],
            }),
        }
    };
    for (i, row) in rows(platform, &saved).into_iter().enumerate() {
        let Some(b) = row else {
            continue;
        };
        // `=` is the unshifted `+`: listed once, unless retaken by hand.
        if b.shortcut.logical_key == Key::Equals && !matches!(saved.get(i), Some(Some(_))) {
            continue;
        }
        listed(&b);
    }
    for add in stored_adds(ctx) {
        if let Some(b) = added_binding(platform, &add) {
            listed(&b);
        }
    }
    if let Some(controls) = sections.iter_mut().find(|s| s.name == CONTROLS) {
        controls.entries = LISTED
            .iter()
            .map(|&(label, keys)| Entry {
                label,
                keys: keys.split("  ").map(str::to_owned).collect(),
            })
            .collect();
    }
    sections.retain(|s| !s.entries.is_empty());
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_read_in_each_desktops_words() {
        let ctx = Context::default();
        let settings = Sent::Ui(UiCommand::ShowSettings);
        assert_eq!(hint(&ctx, Platform::Mac, &settings).as_deref(), Some("⌘,"));
        assert_eq!(
            hint(&ctx, Platform::Windows, &settings).as_deref(),
            Some("Ctrl+,")
        );
        let full = Sent::Ui(UiCommand::Window(WindowCommand::ToggleFullscreen));
        assert_eq!(hint(&ctx, Platform::Gnome, &full).as_deref(), Some("F11"));
        assert_eq!(hint(&ctx, Platform::Mac, &full).as_deref(), Some("⌃⌘F"));
        assert_eq!(
            hint(&ctx, Platform::Mac, &Sent::Ui(UiCommand::ShowLibrary)),
            None
        );
        let open = Sent::Ui(UiCommand::ShowOpenDialog(Placement::Into));
        assert_eq!(
            hint(&ctx, Platform::Gnome, &open).as_deref(),
            Some("Ctrl+O")
        );
        let zoom_in = Sent::Engine(Command::Zoom(ZOOM_IN));
        assert_eq!(hint(&ctx, Platform::Mac, &zoom_in).as_deref(), Some("⌘+"));
        let fit = Sent::Engine(Command::Zoom(FIT_WIDTH));
        assert_eq!(
            hint(&ctx, Platform::Windows, &fit).as_deref(),
            Some("Ctrl+0")
        );
        let back = Sent::Engine(Command::NavigateBack);
        assert_eq!(hint(&ctx, Platform::Mac, &back).as_deref(), Some("⌘["));
        assert_eq!(
            hint(&ctx, Platform::Windows, &back).as_deref(),
            Some("Alt+←")
        );
    }

    #[test]
    fn sidebar_shortcut_uses_platform_modifier_names() {
        let command = Sent::Ui(UiCommand::ToggleSidebar);
        let mac = bindings(Platform::Mac)
            .into_iter()
            .find(|b| b.command == command)
            .expect("sidebar shortcut");
        assert_eq!(text(Platform::Mac, &mac.shortcut), "⌥⌘Z");
        for platform in [Platform::Windows, Platform::Gnome] {
            let binding = bindings(platform)
                .into_iter()
                .find(|b| b.command == command)
                .expect("sidebar shortcut");
            assert_eq!(text(platform, &binding.shortcut), "Ctrl+Alt+Z");
        }
        let groups = actions(Platform::Mac);
        assert!(
            groups
                .iter()
                .flat_map(|(_, acts)| acts)
                .any(|a| a.label == "Toggle sidebar"),
            "Settings lists the sidebar action"
        );
    }

    #[test]
    fn the_sheet_lists_each_action_once_with_all_its_keys() {
        let ctx = Context::default();
        let sheet = sheet(&ctx, Platform::Mac);
        let entries = || sheet.iter().flat_map(|s| &s.entries);
        let back = entries().find(|e| e.label == "Back");
        assert!(back.is_some_and(|e| e.keys == ["⌘[", "⌘←"]));
        let zoom_in: Vec<_> = entries().filter(|e| e.label == "Zoom in").collect();
        assert_eq!(zoom_in.len(), 1);
        assert_eq!(zoom_in[0].keys, ["⌘+", "+"], "= is listed as +");
        let next = entries().find(|e| e.label == "Next page");
        assert!(next.is_some_and(|e| e.keys.len() == 2), "the arrow and L");
        let names: Vec<_> = sheet.iter().map(|s| s.name).collect();
        assert_eq!(names, SECTIONS);
        let previous = entries().find(|e| e.label == "Previous page");
        assert!(
            previous.is_some_and(|e| e.keys == ["←", "H"]),
            "real arrows"
        );
        let tab = entries().find(|e| e.label == "Move between controls");
        assert!(tab.is_some_and(|e| e.keys == ["Tab", "Shift+Tab"]));
        let own = hint(&ctx, Platform::Gnome, &Sent::Ui(UiCommand::ShowShortcuts));
        assert_eq!(own.as_deref(), Some("Ctrl+/"));
        let dict = entries().find(|e| e.label == "Dictionary");
        assert!(dict.is_some_and(|e| e.keys == ["⇧⌘D"]), "listed once");
    }

    #[test]
    fn combos_round_trip_through_their_names() {
        for shortcut in [
            KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::G),
            KeyboardShortcut::new(Modifiers::NONE, Key::ArrowLeft),
            KeyboardShortcut::new(Modifiers::ALT, Key::F6),
            KeyboardShortcut::new(Modifiers::NONE, Key::Comma),
            KeyboardShortcut::new(Modifiers::SHIFT, Key::Space),
            KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals),
            KeyboardShortcut::new(Modifiers::CTRL, Key::Num0),
        ] {
            assert_eq!(shortcut_of(&combo_of(&shortcut)), Some(shortcut));
        }
    }

    #[test]
    fn retaken_and_removed_rows_leave_the_table() {
        let find = Sent::Ui(UiCommand::ShowFind);
        let row = bindings(Platform::Mac)
            .iter()
            .position(|b| b.command == find)
            .expect("find row");
        let ctx = Context::default();
        let mut saved = vec![None; row + 1];
        saved[row] = Some(ShortcutRow::Set(KeyCombo {
            mods: MOD_COMMAND | MOD_MAC_CMD,
            key: "F5".to_owned(),
        }));
        let table = effective(Platform::Mac, &saved, &[]);
        let taken = table.iter().find(|b| b.command == find).expect("find kept");
        assert!(same_key(
            &taken.shortcut,
            &KeyboardShortcut::new(Modifiers::COMMAND, Key::F5)
        ));
        remember(&ctx, &saved, &[]);
        assert_eq!(hint(&ctx, Platform::Mac, &find).as_deref(), Some("⌘F5"));
        assert!(customized(Platform::Mac, &saved, &[]));
        saved[row] = Some(ShortcutRow::Cleared);
        assert!(
            effective(Platform::Mac, &saved, &[])
                .iter()
                .all(|b| b.command != find)
        );
        remember(&ctx, &saved, &[]);
        assert_eq!(hint(&ctx, Platform::Mac, &find), None);
        assert!(!customized(Platform::Mac, &[], &[]));
    }

    #[test]
    fn sidebar_shortcut_can_be_retaken() {
        let command = Sent::Ui(UiCommand::ToggleSidebar);
        let row = bindings(Platform::Mac)
            .iter()
            .position(|b| b.command == command)
            .expect("sidebar row");
        let mut saved = vec![None; row + 1];
        saved[row] = Some(ShortcutRow::Set(KeyCombo {
            mods: MOD_COMMAND | MOD_ALT,
            key: "F5".to_owned(),
        }));
        let table = rows(Platform::Mac, &saved);
        assert!(
            table[row]
                .as_ref()
                .is_some_and(|b| { b.command == command && b.shortcut.logical_key == Key::F5 })
        );
        assert!(customized(Platform::Mac, &saved, &[]));
    }

    #[test]
    fn added_shortcuts_join_the_table_and_the_sheet() {
        let adds = vec![ShortcutAdd {
            action: "Zoom in".to_owned(),
            combo: KeyCombo {
                mods: MOD_COMMAND | MOD_MAC_CMD,
                key: "F6".to_owned(),
            },
        }];
        let ctx = Context::default();
        remember(&ctx, &[], &adds);
        assert!(customized(Platform::Mac, &[], &adds));
        let zoom = Sent::Engine(Command::Zoom(ZOOM_IN));
        let f6 = KeyboardShortcut::new(Modifiers::COMMAND, Key::F6);
        assert!(
            effective(Platform::Mac, &[], &adds)
                .iter()
                .any(|b| b.command == zoom && same_key(&b.shortcut, &f6))
        );
        let sheet = sheet(&ctx, Platform::Mac);
        let entry = sheet
            .iter()
            .flat_map(|s| &s.entries)
            .find(|e| e.label == "Zoom in")
            .expect("zoom listed");
        assert!(entry.keys.iter().any(|k| k == "⌘F6"), "sheet lists the add");
        let bogus = vec![ShortcutAdd {
            action: "No such action".to_owned(),
            combo: KeyCombo {
                mods: MOD_COMMAND,
                key: "F6".to_owned(),
            },
        }];
        assert!(!customized(Platform::Mac, &[], &bogus));
    }

    #[test]
    fn actions_group_their_slots_under_their_sections() {
        let groups = actions(Platform::Mac);
        let back = groups
            .iter()
            .flat_map(|(_, acts)| acts)
            .find(|a| a.label == "Back")
            .expect("back action");
        assert_eq!(back.slots.len(), 2);
        let zoom = groups
            .iter()
            .flat_map(|(_, acts)| acts)
            .find(|a| a.label == "Zoom in")
            .expect("zoom action");
        assert_eq!(zoom.slots.len(), 4);
        let names: Vec<_> = groups.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, SECTIONS[..SECTIONS.len() - 1]);
    }

    #[test]
    fn modal_open_blocks_route_navigation_commands() {
        let ctx = Context::default();
        crate::z_order::register(
            &ctx,
            crate::z_order::Tier::Modal,
            crate::z_order::layer(crate::z_order::Tier::Modal, egui::Id::unique("test-modal")),
        );
        let mut commands = Vec::new();
        read(&ctx, Platform::Mac, Route::Reader, &[], &[], &mut commands);
        assert!(commands.is_empty());
    }
}
