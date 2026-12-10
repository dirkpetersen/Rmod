//! Port of src/loadModuleFile.lua.

use crate::lval::LTbl;

/// The argument table `t` of loadModuleFile(t).
#[derive(Debug, Clone, Default)]
pub struct LoadArgs {
    /// `file`: modulefile path (.lua or TCL).
    pub file: String,
    /// `shell`: shell name passed to tcl2lua (`-s`).
    pub shell: String,
    /// `mList`: active modules joined with ":" (tcl2lua `-l`).
    pub m_list: Option<String>,
    /// `help`: pass `-h` to tcl2lua.
    pub help: bool,
    /// `reportErr`: LmodError when the modulefile fails.
    pub report_err: bool,
    /// `forbiddenT` from mname:forbiddenT() (`forbiddenState`, `message`,
    /// `nearlymessage`, `after`). Empty = not forbidden.
    pub forbidden_t: LTbl,
}

/// loadModuleFile(t): evaluate a modulefile in the sandbox.
/// Returns false when the modulefile called LmodBreak().
pub fn load_module_file(_t: &LoadArgs) -> bool {
    todo!("loadModuleFile.lua:loadModuleFile")
}
