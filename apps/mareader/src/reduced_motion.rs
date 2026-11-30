//! Whether the system asks apps for less motion, read once at launch.

// Each desktop's own tool answers: no `unsafe`. No answer, normal motion.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Desktop {
    Macos,
    Windows,
    Linux,
}

fn current_desktop() -> Option<Desktop> {
    if cfg!(target_os = "macos") {
        Some(Desktop::Macos)
    } else if cfg!(windows) {
        Some(Desktop::Windows)
    } else if cfg!(target_os = "linux") {
        Some(Desktop::Linux)
    } else {
        None
    }
}

/// Asks off the UI thread, then stores the answer and wakes a frame.
pub fn watch(flag: Arc<AtomicBool>, ctx: egui::Context) {
    let asked = std::thread::Builder::new()
        .name("reduced-motion".into())
        .spawn(move || {
            if ask().is_some_and(|reduced| reduced) {
                flag.store(true, Ordering::Relaxed);
                ctx.request_repaint();
            }
        });
    if let Err(e) = asked {
        eprintln!("mareader: couldn't ask about reduced motion: {e}");
    }
}

/// The system's answer, or none when it can't be read.
fn ask() -> Option<bool> {
    let desktop = current_desktop()?;
    let (program, args) = question(desktop);
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // No console window flashes up behind the app.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.output().ok()?;
    out.status.success().then_some(())?;
    answer(desktop, &String::from_utf8_lossy(&out.stdout))
}

/// The command that reads this desktop's setting.
fn question(desktop: Desktop) -> (&'static str, &'static [&'static str]) {
    match desktop {
        Desktop::Macos => (
            "defaults",
            &["read", "com.apple.universalaccess", "reduceMotion"],
        ),
        Desktop::Windows => {
            const KEY: &str = r"HKCU\Control Panel\Desktop\WindowMetrics";
            ("reg", &["query", KEY, "/v", "MinAnimate"])
        }
        Desktop::Linux => {
            const SCHEMA: &str = "org.gnome.desktop.interface";
            ("gsettings", &["get", SCHEMA, "enable-animations"])
        }
    }
}

/// Reads the tool's output for `desktop`.
fn answer(desktop: Desktop, out: &str) -> Option<bool> {
    let out = out.trim();
    match desktop {
        Desktop::Macos => Some(out == "1"),
        Desktop::Windows => {
            let value = out.split_whitespace().last()?;
            Some(value == "0")
        }
        Desktop::Linux => match out {
            "false" => Some(true),
            "true" => Some(false),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Desktop, answer};

    #[test]
    fn desktop_motion_outputs_parse_across_platforms() {
        assert_eq!(answer(Desktop::Macos, "1\n"), Some(true));
        assert_eq!(answer(Desktop::Macos, "0\n"), Some(false));
        assert_eq!(
            answer(Desktop::Windows, "    MinAnimate    REG_SZ    0\r\n"),
            Some(true)
        );
        assert_eq!(
            answer(Desktop::Windows, "    MinAnimate    REG_SZ    1\r\n"),
            Some(false)
        );
        assert_eq!(answer(Desktop::Windows, "\r\n"), None);
        assert_eq!(answer(Desktop::Linux, "false\n"), Some(true));
        assert_eq!(answer(Desktop::Linux, "true\n"), Some(false));
        assert_eq!(answer(Desktop::Linux, "No such schema"), None);
    }
}
