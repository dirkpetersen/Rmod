//! Port of src/MC_Unload.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Unload object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCUnload {
    state: RefCell<McState>,
}

impl MCUnload {
    /// MC_Unload:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCUnload { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCUnload {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Unload" }
    fn mname_type(&self) -> &'static str { "mt" }
    fn tcl_mode(&self) -> &'static str { "remove" }
    /// setenv = MainControl.unsetenv
    fn setenv(&self, a: &ArgT) { main_control::unsetenv(self, a) }
    /// unsetenv = MainControl.quiet
    fn unsetenv(&self, a: &ArgT) {}
    /// pushenv = MainControl.popenv
    fn pushenv(&self, a: &ArgT) { main_control::popenv(self, a) }
    /// prepend_path = MainControl.remove_path_first
    fn prepend_path(&self, a: &ArgT) { main_control::remove_path_first(self, a) }
    /// append_path = MainControl.remove_path_last
    fn append_path(&self, a: &ArgT) { main_control::remove_path_last(self, a) }
    /// set_alias = MainControl.unset_alias
    fn set_alias(&self, name: &str, value: &str) { main_control::unset_alias(self, name, value) }
    /// unset_alias = MainControl.quiet
    fn unset_alias(&self, name: &str, value: &str) {}
    /// set_shell_function = MainControl.unset_shell_function
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        main_control::unset_shell_function(self, name, bash_func, csh_func)
    }
    /// unset_shell_function = MainControl.quiet
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    /// add_property = MainControl.remove_property
    fn add_property(&self, name: &str, value: &str) {
        main_control::remove_property(self, name, value)
    }
    /// remove_property = MainControl.quiet
    fn remove_property(&self, name: &str, value: &str) {}
    /// load = MainControl.unload
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { main_control::unload(self, m_a) }
    /// load_usr = MainControl.unload
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { main_control::unload(self, m_a) }
    /// load_any = MainControl.unload
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { main_control::unload(self, m_a) }
    /// try_load = MainControl.unload
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { main_control::unload(self, m_a) }
    /// always_load = MainControl.quiet
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// depends_on = MainControl.forgo
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { main_control::forgo(self, m_a) }
    /// depends_on_any = MainControl.forgo_any
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { main_control::forgo_any(self, m_a) }
    /// prereq = MainControl.quiet (MODULES_AUTO_HANDLING: forgo)
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            main_control::forgo(self, m_a)
        } else {
            Vec::new()
        }
    }
    /// prereq_any = MainControl.quiet (MODULES_AUTO_HANDLING: forgo_any)
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            main_control::forgo_any(self, m_a)
        } else {
            Vec::new()
        }
    }
    /// conflict = MainControl.removeConflict
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { main_control::remove_conflict(self, m_a) }
    /// mgrload = MainControl.mgr_unload
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> {
        main_control::mgr_unload(self, required, active)
    }
    /// family = MainControl.unset_family
    fn family(&self, name: &str) { main_control::unset_family(self, name) }
    /// source_sh = MainControl.un_source_sh
    fn source_sh(&self, shell_name: &str, script: &str) {
        main_control::un_source_sh(self, shell_name, script)
    }
    /// complete = MainControl.uncomplete
    fn complete(&self, shell_name: &str, name: &str, args: &str) {
        main_control::uncomplete(self, shell_name, name, args)
    }
    /// purge = MainControl.quiet
    fn purge(&self, force: bool) {}
    /// error = MainControl.warning
    fn error(&self, msg: &LTbl) { main_control::warning(self, msg) }
    /// report = MainControl.warning
    fn report(&self, msg: &LTbl) { main_control::warning(self, msg) }
    /// LmodBreak = MainControl.quiet
    fn lmod_break(&self, msg: Option<&str>) {}
    /// export_shell_function = MainControl.unexport_shell_function
    fn export_shell_function(&self, func_name: &str) {
        main_control::unexport_shell_function(self, func_name)
    }
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}
