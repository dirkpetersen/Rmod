//! Port of settarg/BuildTarget.lua.

use std::collections::BTreeMap;

use crate::settarg::base_shell::SettargShell;
use crate::settarg::targ_value::TargValue;

/// TARG_* name -> value; None is Lua false (unset this TARG var).
pub type TargTbl = BTreeMap<String, Option<TargValue>>;

/// BuildTarget module (functions only, no state).
pub struct BuildTarget;

impl BuildTarget {
    /// BuildTarget.default_MACH()
    pub fn default_mach() -> String {
        todo!("BuildTarget.lua:default_MACH")
    }
    /// BuildTarget.default_OS()
    pub fn default_os() -> String {
        todo!("BuildTarget.lua:default_OS")
    }
    /// BuildTarget.default_HOST()
    pub fn default_host() -> String {
        todo!("BuildTarget.lua:default_HOST")
    }
    /// BuildTarget.default_BUILD_SCENARIO()
    pub fn default_build_scenario() -> String {
        todo!("BuildTarget.lua:default_BUILD_SCENARIO")
    }
    /// BuildTarget.buildTbl(targetTbl): targetTbl kind -> position (-1 = done).
    pub fn build_tbl(_target_tbl: &mut BTreeMap<String, i64>) -> TargTbl {
        todo!("BuildTarget.lua:buildTbl")
    }
    /// BuildTarget.exec(shell): fills option_tbl().env_vars_tbl.
    pub fn exec(_shell: &dyn SettargShell) {
        todo!("BuildTarget.lua:exec")
    }
}

/// l_readDotFiles: run settarg_rc.lua and user .settarg.lua (omnilua), merge into option_tbl().
fn l_read_dot_files() {
    todo!("BuildTarget.lua:l_readDotFiles")
}

/// l_string2Tbl: sort command line words into TARG_* kinds or TARG_EXTRA.
fn l_string2_tbl(_s: &str, _tbl: &mut TargTbl) {
    todo!("BuildTarget.lua:l_string2Tbl")
}
