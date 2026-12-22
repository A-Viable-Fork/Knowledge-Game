// Role: say in one sentence why the window cannot open: no display to open it on, or no graphics driver to draw it.
// Contract: `explain()` is called once, before the app is built. After it, a start that fails for one of these two
//   reasons prints that sentence, with the panic's first line after it, and exits with NO_DISPLAY or NO_DRIVER;
//   every other panic is reported as before.
// Invariant: Bevy gives no error to catch here, only a panic, so a cause is known by the panic's text. Cargo.toml
//   pins the exact Bevy version; `tests/start.rs` holds the display's text, and a Bevy upgrade must check both.

pub const NO_DRIVER: i32 = 5;
pub const NO_DISPLAY: i32 = 6;

fn cause(panic: &str) -> Option<(i32, &'static str)> {
    if panic.starts_with("Unable to find a GPU") || panic.starts_with("Failed to create wgpu surface") {
        Some((NO_DRIVER, "no graphics driver can draw here; the starfield needs a Vulkan driver"))
    } else if panic.starts_with("Failed to build event loop") {
        Some((NO_DISPLAY, "no display to open a window on; WAYLAND_DISPLAY or DISPLAY must name one that is running"))
    } else {
        None
    }
}

pub fn explain() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = info.payload_as_str().unwrap_or_default();
        if let Some((code, sentence)) = cause(text) {
            eprintln!("atlas: {sentence} ({})", text.lines().next().unwrap_or_default());
            std::process::exit(code);
        }
        before(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_known_causes_are_explained() {
        assert_eq!(cause("Unable to find a GPU! Make sure you have installed required drivers!").unwrap().0, NO_DRIVER);
        assert_eq!(cause("Failed to build event loop: Os(...)").unwrap().0, NO_DISPLAY);
        assert_eq!(cause("index out of bounds: the len is 0 but the index is 0"), None);
    }
}
