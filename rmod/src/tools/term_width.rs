//! Port of tools/TermWidth.lua, tools/haveTermSupport.lua.

/// `TermWidth()`: LMOD_TERM_WIDTH, else tty size, else the default width.
pub fn term_width() -> usize {
    // shortcut: only LMOD_TERM_WIDTH or 80 (serializeTbl needs it now);
    // the staging port of TermWidth.lua replaces this body.
    std::env::var("LMOD_TERM_WIDTH").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(80)
}

/// `haveTermSupport()`
pub fn have_term_support() -> bool {
    todo!("haveTermSupport.lua:haveTermSupport")
}

/// `connected2Term()`: TERM set and stderr is a tty.
pub fn connected2_term() -> bool {
    todo!("haveTermSupport.lua:connected2Term")
}
