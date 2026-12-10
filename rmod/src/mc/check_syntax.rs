//! Port of src/MC_CheckSyntax.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_CheckSyntax object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCCheckSyntax {
    state: RefCell<McState>,
}

impl MCCheckSyntax {
    /// MC_CheckSyntax:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCCheckSyntax { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCCheckSyntax {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_CheckSyntax" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "load" }
    /// add_property = own MC_CheckSyntax.add_property
    fn add_property(&self, name: &str, value: &str) {
        crate::tools::dbg::start(&["MC_CheckSyntax:add_property(\"", name, "\", \"", value, "\")"]);
        let mut t = LTbl::new();
        crate::read_lmodrc::ReadLmodRC::singleton().borrow().valid_prop_value(name, value, &mut t);
        crate::tools::dbg::fini("MC_CheckSyntax:add_property");
    }
    /// remove_property = MainControl.quiet
    fn remove_property(&self, name: &str, value: &str) {}
    /// try_load = MainControl.quiet
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// unload = MainControl.quiet
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// unload_usr = MainControl.quiet
    fn unload_usr(&self, m_a: &[MRef], force: bool) -> Vec<bool> { Vec::new() }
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
    /// message = MainControl.quiet
    fn message(&self, msg: &LTbl) {}
    /// msg_raw = MainControl.quiet
    fn msg_raw(&self, msg: &LTbl) {}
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
    /// userInGroups = own MC_CheckSyntax.userInGroups
    fn user_in_groups(&self, groups: &[String]) -> bool { true }
    /// error, with the check_module_tree_syntax instance override (state.error_fn).
    fn error(&self, msg: &LTbl) {
        let f = self.state.borrow().error_fn;
        match f { Some(f) => f(self, msg), None => main_control::error(self, msg) }
    }
    /// report, with the same override as error.
    fn report(&self, msg: &LTbl) {
        let f = self.state.borrow().error_fn;
        match f { Some(f) => f(self, msg), None => main_control::error(self, msg) }
    }
}
