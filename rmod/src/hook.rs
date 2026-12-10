//! Port of src/Hook.lua, src/HookArray.lua.
//!
//! Site Lua (SitePackage.lua) calls `hook.register(name, fn)` through the
//! `Hook` shim in lua/shims.rs; Rust code (StandardPackage) registers closures.
//! Hook args are Lua values, not `LVal`: hooks get tables that hold
//! userdata (`t.mname` is an MName object, see lua/shims.rs) and change
//! table args in place (avail, isVisibleHook, ...). Rust callers build the
//! args with lua::bridge / lua::shims and read changed tables back.

use omnilua::{Value, Variadic};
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

impl HookFn {
    /// Call the function. A Lua error ends rmod like an uncaught Lua error ends lmod.
    pub fn call(&self, args: &[Value]) -> Vec<Value> {
        match self {
            HookFn::Rust(f) => f(args),
            HookFn::Lua(f) => match f.call::<_, Variadic<Value>>(Variadic::from_iter(args.iter().cloned())) {
                Ok(v) => v.into_vec(),
                Err(e) => {
                    eprintln!("{e}");
                    crate::utils::os_exit(1)
                }
            },
        }
    }
}

fn warning(kv: &[(&str, &str)]) {
    let t = crate::tools::i18n::msg_args(&kv.iter().map(|(k, v)| (*k, (*v).into())).collect::<Vec<_>>());
    crate::main_control::mcp().warning(&t);
}

/// hook.register(name, func, action): `action` is "append", "prepend" or
/// "replace" (None = replace). Unknown name or action: LmodWarning.
pub fn register(name: &str, func: HookFn, action: Option<&str>) {
    if !VALID_HOOKS.contains(&name) {
        warning(&[("msg", "w_Unknown_Hook"), ("name", name)]);
        return;
    }
    let action = action.map(|a| a.to_lowercase()).unwrap_or_else(|| "replace".into());
    let h = Hook::singleton();
    let mut h = h.borrow_mut();
    let a = h.valid_t.entry(name.to_string()).or_default();
    match action.as_str() {
        "replace" => *a = vec![func],
        "append" => a.push(func),
        "prepend" => a.insert(0, func),
        _ => {
            drop(h);
            warning(&[("msg", "w_Unknown_Hook_Action"), ("action", &action)]);
        }
    }
}

/// hook.apply(name, ...): call every function of `name`, return the results
/// of the last one (empty if none). Clones the function list first, so a hook
/// may call register/apply again.
pub fn apply(name: &str, args: &[Value]) -> Vec<Value> {
    let fa = Hook::singleton().borrow().valid_t.get(name).cloned().unwrap_or_default();
    let Some((last, rest)) = fa.split_last() else { return Vec::new() };
    for f in rest {
        f.call(args);
    }
    last.call(args)
}

/// hook.exists(name): true when a function is registered for `name`.
pub fn exists(name: &str) -> bool {
    Hook::singleton().borrow().valid_t.get(name).is_some_and(|a| !a.is_empty())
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
    pub fn register(&mut self, func: HookFn) {
        self.hook_a.push(func);
    }

    /// HookArray.apply(): call each function with no args (clone the list first).
    pub fn apply(&self) {
        for f in self.hook_a.clone() {
            f.call(&[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_apply_order() {
        let mk = |s: &'static str| -> HookFn { HookFn::Rust(Rc::new(move |_| vec![Value::Integer(s.len() as i64)])) };
        assert!(!exists("category"));
        assert!(apply("category", &[]).is_empty());
        register("category", mk("a"), None);
        register("category", mk("bbb"), Some("append"));
        assert!(matches!(apply("category", &[])[..], [Value::Integer(3)]));
        register("category", mk("cc"), Some("Prepend"));
        assert_eq!(Hook::singleton().borrow().valid_t["category"].len(), 3);
        register("category", mk("dddd"), None);
        assert!(matches!(apply("category", &[])[..], [Value::Integer(4)]));
        crate::lua::sandbox::with_lua(|lua| {
            lua.load(r#"local hook = require("Hook"); hook.register("avail", function(t) t.x = 7 return "ok" end)"#).exec().unwrap();
            let t = lua.create_table().unwrap();
            let r = apply("avail", &[Value::Table(t.clone())]);
            assert_eq!(crate::lua::bridge::to_string_opt(&r[0]).as_deref(), Some("ok"));
            assert_eq!(t.get::<_, i64>("x").unwrap(), 7);
        });
    }
}
