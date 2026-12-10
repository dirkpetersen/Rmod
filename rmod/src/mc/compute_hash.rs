//! Port of src/MC_ComputeHash.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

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
    /// prepend_path = own MC_ComputeHash.prepend_path
    fn prepend_path(&self, a: &ArgT) { todo!("MC_ComputeHash.lua:prepend_path") }
    /// append_path = own MC_ComputeHash.append_path
    fn append_path(&self, a: &ArgT) { todo!("MC_ComputeHash.lua:append_path") }
    /// remove_path = own MC_ComputeHash.remove_path
    fn remove_path(&self, a: &ArgT) { todo!("MC_ComputeHash.lua:remove_path") }
    /// set_alias = MainControl.quiet
    fn set_alias(&self, name: &str, value: &str) {}
    /// unset_alias = MainControl.quiet
    fn unset_alias(&self, name: &str, value: &str) {}
    /// set_shell_function = MainControl.quiet
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    /// unset_shell_function = MainControl.quiet
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    /// add_property = MainControl.quiet
    fn add_property(&self, name: &str, value: &str) {}
    /// remove_property = MainControl.quiet
    fn remove_property(&self, name: &str, value: &str) {}
    /// load = own MC_ComputeHash.load
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:load") }
    /// load_usr = own MC_ComputeHash.load_usr
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:load_usr") }
    /// load_any = own MC_ComputeHash.load_any
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:load_any") }
    /// try_load = own MC_ComputeHash.try_load
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:try_load") }
    /// unload = own MC_ComputeHash.unload
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:unload") }
    /// always_load = own MC_ComputeHash.always_load
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:always_load") }
    /// always_unload = own MC_ComputeHash.always_unload
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:always_unload") }
    /// depends_on = own MC_ComputeHash.depends_on
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_ComputeHash.lua:depends_on") }
    /// depends_on_any = own MC_ComputeHash.depends_on_any
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> {
        todo!("MC_ComputeHash.lua:depends_on_any")
    }
    /// prereq = MainControl.quiet (MODULES_AUTO_HANDLING: depends_on)
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            self.depends_on(m_a)
        } else {
            Vec::new()
        }
    }
    /// prereq_any = MainControl.quiet (MODULES_AUTO_HANDLING: depends_on_any)
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            self.depends_on_any(m_a)
        } else {
            Vec::new()
        }
    }
    /// conflict = MainControl.quiet
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// mgrload = own MC_ComputeHash.mgrload
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> {
        todo!("MC_ComputeHash.lua:mgrload")
    }
    /// family = MainControl.quiet
    fn family(&self, name: &str) {}
    /// inherit = own MC_ComputeHash.inherit
    fn inherit(&self) { todo!("MC_ComputeHash.lua:inherit") }
    /// source_sh = MainControl.quiet
    fn source_sh(&self, shell_name: &str, script: &str) {}
    /// complete = MainControl.quiet
    fn complete(&self, shell_name: &str, name: &str, args: &str) {}
    /// uncomplete = MainControl.quiet
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {}
    /// purge = MainControl.quiet
    fn purge(&self, force: bool) {}
    /// error = MainControl.quiet
    fn error(&self, msg: &LTbl) {}
    /// message = MainControl.quiet
    fn message(&self, msg: &LTbl) {}
    /// msg_raw = MainControl.quiet
    fn msg_raw(&self, msg: &LTbl) {}
    /// report = MainControl.quiet
    fn report(&self, msg: &LTbl) {}
    /// execute = MainControl.quiet
    fn execute(&self, t: &ArgT) {}
    /// color_banner = MainControl.quiet
    fn color_banner(&self, color: Option<&str>) {}
    /// LmodBreak = MainControl.quiet
    fn lmod_break(&self, msg: Option<&str>) {}
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}
