//! Port of src/MC_ComputeHash.lua.
//!
//! Collects the module commands that matter for the hash into ShowResultsA.

use std::{cell::RefCell, rc::Rc};

use crate::lval::{LTbl, LVal};
use crate::main_control::{self, MainControl, McState, MRef};
use crate::mc::show::{pack, show_a, show_results_push};
use crate::modfuncs::ArgT;
use crate::utils::show_cmd_str;

/// MC_ComputeHash object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCComputeHash {
    state: RefCell<McState>,
}

impl MCComputeHash {
    /// MC_ComputeHash:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCComputeHash { state: RefCell::new(McState::new(mode)) }
    }
}

/// l_ShowCmd(name, t[1], t[2], t.delim), only for MODULEPATH.
fn show_mpath(name: &str, a: &ArgT) {
    if a.str(1).as_deref() != Some("MODULEPATH") {
        return;
    }
    let vals = [a.pos.first().cloned().flatten(), a.pos.get(1).cloned().flatten(), a.get("delim").cloned()];
    show_results_push(show_cmd_str(name, &pack(&vals)));
}

#[allow(unused_variables)]
impl MainControl for MCComputeHash {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_ComputeHash" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "load" }
    /// setenv = MainControl.setenv_env
    fn setenv(&self, a: &ArgT) { main_control::setenv_env(self, a) }
    /// unsetenv = MainControl.quiet
    fn unsetenv(&self, a: &ArgT) {}
    /// pushenv = MainControl.setenv_env
    fn pushenv(&self, a: &ArgT) { main_control::setenv_env(self, a) }
    fn prepend_path(&self, a: &ArgT) { show_mpath("prepend_path", a) }
    fn append_path(&self, a: &ArgT) { show_mpath("append_path", a) }
    fn remove_path(&self, a: &ArgT) { show_mpath("remove_path", a) }
    fn set_alias(&self, name: &str, value: &str) {}
    fn unset_alias(&self, name: &str, value: &str) {}
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    fn add_property(&self, name: &str, value: &str) {}
    fn remove_property(&self, name: &str, value: &str) {}
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { show_a("load", m_a) }
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { show_a("load", m_a) }
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { show_a("load_any", m_a) }
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { show_a("try_load", m_a) }
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { show_a("unload", m_a) }
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { show_a("always_load", m_a) }
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { show_a("always_unload", m_a) }
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { show_a("depends_on", m_a) }
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { show_a("depends_on_any", m_a) }
    /// prereq = M.depends_on when MODULES_AUTO_HANDLING, else quiet
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() { self.depends_on(m_a) } else { Vec::new() }
    }
    /// prereq_any = M.depends_on_any when MODULES_AUTO_HANDLING, else quiet
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() { self.depends_on_any(m_a) } else { Vec::new() }
    }
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> {
        show_results_push(show_cmd_str("mgrload", &pack(&[Some(required.into()), Some(LVal::Tbl(active.clone()))])));
        Vec::new()
    }
    fn family(&self, name: &str) {}
    fn inherit(&self) { show_results_push(show_cmd_str("inherit", &pack(&[]))) }
    fn source_sh(&self, shell_name: &str, script: &str) {}
    fn complete(&self, shell_name: &str, name: &str, args: &str) {}
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {}
    fn purge(&self, force: bool) {}
    fn error(&self, msg: &LTbl) {}
    fn message(&self, msg: &LTbl) {}
    fn msg_raw(&self, msg: &LTbl) {}
    fn report(&self, msg: &LTbl) {}
    fn execute(&self, t: &ArgT) {}
    fn color_banner(&self, color: Option<&str>) {}
    fn lmod_break(&self, msg: Option<&str>) {}
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}
