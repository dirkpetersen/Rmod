//! Port of src/MC_Spider.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Spider object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCSpider {
    state: RefCell<McState>,
}

impl MCSpider {
    /// MC_Spider:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCSpider { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCSpider {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Spider" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "spider" }
    /// setenv = own MC_Spider.setenv
    fn setenv(&self, a: &ArgT) { todo!("MC_Spider.lua:setenv") }
    /// unsetenv = MainControl.quiet
    fn unsetenv(&self, a: &ArgT) {}
    /// pushenv = own MC_Spider.pushenv
    fn pushenv(&self, a: &ArgT) { todo!("MC_Spider.lua:pushenv") }
    /// prepend_path = own MC_Spider.prepend_path
    fn prepend_path(&self, a: &ArgT) { todo!("MC_Spider.lua:prepend_path") }
    /// append_path = own MC_Spider.append_path
    fn append_path(&self, a: &ArgT) { todo!("MC_Spider.lua:append_path") }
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
    /// add_property = own MC_Spider.add_property
    fn add_property(&self, name: &str, value: &str) { todo!("MC_Spider.lua:add_property") }
    /// remove_property = own MC_Spider.remove_property
    fn remove_property(&self, name: &str, value: &str) { todo!("MC_Spider.lua:remove_property") }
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
    /// depends_on = own MC_Spider.depends_on
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Spider.lua:depends_on") }
    /// depends_on_any = own MC_Spider.depends_on_any
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { todo!("MC_Spider.lua:depends_on_any") }
    /// prereq = MainControl.quiet
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// prereq_any = MainControl.quiet
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// conflict = MainControl.quiet
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// mgrload = MainControl.quiet
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> { Vec::new() }
    /// family = own MC_Spider.family
    fn family(&self, name: &str) { todo!("MC_Spider.lua:family") }
    /// inherit = MainControl.quiet
    fn inherit(&self) {}
    /// whatis = own MC_Spider.whatis
    fn whatis(&self, msg: &str) { todo!("MC_Spider.lua:whatis") }
    /// help = own MC_Spider.help
    fn help(&self, args: &[String]) { todo!("MC_Spider.lua:help") }
    /// extensions = own MC_Spider.extensions
    fn extensions(&self, args: &[String]) { todo!("MC_Spider.lua:extensions") }
    /// source_sh = MainControl.quiet
    fn source_sh(&self, shell_name: &str, script: &str) {}
    /// complete = MainControl.quiet
    fn complete(&self, shell_name: &str, name: &str, args: &str) {}
    /// uncomplete = MainControl.quiet
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {}
    /// purge = MainControl.quiet
    fn purge(&self, force: bool) {}
    /// message = MainControl.quiet
    fn message(&self, msg: &LTbl) {}
    /// msg_raw = MainControl.quiet
    fn msg_raw(&self, msg: &LTbl) {}
    /// color_banner = MainControl.quiet
    fn color_banner(&self, color: Option<&str>) {}
    /// LmodBreak = MainControl.quiet
    fn lmod_break(&self, msg: Option<&str>) {}
    /// haveDynamicMPATH = own MC_Spider.haveDynamicMPATH
    fn have_dynamic_mpath(&self) { todo!("MC_Spider.lua:haveDynamicMPATH") }
    /// export_shell_function = MainControl.quiet
    fn export_shell_function(&self, func_name: &str) {}
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
    /// myFileName = own MC_Spider.myFileName
    fn my_file_name(&self) -> Option<String> { todo!("MC_Spider.lua:myFileName") }
    /// myModuleFullName = own MC_Spider.myModuleFullName
    fn my_module_full_name(&self) -> Option<String> { todo!("MC_Spider.lua:myModuleFullName") }
    /// myModuleUsrName = M.myModuleFullName
    fn my_module_usr_name(&self) -> Option<String> { self.my_module_full_name() }
    /// myModuleUsrAndAliasName = own MC_Spider.myModuleUsrAndAliasName
    fn my_module_usr_and_alias_name(&self) -> (Option<String>, Option<String>) {
        todo!("MC_Spider.lua:myModuleUsrAndAliasName")
    }
    /// myModuleFullNameAndAlias = own MC_Spider.myModuleFullNameAndAlias
    fn my_module_full_name_and_alias(&self) -> (Option<String>, Option<String>) {
        todo!("MC_Spider.lua:myModuleFullNameAndAlias")
    }
    /// myModuleName = own MC_Spider.myModuleName
    fn my_module_name(&self) -> Option<String> { todo!("MC_Spider.lua:myModuleName") }
    /// myModuleVersion = own MC_Spider.myModuleVersion
    fn my_module_version(&self) -> Option<String> { todo!("MC_Spider.lua:myModuleVersion") }
    /// is_spider = own MC_Spider.is_spider
    fn is_spider(&self) -> bool { todo!("MC_Spider.lua:is_spider") }
    /// error, with the check_module_tree_syntax instance override (state.error_fn).
    fn error(&self, msg: &LTbl) {
        let f = self.state.borrow().error_fn;
        match f { Some(f) => f(self, msg), None => {} }
    }
    /// report, with the same override as error.
    fn report(&self, msg: &LTbl) {
        let f = self.state.borrow().error_fn;
        match f { Some(f) => f(self, msg), None => main_control::warning(self, msg) }
    }
}
