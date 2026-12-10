//! Port of src/MC_MgrLoad.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_MgrLoad object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCMgrLoad {
    state: RefCell<McState>,
}

impl MCMgrLoad {
    /// MC_MgrLoad:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCMgrLoad { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCMgrLoad {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_MgrLoad" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "load" }
    /// load = MainControl.fake_load
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// load_usr = MainControl.fake_load
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// load_any = MainControl.fake_load
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// try_load = MainControl.fake_load
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// unload = MainControl.fake_load
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// unload_usr = MainControl.fake_load
    fn unload_usr(&self, m_a: &[MRef], force: bool) -> Vec<bool> {
        main_control::fake_load(self, m_a)
    }
    /// always_load = MainControl.fake_load
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// always_unload = MainControl.fake_load
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_load(self, m_a) }
    /// depends_on = MainControl.fake_depends_on
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { main_control::fake_depends_on(self, m_a) }
    /// depends_on_any = MainControl.fake_depends_on_any
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> {
        main_control::fake_depends_on_any(self, m_a)
    }
    /// prereq = MainControl.prereq (MODULES_AUTO_HANDLING: fake_load)
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            main_control::fake_load(self, m_a)
        } else {
            main_control::prereq(self, m_a)
        }
    }
    /// prereq_any = MainControl.prereq_any (MODULES_AUTO_HANDLING: fake_load)
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            main_control::fake_load(self, m_a)
        } else {
            main_control::prereq_any(self, m_a)
        }
    }
    /// mgrload = MainControl.fake_load
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> {
        main_control::fake_load(self, &[])
    }
    /// purge = MainControl.quiet
    fn purge(&self, force: bool) {}
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}
