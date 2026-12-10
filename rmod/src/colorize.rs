//! Port of src/colorize.lua.

use crate::tools::cosmic;
use crate::tools::term_width::connected2_term;
use std::cell::Cell;

thread_local! {
    /// `s_colorize_kind`: "unknown" until colorize_init, then "full" or "plain".
    static KIND: Cell<&'static str> = const { Cell::new("unknown") };
}

/// colorize(color, ...): full_colorize after colorize_init chose "full", else plain.
/// `color` is a key of FcolorT or `hidden`/`forbid`/`nearly`; None = no color.
pub fn colorize(color: Option<&str>, s: &str) -> String {
    if colorize_kind() == "full" {
        full_colorize(color, s)
    } else {
        plain(color, s)
    }
}

/// full_colorize(color, ...): wrap `s` in ANSI color codes.
pub fn full_colorize(color: Option<&str>, s: &str) -> String {
    let italic = cosmic::value("LMOD_HIDDEN_ITALIC").as_deref() == Some("yes");
    colorize_args(true, italic, color, &[s])
}

/// plain(color, ...): `s` unchanged.
pub fn plain(_color: Option<&str>, s: &str) -> String {
    s.to_string()
}

/// colorize_kind(): "unknown", "full" or "plain".
pub fn colorize_kind() -> &'static str {
    KIND.with(|k| k.get())
}

/// colorize_init(): pick full or plain from LMOD_COLORIZE and the terminal.
pub fn colorize_init() {
    let c = cosmic::value("LMOD_COLORIZE").unwrap_or_default();
    KIND.with(|k| k.set(if use_color(&c, connected2_term()) { "full" } else { "plain" }));
}

/// colorize_init: true means use `full_colorize`, false means `plain`.
/// `lmod_colorize` is the lower-cased LMOD_COLORIZE value (default "yes").
pub fn use_color(lmod_colorize: &str, connected_to_term: bool) -> bool {
    lmod_colorize == "force" || (connected_to_term && lmod_colorize == "yes")
}

/// `colorize(color, ...)`. `full` selects full_colorize vs plain; `hidden_italic` is LMOD_HIDDEN_ITALIC == "yes".
/// Unknown colors give no escape prefix (Lua raises an error there).
pub fn colorize_args(full: bool, hidden_italic: bool, color: Option<&str>, args: &[&str]) -> String {
    let Some(color) = color.filter(|_| full && !args.is_empty()) else {
        return args.concat();
    };
    let fg = |code: u8| format!("[1;3{code}");
    let bg = |code: u8| format!("[1;4{code}");
    let code = |c: &str| ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"]
        .iter()
        .position(|&n| n == c)
        .map(|p| p as u8);
    let (fore, back) = match (code(color), color) {
        (Some(c), _) => (fg(c), None),
        (None, "none") => ("[0".to_string(), None),
        (None, "hidden") => ((if hidden_italic { "[3" } else { "[2" }).to_string(), None),
        (None, "forbid") => (fg(3), Some(bg(1))),
        (None, "nearly") => (fg(1), Some(bg(3))),
        _ => (String::new(), None),
    };
    let mut s = format!("\x1b{fore}m");
    if let Some(b) = back {
        s += &format!("\x1b{b}m");
    }
    s + &args.concat() + "\x1b[0m"
}

