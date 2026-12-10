//! Port of src/pager.lua.
//!
//! Signatures only; ported later by the pager/colorize team.

use std::io::Write;

/// pager(f, ...): global set at load time to usePager (stderr is a
/// terminal and LMOD_PAGER is found) or bypassPager.
pub fn pager(_f: &mut dyn Write, _s: &str) {
    todo!("pager.lua:pager")
}

/// bypassPager(f, ...): write `s` to `f`.
pub fn bypass_pager(_f: &mut dyn Write, _s: &str) {
    todo!("pager.lua:bypassPager")
}

/// usePager(f, ...): pipe `s` through the pager (output to stderr).
pub fn use_pager(_f: &mut dyn Write, _s: &str) {
    todo!("pager.lua:usePager")
}
