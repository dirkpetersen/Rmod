//! Port of src/MC_Quiet.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Quiet object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCQuiet {
    state: RefCell<McState>,
}

impl MCQuiet {
    /// MC_Quiet:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCQuiet { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCQuiet {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Quiet" }
    fn mname_type(&self) -> &'static str { "mt" }
    fn tcl_mode(&self) -> &'static str { "remove" }
    /// setenv = MainControl.quiet
    fn setenv(&self, a: &ArgT) {}
    /// unsetenv = MainControl.quiet
    fn unsetenv(&self, a: &ArgT) {}
    /// pushenv = MainControl.quiet
    fn pushenv(&self, a: &ArgT) {}
    /// popenv = MainControl.quiet
    fn popenv(&self, a: &ArgT) {}
    /// prepend_path = MainControl.quiet
    fn prepend_path(&self, a: &ArgT) {}
    /// append_path = MainControl.quiet
    fn append_path(&self, a: &ArgT) {}
    /// remove_path = MainControl.quiet
    fn remove_path(&self, a: &ArgT) {}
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
    /// report = MainControl.quiet
    fn report(&self, msg: &LTbl) {}
    /// execute = MainControl.quiet
    fn execute(&self, t: &ArgT) {}
    /// color_banner = MainControl.quiet
    fn color_banner(&self, color: Option<&str>) {}
    /// LmodBreak = MainControl.quiet
    fn lmod_break(&self, msg: Option<&str>) {}
    /// build_unload = MainControl.quiet
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> { None }
    /// myFileName = MainControl.quiet
    fn my_file_name(&self) -> Option<String> { None }
    /// myModuleFullName = MainControl.quiet
    fn my_module_full_name(&self) -> Option<String> { None }
    /// myModuleUsrName = MainControl.quiet
    fn my_module_usr_name(&self) -> Option<String> { None }
    /// myModuleUsrAndAliasName = MainControl.quiet
    fn my_module_usr_and_alias_name(&self) -> (Option<String>, Option<String>) { (None, None) }
    /// myModuleFullNameAndAlias = MainControl.quiet
    fn my_module_full_name_and_alias(&self) -> (Option<String>, Option<String>) { (None, None) }
    /// myModuleName = MainControl.quiet
    fn my_module_name(&self) -> Option<String> { None }
    /// myModuleVersion = MainControl.quiet
    fn my_module_version(&self) -> Option<String> { None }
}
