//! Port of src/MC_Refresh.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Refresh object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCRefresh {
    state: RefCell<McState>,
}

impl MCRefresh {
    /// MC_Refresh:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCRefresh { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCRefresh {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Refresh" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "load" }
    /// setenv = MainControl.setenv_env
    fn setenv(&self, a: &ArgT) { main_control::setenv_env(self, a) }
    /// unsetenv = MainControl.quiet
    fn unsetenv(&self, a: &ArgT) {}
    /// pushenv = MainControl.setenv_env
    fn pushenv(&self, a: &ArgT) { main_control::setenv_env(self, a) }
    /// prepend_path = MainControl.quiet
    fn prepend_path(&self, a: &ArgT) {}
    /// append_path = MainControl.quiet
    fn append_path(&self, a: &ArgT) {}
    /// remove_path = MainControl.quiet
    fn remove_path(&self, a: &ArgT) {}
    /// unset_alias = MainControl.quiet
    fn unset_alias(&self, name: &str, value: &str) {}
    /// unset_shell_function = MainControl.quiet
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    /// add_property = MainControl.quiet
    fn add_property(&self, name: &str, value: &str) {}
    /// remove_property = MainControl.quiet
    fn remove_property(&self, name: &str, value: &str) {}
    /// load = MainControl.quiet
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// load_usr = MainControl.quiet
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// load_any = MainControl.quiet
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// try_load = MainControl.quiet
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// unload = MainControl.quiet
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// unload_usr = MainControl.quiet
    fn unload_usr(&self, m_a: &[MRef], force: bool) -> Vec<bool> { Vec::new() }
    /// always_load = MainControl.quiet
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// always_unload = MainControl.quiet
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// depends_on = MainControl.quiet
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// depends_on_any = MainControl.quiet
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// prereq = MainControl.quiet
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// prereq_any = MainControl.quiet
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// conflict = MainControl.quiet
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// mgrload = MainControl.quiet
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> { Vec::new() }
    /// family = MainControl.quiet
    fn family(&self, name: &str) {}
    /// inherit = MainControl.quiet
    fn inherit(&self) {}
    /// purge = MainControl.quiet
    fn purge(&self, force: bool) {}
    /// message = MainControl.quiet
    fn message(&self, msg: &LTbl) {}
    /// msg_raw = MainControl.quiet
    fn msg_raw(&self, msg: &LTbl) {}
    /// report = MainControl.quiet
    fn report(&self, msg: &LTbl) {}
    /// color_banner = MainControl.quiet
    fn color_banner(&self, color: Option<&str>) {}
    /// LmodBreak = MainControl.quiet
    fn lmod_break(&self, msg: Option<&str>) {}
    /// export_shell_function = MainControl.quiet
    fn export_shell_function(&self, func_name: &str) {}
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}
