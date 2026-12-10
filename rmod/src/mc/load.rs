//! Port of src/MC_Load.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Load object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCLoad {
    state: RefCell<McState>,
}

impl MCLoad {
    /// MC_Load:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCLoad { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCLoad {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Load" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "load" }
    /// prereq = MainControl.prereq (MODULES_AUTO_HANDLING: depends_on)
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            main_control::depends_on(self, m_a)
        } else {
            main_control::prereq(self, m_a)
        }
    }
    /// prereq_any = MainControl.prereq_any (MODULES_AUTO_HANDLING: depends_on_any)
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> {
        if main_control::modules_auto_handling() {
            main_control::depends_on_any(self, m_a)
        } else {
            main_control::prereq_any(self, m_a)
        }
    }
}
