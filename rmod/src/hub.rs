//! Port of src/Hub.lua.
//!
//! Hub methods take `&self`: a load runs modulefiles that call back into
//! the Hub (nested `load`), so the mutable module state lives in `Cell`s
//! and callers only ever hold a shared `borrow()` of the singleton.

use crate::lval::LTbl;
use crate::mname::MName;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The Hub singleton (Hub.lua `M`).
pub struct Hub {
    /// `__safe`: true when MODULEPATH may be checked (lmod `checkMPATH`).
    pub safe: bool,
    /// Module local `s_same`.
    #[allow(dead_code)]
    same: Cell<bool>,
    /// Module local `q_load`.
    #[allow(dead_code)]
    q_load: Cell<i32>,
}

thread_local! {
    static S_HUB: RefCell<Option<Rc<RefCell<Hub>>>> = const { RefCell::new(None) };
}

impl Hub {
    /// Hub:singleton() with the default `safe = false`.
    pub fn singleton() -> Rc<RefCell<Hub>> {
        Self::singleton_safe(false)
    }

    /// Hub:singleton(safe); `safe` is used only on the first call.
    pub fn singleton_safe(safe: bool) -> Rc<RefCell<Hub>> {
        S_HUB.with(|s| {
            s.borrow_mut()
                .get_or_insert_with(|| {
                    Rc::new(RefCell::new(Hub { safe, same: Cell::new(true), q_load: Cell::new(0) }))
                })
                .clone()
        })
    }

    /// Hub:access(...): help, whatis or show for each user module name.
    pub fn access(&self, _arg_a: &[String]) {
        todo!("Hub.lua:access")
    }

    /// Hub:inheritModule(): load the next modulefile with the same name in MODULEPATH.
    pub fn inherit_module(&self) {
        todo!("Hub.lua:inheritModule")
    }

    /// Hub:mgrload(active): reload a saved collection entry. `active` is an MT entry
    /// (`userName`, `ref_count`, `stackDepth`).
    pub fn mgrload(&self, _active: &LTbl) -> bool {
        todo!("Hub.lua:mgrload")
    }

    /// Hub:load(mA): load modules. Returns false when a load failed.
    pub fn load(&self, _m_a: &[Rc<RefCell<MName>>]) -> bool {
        todo!("Hub.lua:load")
    }

    /// Hub:unload(mA): unload modules. One entry per module: its MT status
    /// before the unload (`"active"`, `"inactive"`, ...) or None if not loaded.
    pub fn unload(&self, _m_a: &[Rc<RefCell<MName>>]) -> Vec<Option<String>> {
        todo!("Hub.lua:unload")
    }

    /// Hub:reloadAll(force_update): reload after a MODULEPATH change.
    /// Returns true when nothing changed (`same`).
    pub fn reload_all(&self, _force_update: bool) -> bool {
        todo!("Hub.lua:reloadAll")
    }

    /// Hub.refresh(): re-run all active modulefiles in refresh mode.
    pub fn refresh(&self) {
        todo!("Hub.lua:refresh")
    }

    /// Hub.dependencyCk(): run mt:check_deps for every active module.
    pub fn dependency_ck(&self) {
        todo!("Hub.lua:dependencyCk")
    }

    /// Hub:reload_sticky(force): reload sticky modules after purge/unload.
    pub fn reload_sticky(&self, _force: bool) {
        todo!("Hub.lua:reload_sticky")
    }

    /// Hub.safeToUpdate(): returns the `safe` flag.
    pub fn safe_to_update(&self) -> bool {
        self.safe
    }

    /// Hub:overview(argA): output pieces (joined with "") for `module overview`.
    pub fn overview(&self, _arg_a: &[String]) -> Vec<String> {
        todo!("Hub.lua:overview")
    }

    /// Hub:avail(argA): output pieces (joined with "") for `module avail`.
    pub fn avail(&self, _arg_a: &[String]) -> Vec<String> {
        todo!("Hub.lua:avail")
    }
}
