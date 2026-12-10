//! Port of src/mrc_load.lua.

use crate::lval::LTbl;

/// myMRC_file(): the RC file being read.
pub fn my_mrc_file() -> Option<String> {
    todo!("mrc_load.lua:myMRC_file")
}

/// mrc_load(fn): run a .modulerc(.lua) file (TCL ones via RC2lua.tcl) and
/// return ModA, the list of {action = ..., ...} entries.
pub fn mrc_load(_fn: &str) -> Vec<LTbl> {
    todo!("mrc_load.lua:mrc_load")
}
