//! Port of src/FrameStk.lua.
//!
//! Frame 0 holds no mname. push() deep-copies mt and varT into a new
//! frame; pop() moves the top frame's mt and varT down one frame.

use crate::mname::MName;
use crate::mt::MT;
use crate::var::Var;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// varT: env var name -> Var. Shared handle so callers can edit in place,
/// like the Lua table reference `frameStk:varT()`.
pub type VarT = Rc<RefCell<BTreeMap<String, Var>>>;

#[derive(Clone)]
pub struct Frame {
    pub mname: Option<Rc<RefCell<MName>>>,
    pub mt: Rc<RefCell<MT>>,
    pub var_t: VarT,
}

pub struct FrameStk {
    count: usize,             // __count (1 = only the base frame)
    orig_mt: Rc<RefCell<MT>>, // __origMT
    stack: Vec<Frame>,        // __stack
}

impl FrameStk {
    /// l_new(self, t)
    fn new(_var_t: Option<BTreeMap<String, Var>>) -> FrameStk {
        todo!("FrameStk.lua:l_new")
    }
    /// FrameStk:singleton()
    pub fn singleton() -> Rc<RefCell<FrameStk>> {
        todo!("FrameStk.lua:singleton")
    }
    /// FrameStk:singleton{varT = varT}: first build with a given varT.
    pub fn singleton_with_var_t(_var_t: BTreeMap<String, Var>) -> Rc<RefCell<FrameStk>> {
        todo!("FrameStk.lua:singleton(t.varT)")
    }
    /// FrameStk:__clear(t)
    pub fn clear(_testing: bool) {
        todo!("FrameStk.lua:__clear")
    }
    /// FrameStk:resetMPATH2system()
    pub fn reset_mpath2system(&mut self) {
        todo!("FrameStk.lua:resetMPATH2system")
    }
    /// FrameStk:push(mname): stores a deep copy of mname.
    pub fn push(&mut self, _mname: &MName) {
        todo!("FrameStk.lua:push")
    }
    /// FrameStk:LmodBreak()
    pub fn lmod_break(&mut self) {
        todo!("FrameStk.lua:LmodBreak")
    }
    /// FrameStk:pop()
    pub fn pop(&mut self) {
        todo!("FrameStk.lua:pop")
    }
    /// FrameStk:empty()
    pub fn empty(&self) -> bool {
        self.count == 1
    }
    /// FrameStk:atTop()
    pub fn at_top(&self) -> bool {
        self.count == 2
    }
    /// FrameStk:stackDepth()
    pub fn stack_depth(&self) -> i64 {
        self.count as i64 - 1
    }
    /// FrameStk:fullName()
    pub fn full_name(&self) -> Option<String> {
        todo!("FrameStk.lua:fullName")
    }
    /// FrameStk:mname()
    pub fn mname(&self) -> Option<Rc<RefCell<MName>>> {
        self.stack[self.count - 1].mname.clone()
    }
    /// FrameStk:userName()
    pub fn user_name(&self) -> Option<String> {
        todo!("FrameStk.lua:userName")
    }
    /// FrameStk:fn()
    pub fn fn_(&self) -> Option<String> {
        todo!("FrameStk.lua:fn")
    }
    /// FrameStk:sn()
    pub fn sn(&self) -> Option<String> {
        todo!("FrameStk.lua:sn")
    }
    /// FrameStk:version()
    pub fn version(&self) -> Option<String> {
        todo!("FrameStk.lua:version")
    }
    /// FrameStk:mt()
    pub fn mt(&self) -> Rc<RefCell<MT>> {
        self.stack[self.count - 1].mt.clone()
    }
    /// FrameStk:origMT()
    pub fn orig_mt(&self) -> Rc<RefCell<MT>> {
        self.orig_mt.clone()
    }
    /// FrameStk:varT()
    pub fn var_t(&self) -> VarT {
        self.stack[self.count - 1].var_t.clone()
    }
    /// FrameStk:count()
    pub fn count(&self) -> usize {
        self.count
    }
    /// FrameStk:traceBack(): mnames from top to frame 2.
    pub fn trace_back(&self) -> Vec<Rc<RefCell<MName>>> {
        todo!("FrameStk.lua:traceBack")
    }
}
