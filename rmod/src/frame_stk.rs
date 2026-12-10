//! Port of src/FrameStk.lua.
//!
//! Frame 0 holds no mname. push() deep-copies mt and varT into a new
//! frame; pop() moves the top frame's mt and varT down one frame.

use crate::mname::MName;
use crate::mt::MT;
use crate::tools::dbg;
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

thread_local! {
    static S_FRAME_STK: RefCell<Option<Rc<RefCell<FrameStk>>>> = const { RefCell::new(None) }; // s_frameStk
}

const MODULE_PATH: &str = "MODULEPATH";

/// deepcopy of an MT or varT handle.
fn deep<T: Clone>(x: &Rc<RefCell<T>>) -> Rc<RefCell<T>> {
    Rc::new(RefCell::new(x.borrow().clone()))
}

impl FrameStk {
    /// l_new(self, t): `t.varT`, and `t.testing` (passed on to MT:singleton).
    fn new(var_t: Option<VarT>, testing: bool) -> FrameStk {
        dbg::start(&["FrameStk:l_new()"]);
        let orig_mt = MT::singleton(testing);
        let base = Frame { mname: None, mt: deep(&orig_mt), var_t: var_t.unwrap_or_default() };
        dbg::fini("FrameStk:l_new");
        FrameStk { count: 1, orig_mt, stack: vec![base] }
    }

    /// FrameStk:singleton(t)
    fn singleton_t(var_t: Option<VarT>, testing: bool) -> Rc<RefCell<FrameStk>> {
        if let Some(fs) = S_FRAME_STK.with(|f| f.borrow().clone()) {
            return fs;
        }
        let fs = Rc::new(RefCell::new(FrameStk::new(var_t, testing)));
        S_FRAME_STK.with(|f| *f.borrow_mut() = Some(fs.clone()));
        if let Ok(mpath) = crate::tools::bytes::var(MODULE_PATH) {
            let var_t = fs.borrow().var_t();
            let v = Var::new(MODULE_PATH, Some(&mpath), true, Some(":"));
            var_t.borrow_mut().insert(MODULE_PATH.to_string(), v);
        }
        fs
    }
    /// FrameStk:singleton()
    pub fn singleton() -> Rc<RefCell<FrameStk>> {
        FrameStk::singleton_t(None, false)
    }
    /// FrameStk:singleton{varT = varT}: first build with a given varT.
    pub fn singleton_with_var_t(var_t: VarT) -> Rc<RefCell<FrameStk>> {
        FrameStk::singleton_t(Some(var_t), false)
    }
    /// FrameStk:__clear(t)
    pub fn clear(testing: bool) {
        S_FRAME_STK.with(|f| *f.borrow_mut() = None);
        if testing {
            dbg::start(&["FrameStk:__clear(t)"]);
            FrameStk::singleton_t(None, true);
            dbg::fini("FrameStk:__clear");
        }
    }
    /// FrameStk:resetMPATH2system()
    pub fn reset_mpath2system(&mut self) {
        let var_t = self.var_t();
        let mpath = self.mt().borrow_mut().reset_mpath2system();
        let v = Var::new(MODULE_PATH, mpath.as_deref(), true, Some(":"));
        var_t.borrow_mut().insert(MODULE_PATH.to_string(), v);
    }
    /// FrameStk:push(mname): stores a deep copy of mname.
    pub fn push(&mut self, mname: &MName) {
        let frame = Frame { mname: Some(Rc::new(RefCell::new(mname.clone()))), mt: deep(&self.mt()), var_t: deep(&self.var_t()) };
        self.stack.push(frame);
        self.count += 1;
    }
    /// FrameStk:LmodBreak()
    pub fn lmod_break(&mut self) {
        let n = self.count;
        self.stack[n - 1].mt = deep(&self.stack[n - 2].mt);
        self.stack[n - 1].var_t = deep(&self.stack[n - 2].var_t);
    }
    /// FrameStk:pop()
    pub fn pop(&mut self) {
        let top = self.stack.pop().expect("FrameStk:pop: empty stack");
        let below = self.stack.last_mut().expect("FrameStk:pop: no base frame");
        below.mt = top.mt;
        below.var_t = top.var_t;
        self.count -= 1;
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
        self.mname().and_then(|m| m.borrow_mut().full_name())
    }
    /// FrameStk:mname()
    pub fn mname(&self) -> Option<Rc<RefCell<MName>>> {
        self.stack[self.count - 1].mname.clone()
    }
    /// FrameStk:userName()
    pub fn user_name(&self) -> Option<String> {
        self.mname().map(|m| m.borrow().user_name())
    }
    /// FrameStk:fn()
    pub fn fn_(&self) -> Option<String> {
        self.mname().and_then(|m| m.borrow_mut().fn_())
    }
    /// FrameStk:sn()
    pub fn sn(&self) -> Option<String> {
        self.mname().and_then(|m| m.borrow_mut().sn())
    }
    /// FrameStk:version()
    pub fn version(&self) -> Option<String> {
        self.mname().and_then(|m| m.borrow_mut().version())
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
        self.stack[1..self.count].iter().rev().filter_map(|f| f.mname.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_pop_moves_mt_and_var_t_down() {
        // Built by hand like l_new: MT:singleton needs getMT() (another package).
        crate::tools::bytes::set_var("MODULEPATH", "/a:/b");
        crate::my_globals::init_cosmic();
        crate::tools::cosmic::assign("LMOD_MAXDEPTH", None); // like spec/MT; paired2pathT is another package
        let orig_mt = Rc::new(RefCell::new(MT::new(None, None)));
        let base = Frame { mname: None, mt: deep(&orig_mt), var_t: VarT::default() };
        let fs = Rc::new(RefCell::new(FrameStk { count: 1, orig_mt, stack: vec![base] }));
        assert!(fs.borrow().empty());
        assert_eq!(fs.borrow().mt().borrow().module_path_a(), ["/a", "/b"]);
        assert!(fs.borrow().full_name().is_none());

        // A pushed frame gets its own copy; pop moves it down to the base.
        let top_mt = {
            let mut f = fs.borrow_mut();
            let (mt, var_t) = (deep(&f.mt()), deep(&f.var_t()));
            f.stack.push(Frame { mname: None, mt, var_t });
            f.count += 1;
            f.mt()
        };
        assert!(fs.borrow().at_top());
        top_mt.borrow_mut().update_mpath_a(vec!["/c".into()]);
        assert_eq!(fs.borrow().stack[0].mt.borrow().module_path_a(), ["/a", "/b"]);
        fs.borrow_mut().lmod_break();
        assert_eq!(fs.borrow().mt().borrow().module_path_a(), ["/a", "/b"]);
        fs.borrow().mt().borrow_mut().update_mpath_a(vec!["/d".into()]);
        fs.borrow_mut().pop();
        assert!(fs.borrow().empty());
        assert_eq!(fs.borrow().mt().borrow().module_path_a(), ["/d"]);
        // origMT is the MT singleton, not the frame copy.
        assert_eq!(fs.borrow().orig_mt().borrow().module_path_a(), ["/a", "/b"]);
    }
}
