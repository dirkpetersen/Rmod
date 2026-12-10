//! Port of src/colorize.lua.
//!
//! Signatures only; ported later by the pager/colorize team.

/// colorize(color, ...): global set by colorize_init to full_colorize or plain.
/// `color` is a key of FcolorT or `hidden`/`forbid`/`nearly`; None = no color.
pub fn colorize(_color: Option<&str>, _s: &str) -> String {
    todo!("colorize.lua:colorize")
}

/// full_colorize(color, ...): wrap `s` in ANSI color codes.
pub fn full_colorize(_color: Option<&str>, _s: &str) -> String {
    todo!("colorize.lua:full_colorize")
}

/// plain(color, ...): `s` unchanged.
pub fn plain(_color: Option<&str>, _s: &str) -> String {
    todo!("colorize.lua:plain")
}

/// colorize_kind(): "unknown", "full" or "plain".
pub fn colorize_kind() -> &'static str {
    todo!("colorize.lua:colorize_kind")
}

/// colorize_init(): pick full or plain from LMOD_COLORIZE and the terminal.
pub fn colorize_init() {
    todo!("colorize.lua:colorize_init")
}
