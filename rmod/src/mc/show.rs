//! Port of src/MC_Show.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Show object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCShow {
    state: RefCell<McState>,
}

impl MCShow {
    /// MC_Show:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCShow { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCShow {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Show" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "display" }
    /// setenv = own MC_Show.setenv
    fn setenv(&self, a: &ArgT) { todo!("MC_Show.lua:setenv") }
    /// unsetenv = own MC_Show.unsetenv
    fn unsetenv(&self, a: &ArgT) { todo!("MC_Show.lua:unsetenv") }
    /// pushenv = own MC_Show.pushenv
    fn pushenv(&self, a: &ArgT) { todo!("MC_Show.lua:pushenv") }
    /// prepend_path = own MC_Show.prepend_path
    fn prepend_path(&self, a: &ArgT) { todo!("MC_Show.lua:prepend_path") }
    /// append_path = own MC_Show.append_path
    fn append_path(&self, a: &ArgT) { todo!("MC_Show.lua:append_path") }
    /// remove_path = own MC_Show.remove_path
    fn remove_path(&self, a: &ArgT) { todo!("MC_Show.lua:remove_path") }
    /// set_alias = own MC_Show.set_alias
    fn set_alias(&self, name: &str, value: &str) { todo!("MC_Show.lua:set_alias") }
    /// unset_alias = own MC_Show.unset_alias
    fn unset_alias(&self, name: &str, value: &str) { todo!("MC_Show.lua:unset_alias") }
    /// set_shell_function = own MC_Show.set_shell_function
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        todo!("MC_Show.lua:set_shell_function")
    }
    /// unset_shell_function = own MC_Show.unset_shell_function
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        todo!("MC_Show.lua:unset_shell_function")
    }
    /// add_property = own MC_Show.add_property
    fn add_property(&self, name: &str, value: &str) { todo!("MC_Show.lua:add_property") }
    /// remove_property = own MC_Show.remove_property
    fn remove_property(&self, name: &str, value: &str) { todo!("MC_Show.lua:remove_property") }
    /// load = own MC_Show.load
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:load") }
    /// load_usr = M.load
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { self.load(m_a) }
    /// load_any = own MC_Show.load_any
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:load_any") }
    /// try_load = own MC_Show.try_load
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:try_load") }
    /// unload = own MC_Show.unload
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:unload") }
    /// always_load = own MC_Show.always_load
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:always_load") }
    /// always_unload = own MC_Show.always_unload
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:always_unload") }
    /// depends_on = own MC_Show.depends_on
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:depends_on") }
    /// depends_on_any = own MC_Show.depends_on_any
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:depends_on_any") }
    /// prereq = own MC_Show.prereq
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:prereq") }
    /// prereq_any = own MC_Show.prereq_any
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:prereq_any") }
    /// conflict = own MC_Show.conflict
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Show.lua:conflict") }
    /// mgrload = own MC_Show.mgrload
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> { todo!("MC_Show.lua:mgrload") }
    /// family = own MC_Show.family
    fn family(&self, name: &str) { todo!("MC_Show.lua:family") }
    /// inherit = own MC_Show.inherit
    fn inherit(&self) { todo!("MC_Show.lua:inherit") }
    /// whatis = own MC_Show.whatis
    fn whatis(&self, msg: &str) { todo!("MC_Show.lua:whatis") }
    /// help = own MC_Show.help
    fn help(&self, args: &[String]) { todo!("MC_Show.lua:help") }
    /// extensions = own MC_Show.extensions
    fn extensions(&self, args: &[String]) { todo!("MC_Show.lua:extensions") }
    /// source_sh = own MC_Show.source_sh
    fn source_sh(&self, shell_name: &str, script: &str) { todo!("MC_Show.lua:source_sh") }
    /// complete = own MC_Show.complete
    fn complete(&self, shell_name: &str, name: &str, args: &str) { todo!("MC_Show.lua:complete") }
    /// uncomplete = own MC_Show.uncomplete
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {
        todo!("MC_Show.lua:uncomplete")
    }
    /// purge = own MC_Show.purge
    fn purge(&self, force: bool) { todo!("MC_Show.lua:purge") }
    /// message = own MC_Show.message
    fn message(&self, msg: &LTbl) { todo!("MC_Show.lua:message") }
    /// msg_raw = own MC_Show.msg_raw
    fn msg_raw(&self, msg: &LTbl) { todo!("MC_Show.lua:msg_raw") }
    /// execute = own MC_Show.execute
    fn execute(&self, t: &ArgT) { todo!("MC_Show.lua:execute") }
    /// LmodBreak = own MC_Show.LmodBreak
    fn lmod_break(&self, msg: Option<&str>) { todo!("MC_Show.lua:LmodBreak") }
    /// haveDynamicMPATH = own MC_Show.haveDynamicMPATH
    fn have_dynamic_mpath(&self) { todo!("MC_Show.lua:haveDynamicMPATH") }
    /// export_shell_function = own MC_Show.export_shell_function
    fn export_shell_function(&self, func_name: &str) { todo!("MC_Show.lua:export_shell_function") }
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}

/// show_exit(value): global in MC_Show.lua, prints `os.exit(value)`.
pub fn show_exit(_value: &str) {
    todo!("MC_Show.lua:show_exit")
}
