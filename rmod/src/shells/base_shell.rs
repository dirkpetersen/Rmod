//! Port of shells/BaseShell.lua.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::lval::LVal;
use crate::var::Var;

/// varT: variable name -> Var (FrameStk varT, MainControl output set).
pub type VarT = BTreeMap<String, Rc<RefCell<Var>>>;

/// Var:expandT() record that BaseShell:expand passes to the set_* methods.
#[derive(Clone, Debug, Default)]
pub struct ExpandT {
    /// Value: a string, a {bash_func, csh_func} table (shell_function), or None (unset).
    pub vstr: Option<LVal>,
    /// Var type: "var", "path", "alias", "shell_function", "complete", ...
    pub v_type: String,
    /// Method that BaseShell:expand dispatches to (self[t.funcName]).
    pub func_name: String,
    /// Priority path vars (__LMOD_Priority_*): None means unset.
    pub priority_str_t: BTreeMap<String, Option<String>>,
    /// Ref count vars (__LMOD_REF_COUNT_*): None means unset.
    pub ref_count_t: BTreeMap<String, Option<String>>,
}

/// Instance state every Lua shell object carries (my_name, _active, class myType).
#[derive(Debug)]
pub struct ShellBase {
    pub my_name: RefCell<String>,
    /// Class constant myType (None: fall back to name()).
    pub my_type: Option<&'static str>,
    pub active: Cell<bool>,
}

impl ShellBase {
    pub fn new(my_name: &str, my_type: Option<&'static str>) -> Self {
        ShellBase { my_name: RefCell::new(my_name.to_string()), my_type, active: Cell::new(true) }
    }
}

/// BaseShell class. Methods take `&self`: the object lives in an `Rc<dyn BaseShell>`.
pub trait BaseShell {
    /// Access to the shared instance state.
    fn base(&self) -> &ShellBase;

    /// BaseShell:expandVar(k, v, vType): emit one variable definition (abstract).
    fn expand_var(&self, k: &str, v: &str, v_type: Option<&str>);
    /// BaseShell:unset(k, vType): emit one unset (abstract).
    fn unset(&self, k: &str, v_type: Option<&str>);

    /// BaseShell:name()
    fn name(&self) -> String {
        self.base().my_name.borrow().clone()
    }
    /// BaseShell:type()
    fn type_(&self) -> String {
        self.base().my_type.map(str::to_string).unwrap_or_else(|| self.name())
    }
    /// BaseShell:set_my_name()
    fn set_my_name(&self, name: &str) {
        *self.base().my_name.borrow_mut() = name.to_string();
    }
    /// BaseShell:setActive()
    fn set_active(&self, active: bool) {
        self.base().active.set(active);
    }
    /// BaseShell:isActive()
    fn is_active(&self) -> bool {
        self.base().active.get()
    }
    /// BaseShell:real_shell()
    fn real_shell(&self) -> bool {
        false
    }
    /// BaseShell:initialize()
    fn initialize(&self) {}
    /// BaseShell:finalize()
    fn finalize(&self) {}
    /// BaseShell:report_failure()
    fn report_failure(&self) {
        todo!("BaseShell.lua:report_failure")
    }
    /// BaseShell:report_success()
    fn report_success(&self) {}

    /// BaseShell:set_var()
    fn set_var(&self, _k: &str, _t: &ExpandT) {
        todo!("BaseShell.lua:set_var")
    }
    /// BaseShell:set_complete_delay() (also set_export_shell_function_delay)
    fn set_complete_delay(&self, _k: &str, _t: &ExpandT) {
        todo!("BaseShell.lua:set_complete_delay")
    }
    /// BaseShell:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {}
    /// BaseShell:set_shell_function()
    fn set_shell_function(&self, _k: &str, _t: &ExpandT) {}
    /// BaseShell:set_complete(k, vstr) (called with the delayed vstr, not a t)
    fn set_complete(&self, _k: &str, _vstr: Option<&str>) {}
    /// BaseShell:set_export_shell_function(k, vstr)
    fn set_export_shell_function(&self, _k: &str, _vstr: Option<&str>) {}
    /// BaseShell:set_path()
    fn set_path(&self, _k: &str, _t: &ExpandT) {
        todo!("BaseShell.lua:set_path")
    }

    /// BaseShell:expand(varT): write all changed vars to stdout in shell syntax.
    fn expand(&self, _var_t: &VarT) {
        todo!("BaseShell.lua:expand")
    }
    /// BaseShell:expandMT(vstr): write _ModuleTableNNN_ blocks.
    fn expand_mt(&self, _vstr: &str) {
        todo!("BaseShell.lua:expandMT")
    }
    /// BaseShell:export_shell_function() (no-op)
    fn export_shell_function(&self, _name: &str, _value: &str) {}
    /// BaseShell:complete() (no-op)
    fn complete(&self, _name: &str, _value: &str) {}
    /// BaseShell:echo(...): text for the user (pager or `echo` lines).
    fn echo(&self, _args: &[&str]) {
        todo!("BaseShell.lua:echo")
    }
    /// BaseShell:_echo(...): write args to stderr.
    fn echo_stderr(&self, args: &[&str]) {
        todo!("BaseShell.lua:_echo {}", args.len())
    }
}

/// BaseShell.isValid(shell_name): Some(canonical name) if known.
pub fn is_valid(_shell_name: &str) -> Option<&'static str> {
    todo!("BaseShell.lua:isValid")
}

/// BaseShell:build(shell_name): factory; unknown names give Bare.
pub fn build(_shell_name: &str) -> Rc<dyn BaseShell> {
    todo!("BaseShell.lua:build")
}

thread_local! {
    static SHELL: RefCell<Option<Rc<dyn BaseShell>>> = const { RefCell::new(None) };
}

/// Global `Shell`. Panics if set_shell was not called.
pub fn shell() -> Rc<dyn BaseShell> {
    SHELL.with(|s| s.borrow().clone().expect("Shell not built"))
}

/// Global `Shell`, or None before it is built (Lua `_G.Shell` is nil).
pub fn shell_opt() -> Option<Rc<dyn BaseShell>> {
    SHELL.with(|s| s.borrow().clone())
}

/// `Shell = BaseShell:build(..)`
pub fn set_shell(s: Rc<dyn BaseShell>) {
    SHELL.with(|c| *c.borrow_mut() = Some(s));
}
