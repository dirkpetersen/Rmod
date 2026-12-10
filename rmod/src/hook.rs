//! Port of src/Hook.lua, src/HookArray.lua.
//!
//! Site Lua (SitePackage.lua) calls `hook.register(name, fn)` through the
//! `Hook` shim in lua/shims.rs; Rust code (StandardPackage) registers closures.
//! Hook args are Lua values, not `LVal`: hooks get tables that hold
//! userdata (`t.mname` is an MName object, see lua/shims.rs) and change
//! table args in place (avail, isVisibleHook, ...). Rust callers build the
//! args with lua::bridge / lua::shims and read changed tables back.

use omnilua::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Hook names accepted by register (`validT` keys).
pub const VALID_HOOKS: &[&str] = &[
    "load",
    "unload",
    "parse_updateFn",
    "writeCache",
    "SiteName",
    "msgHook",
    "errWarnMsgHook",
    "groupName",
    "avail",
    "category",
    "restore",
    "startup",
    "finalize",
    "packagebasename",
    "load_spider",
    "listHook",
    "isVisibleHook",
    "isForbiddenHook",
    "spider_decoration",
    "reverseMapPathFilter",
    "colorize_fullName",
    "decorate_module",
];

/// A Rust hook: gets the args, returns the hook results.
pub type RustHook = Rc<dyn Fn(&[Value]) -> Vec<Value>>;

/// One registered hook function.
#[derive(Clone)]
pub enum HookFn {
    Rust(RustHook),
    Lua(omnilua::Function),
}

/// The hook registry (`validT`): name -> functions, called in order.
#[derive(Default)]
pub struct Hook {
    pub valid_t: BTreeMap<String, Vec<HookFn>>,
}

thread_local! {
    static S_HOOK: Rc<RefCell<Hook>> = Rc::new(RefCell::new(Hook::default()));
}

impl Hook {
    /// The thread-local registry.
    pub fn singleton() -> Rc<RefCell<Hook>> {
        S_HOOK.with(|h| h.clone())
    }
}

/// hook.register(name, func, action): `action` is "append", "prepend" or
/// "replace" (None = replace). Unknown name or action: LmodWarning.
pub fn register(_name: &str, _func: HookFn, _action: Option<&str>) {
    todo!("Hook.lua:register")
}

/// hook.apply(name, ...): call every function of `name`, return the results
/// of the last one (empty if none). Clones the function list first, so a hook
/// may call register/apply again.
pub fn apply(_name: &str, _args: &[Value]) -> Vec<Value> {
    todo!("Hook.lua:apply")
}

/// hook.exists(name): true when a function is registered for `name`.
pub fn exists(_name: &str) -> bool {
    todo!("Hook.lua:exists")
}

/// HookArray (global `ExitHookA`): functions run when lmod exits.
#[derive(Default)]
pub struct HookArray {
    /// `s_hookA`
    pub hook_a: Vec<HookFn>,
}

thread_local! {
    static S_EXIT_HOOK_A: Rc<RefCell<HookArray>> = Rc::new(RefCell::new(HookArray::default()));
}

impl HookArray {
    /// The global `ExitHookA`.
    pub fn exit_hook_a() -> Rc<RefCell<HookArray>> {
        S_EXIT_HOOK_A.with(|h| h.clone())
    }

    /// HookArray.register(func)
    pub fn register(&mut self, _func: HookFn) {
        todo!("HookArray.lua:register")
    }

    /// HookArray.apply(): call each function with no args (clone the list first).
    pub fn apply(&self) {
        todo!("HookArray.lua:apply")
    }
}
