//! Port of src/MainControl.lua.
//!
//! The base functions of MainControl.lua are free functions
//! `fn name(mc: &dyn MainControl, ...)`. The trait `MainControl` has one
//! method per action that a MC_<Mode>.lua table assigns; the default body is
//! the load meaning. Each mc/<mode>.rs overrides what its Lua file reassigns.
//! Module lists (mA) are `&[MRef]`: MName:buildA objects are mutated later
//! (sType override, ref counts) and kept in frames and s_allRequestedT.
//!
//! Message arguments (`error`, `warning`, `message`, `msg_raw`, `report`)
//! are one `&LTbl`: when Lua passes one table (`LmodError{msg="e_X", ...}`)
//! the `LTbl` is that table (it has string keys); when Lua passes values
//! (`LmodError("a", "b")`) the `LTbl` is the array 1..n of those values.
//! `msg_tbl(&[("msg", ..)])` and `msg_list(&[..])` build them.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;
use std::rc::Rc;

use crate::frame_stk::FrameStk;
use crate::hub::Hub;
use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::mc;
use crate::mname::MName;
use crate::modfuncs::ArgT;
use crate::mt::{ListResult, MT};
use crate::tools::{dbg, i18n};
use crate::var::Var;

/// One MName object in a module list (mA).
pub type MRef = Rc<RefCell<MName>>;

/// Per-object state set by MainControl.build (self._mode, module queue).
pub struct McState {
    /// self._mode (`mode` arg of build, or the name).
    pub mode: String,
    /// self.__moduleQ (pushModule/popModule).
    pub module_q: VecDeque<MRef>,
    /// Instance error/report override (check_module_tree_syntax sets
    /// `mcp.error = check_syntax_error_handler`). Modes whose error/report
    /// may be replaced (checkSyntax, spider) check this first.
    pub error_fn: Option<fn(&dyn MainControl, &LTbl)>,
}

impl McState {
    pub fn new(mode: &str) -> Self {
        McState { mode: mode.to_string(), module_q: VecDeque::new(), error_fn: None }
    }
}

/// Entry of s_moduleStk (familyStackPush/Pop/Top).
#[derive(Debug, Clone, Default)]
pub struct FamilyEntry {
    pub sn: String,
    pub full_name: Option<String>,
    pub user_name: Option<String>,
}

/// Entry of s_allRequestedT (setOriginalUserRequest).
pub struct RequestedEntry {
    pub user_name: String,
    pub show_name: String,
    pub mname: MRef,
}

/// File-level statics of MainControl.lua (shared by all MC objects).
#[derive(Default)]
struct McGlobals {
    /// s_adminT: fullName -> admin message.
    admin_t: BTreeMap<String, String>,
    /// s_loadT: userName -> (mname, stackDepth).
    load_t: BTreeMap<String, (MRef, i64)>,
    /// s_allRequestedT.
    all_requested: Vec<RequestedEntry>,
    /// s_moduleStk.
    module_stk: Vec<FamilyEntry>,
    /// s_performDepCk.
    perform_dep_ck: bool,
    /// s_missDepT: userName -> names that require it.
    miss_dep_t: BTreeMap<String, Vec<String>>,
    /// s_missingModuleT: userName -> (sn, showName).
    missing_module_t: BTreeMap<String, (Option<String>, String)>,
    /// s_purgeFlg.
    purge_flg: bool,
}

thread_local! {
    static GLOBALS: RefCell<McGlobals> = RefCell::new(McGlobals::default());
    static MCP_CUR: RefCell<Option<Rc<dyn MainControl>>> = const { RefCell::new(None) };
    static MCP_POS: RefCell<Option<Rc<dyn MainControl>>> = const { RefCell::new(None) };
    static MCP_QUIET: RefCell<Option<Rc<dyn MainControl>>> = const { RefCell::new(None) };
    static MCP_STACK: RefCell<Vec<Rc<dyn MainControl>>> = const { RefCell::new(Vec::new()) };
    /// Global `ShowResultsA` (myGlobals.lua): output of show/access/computeHash.
    static SHOW_RESULTS_A: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Global `stackTraceBackA` (myGlobals.lua): Hub pushes load trace backs.
    static STACK_TRACE_BACK_A: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Global `FullName` (set by Hub:access, read by MC_Access:whatis).
    static FULL_NAME: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Set by MainControl.LmodBreak: the caller must raise `error({code="LmodBreak"})`.
    static LMOD_BREAK: Cell<bool> = const { Cell::new(false) };
}

fn g<R>(f: impl FnOnce(&mut McGlobals) -> R) -> R {
    GLOBALS.with(|g| f(&mut g.borrow_mut()))
}

/// `ShowResultsA[#ShowResultsA+1] = s`.
pub fn show_results_push(s: String) {
    SHOW_RESULTS_A.with(|a| a.borrow_mut().push(s));
}
/// Take (and clear) `ShowResultsA`.
pub fn show_results_take() -> Vec<String> {
    SHOW_RESULTS_A.with(|a| std::mem::take(&mut *a.borrow_mut()))
}
/// `stackTraceBackA[#stackTraceBackA+1] = s`.
pub fn stack_trace_back_push(s: String) {
    STACK_TRACE_BACK_A.with(|a| a.borrow_mut().push(s));
}
/// `_G.FullName = v`.
pub fn set_full_name_global(v: Option<String>) {
    FULL_NAME.with(|f| *f.borrow_mut() = v);
}
/// `FullName`.
pub fn full_name_global() -> Option<String> {
    FULL_NAME.with(|f| f.borrow().clone())
}
/// True (once) after MainControl.LmodBreak ran: modfuncs.LmodBreak must then
/// return the Lua error `{code="LmodBreak"}` to stop the modulefile.
pub fn take_lmod_break() -> bool {
    LMOD_BREAK.with(|b| b.replace(false))
}

/// Table-form message: `{msg = key, k = v, ...}`.
pub fn msg_tbl(kv: &[(&str, LVal)]) -> LTbl {
    i18n::msg_args(kv)
}
/// Value-list message: `LmodError("a", "b")`.
pub fn msg_list(parts: &[&str]) -> LTbl {
    array(parts.iter().map(|s| LVal::from(*s)))
}
/// `LmodError(...)`: `mcp:error(...)`.
pub fn lmod_error(msg: LTbl) {
    mcp().error(&msg);
}
/// `LmodWarning(...)`: `mcp:warning(...)`.
pub fn lmod_warning(msg: LTbl) {
    mcp().warning(&msg);
}
/// `LmodMessage(...)`: `mcp:message(...)`.
pub fn lmod_message(msg: LTbl) {
    mcp().message(&msg);
}

/// Global `mcp` (the current MainControl object).
pub fn mcp() -> Rc<dyn MainControl> {
    MCP_CUR.with(|m| m.borrow().clone().expect("mcp is not set"))
}
/// `mcp = x`.
pub fn set_mcp(m: Rc<dyn MainControl>) {
    MCP_CUR.with(|c| *c.borrow_mut() = Some(m));
}
/// Global `MCP` (the positive/load object).
#[allow(non_snake_case)]
pub fn MCP() -> Rc<dyn MainControl> {
    MCP_POS.with(|m| m.borrow().clone().expect("MCP is not set"))
}
/// `MCP = x`.
#[allow(non_snake_case)]
pub fn set_MCP(m: Rc<dyn MainControl>) {
    MCP_POS.with(|c| *c.borrow_mut() = Some(m));
}
/// Global `MCPQ` (the quiet object).
#[allow(non_snake_case)]
pub fn MCPQ() -> Rc<dyn MainControl> {
    MCP_QUIET.with(|m| m.borrow().clone().expect("MCPQ is not set"))
}
/// `MCPQ = x`.
#[allow(non_snake_case)]
pub fn set_MCPQ(m: Rc<dyn MainControl>) {
    MCP_QUIET.with(|c| *c.borrow_mut() = Some(m));
}
/// `mcpStack:push(m)`.
pub fn mcp_stack_push(m: Rc<dyn MainControl>) {
    MCP_STACK.with(|s| s.borrow_mut().push(m));
}
/// `mcpStack:pop()`.
pub fn mcp_stack_pop() -> Rc<dyn MainControl> {
    MCP_STACK.with(|s| s.borrow_mut().pop().expect("mcpStack is empty"))
}

/// MainControl.build(name, mode): the factory for the mode objects.
pub fn build(name: &str, mode: Option<&str>) -> Rc<dyn MainControl> {
    let m = mode.unwrap_or(name);
    match name {
        "load" => Rc::new(mc::load::MCLoad::new(m)),
        "mgrload" => Rc::new(mc::mgr_load::MCMgrLoad::new(m)),
        "unload" => Rc::new(mc::unload::MCUnload::new(m)),
        "refresh" => Rc::new(mc::refresh::MCRefresh::new(m)),
        "computeHash" => Rc::new(mc::compute_hash::MCComputeHash::new(m)),
        "show" => Rc::new(mc::show::MCShow::new(m)),
        "access" => Rc::new(mc::access::MCAccess::new(m)),
        "spider" => Rc::new(mc::spider::MCSpider::new(m)),
        "checkSyntax" => Rc::new(mc::check_syntax::MCCheckSyntax::new(m)),
        "quiet" => Rc::new(mc::quiet::MCQuiet::new(m)),
        _ => panic!("MainControl.build: unknown name {name}"),
    }
}

/// `cosmic:value("MODULES_AUTO_HANDLING") == "yes"` (used by MNamePrereqType
/// and the conditional prereq assignments of the mode files).
pub fn modules_auto_handling() -> bool {
    crate::tools::cosmic::value("MODULES_AUTO_HANDLING").as_deref() == Some("yes")
}

/// Gives trait default bodies a `&dyn MainControl` to pass to base functions.
pub trait AsMc {
    fn as_mc(&self) -> &dyn MainControl;
}
impl<T: MainControl> AsMc for T {
    fn as_mc(&self) -> &dyn MainControl {
        self
    }
}

#[allow(unused_variables)]
pub trait MainControl: AsMc {
    /// Per-object state (self._mode, self.__moduleQ).
    fn state(&self) -> &RefCell<McState>;
    /// MainControl.name (self.my_name).
    fn name(&self) -> &'static str;
    /// MainControl.MNameType (self.my_sType).
    fn mname_type(&self) -> &'static str;
    /// MainControl.tcl_mode (self.my_tcl_mode).
    fn tcl_mode(&self) -> &'static str;
    /// MainControl.MNamePrereqType.
    fn mname_prereq_type(&self) -> &'static str {
        if modules_auto_handling() { self.mname_type() } else { "mt" }
    }
    /// MainControl.mode.
    fn mode(&self) -> String {
        self.state().borrow().mode.clone()
    }
    /// MainControl._setMode.
    fn set_mode(&self, mode: &str) {
        self.state().borrow_mut().mode = mode.to_string();
    }
    /// MainControl.pushModule.
    fn push_module(&self, value: MRef) {
        self.state().borrow_mut().module_q.push_back(value);
    }
    /// MainControl.popModule (LmodError e_BrokenQ when empty).
    fn pop_module(&self) -> MRef {
        let v = self.state().borrow_mut().module_q.pop_front();
        v.unwrap_or_else(|| {
            lmod_error(msg_tbl(&[("msg", "e_BrokenQ".into())]));
            panic!("MainControl:popModule: empty queue")
        })
    }
    /// MainControl.isEmpty.
    fn is_empty(&self) -> bool {
        self.state().borrow().module_q.is_empty()
    }

    // ---- actions: one per entry of the MC_<Mode>.lua tables ----
    /// setenv (default: MainControl.setenv)
    fn setenv(&self, a: &ArgT) { setenv(self.as_mc(), a) }
    /// unsetenv (default: MainControl.unsetenv)
    fn unsetenv(&self, a: &ArgT) { unsetenv(self.as_mc(), a) }
    /// pushenv (default: MainControl.pushenv)
    fn pushenv(&self, a: &ArgT) { pushenv(self.as_mc(), a) }
    /// popenv (default: MainControl.popenv)
    fn popenv(&self, a: &ArgT) { popenv(self.as_mc(), a) }
    /// prepend_path (default: MainControl.prepend_path)
    fn prepend_path(&self, a: &ArgT) { prepend_path(self.as_mc(), a) }
    /// append_path (default: MainControl.append_path)
    fn append_path(&self, a: &ArgT) { append_path(self.as_mc(), a) }
    /// remove_path (default: MainControl.remove_path)
    fn remove_path(&self, a: &ArgT) { remove_path(self.as_mc(), a) }
    /// set_alias (default: MainControl.set_alias)
    fn set_alias(&self, name: &str, value: &str) { set_alias(self.as_mc(), name, value) }
    /// unset_alias (default: MainControl.unset_alias)
    fn unset_alias(&self, name: &str, value: &str) { unset_alias(self.as_mc(), name, value) }
    /// set_shell_function (default: MainControl.set_shell_function)
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        set_shell_function(self.as_mc(), name, bash_func, csh_func)
    }
    /// unset_shell_function (default: MainControl.unset_shell_function)
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        unset_shell_function(self.as_mc(), name, bash_func, csh_func)
    }
    /// add_property (default: MainControl.add_property)
    fn add_property(&self, name: &str, value: &str) { add_property(self.as_mc(), name, value) }
    /// remove_property (default: MainControl.remove_property)
    fn remove_property(&self, name: &str, value: &str) {
        remove_property(self.as_mc(), name, value)
    }
    /// load (default: MainControl.load)
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { load(self.as_mc(), m_a) }
    /// load_usr (default: MainControl.load_usr)
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { load_usr(self.as_mc(), m_a) }
    /// load_any (default: MainControl.load_any)
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { load_any(self.as_mc(), m_a) }
    /// try_load (default: MainControl.try_load)
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { try_load(self.as_mc(), m_a) }
    /// unload (default: MainControl.unload)
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { unload(self.as_mc(), m_a) }
    /// unload_usr (default: MainControl.unload_usr)
    fn unload_usr(&self, m_a: &[MRef], force: bool) -> Vec<bool> {
        unload_usr(self.as_mc(), m_a, force)
    }
    /// always_load (default: MainControl.load_usr)
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { load_usr(self.as_mc(), m_a) }
    /// always_unload (default: MainControl.unload)
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { unload(self.as_mc(), m_a) }
    /// depends_on (default: MainControl.depends_on)
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { depends_on(self.as_mc(), m_a) }
    /// depends_on_any (default: MainControl.depends_on_any)
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { depends_on_any(self.as_mc(), m_a) }
    /// prereq (default: MainControl.prereq)
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { prereq(self.as_mc(), m_a) }
    /// prereq_any (default: MainControl.prereq_any)
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { prereq_any(self.as_mc(), m_a) }
    /// conflict (default: MainControl.conflict)
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { conflict(self.as_mc(), m_a) }
    /// mgrload (default: MainControl.mgrload)
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> {
        mgrload(self.as_mc(), required, active)
    }
    /// family (default: MainControl.family)
    fn family(&self, name: &str) { family(self.as_mc(), name) }
    /// inherit (default: MainControl.inherit)
    fn inherit(&self) { inherit(self.as_mc()) }
    /// whatis (default: MainControl.quiet)
    fn whatis(&self, msg: &str) {}
    /// help (default: MainControl.quiet)
    fn help(&self, args: &[String]) {}
    /// extensions (default: MainControl.quiet)
    fn extensions(&self, args: &[String]) {}
    /// source_sh (default: MainControl.source_sh)
    fn source_sh(&self, shell_name: &str, script: &str) {
        source_sh(self.as_mc(), shell_name, script)
    }
    /// complete (default: MainControl.complete)
    fn complete(&self, shell_name: &str, name: &str, args: &str) {
        complete(self.as_mc(), shell_name, name, args)
    }
    /// uncomplete (default: MainControl.uncomplete)
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {
        uncomplete(self.as_mc(), shell_name, name, args)
    }
    /// purge (default: MainControl.purge)
    fn purge(&self, force: bool) { purge(self.as_mc(), force) }
    /// error (default: MainControl.error)
    fn error(&self, msg: &LTbl) { error(self.as_mc(), msg) }
    /// warning (default: MainControl.warning)
    fn warning(&self, msg: &LTbl) { warning(self.as_mc(), msg) }
    /// message (default: MainControl.message)
    fn message(&self, msg: &LTbl) { message(self.as_mc(), msg) }
    /// msg_raw (default: MainControl.msg_raw)
    fn msg_raw(&self, msg: &LTbl) { msg_raw(self.as_mc(), msg) }
    /// report (default: MainControl.error)
    fn report(&self, msg: &LTbl) { error(self.as_mc(), msg) }
    /// execute (default: MainControl.execute)
    fn execute(&self, t: &ArgT) { execute(self.as_mc(), t) }
    /// color_banner (default: MainControl.color_banner)
    fn color_banner(&self, color: Option<&str>) { color_banner(self.as_mc(), color) }
    /// LmodBreak (default: MainControl.LmodBreak)
    fn lmod_break(&self, msg: Option<&str>) { lmod_break(self.as_mc(), msg) }
    /// haveDynamicMPATH (default: MainControl.haveDynamicMPATH)
    fn have_dynamic_mpath(&self) { have_dynamic_mpath(self.as_mc()) }
    /// export_shell_function (default: MainControl.export_shell_function)
    fn export_shell_function(&self, func_name: &str) {
        export_shell_function(self.as_mc(), func_name)
    }
    /// build_unload (default: MainControl.build_unload)
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> { build_unload(self.as_mc()) }
    /// myFileName (default: MainControl.myFileName)
    fn my_file_name(&self) -> Option<String> { my_file_name(self.as_mc()) }
    /// myModuleFullName (default: MainControl.myModuleFullName)
    fn my_module_full_name(&self) -> Option<String> { my_module_full_name(self.as_mc()) }
    /// myModuleUsrName (default: MainControl.myModuleUsrName)
    fn my_module_usr_name(&self) -> Option<String> { my_module_usr_name(self.as_mc()) }
    /// myModuleUsrAndAliasName (default: MainControl.myModuleUsrAndAliasName)
    fn my_module_usr_and_alias_name(&self) -> (Option<String>, Option<String>) {
        my_module_usr_and_alias_name(self.as_mc())
    }
    /// myModuleFullNameAndAlias (default: MainControl.myModuleFullNameAndAlias)
    fn my_module_full_name_and_alias(&self) -> (Option<String>, Option<String>) {
        my_module_full_name_and_alias(self.as_mc())
    }
    /// myModuleName (default: MainControl.myModuleName)
    fn my_module_name(&self) -> Option<String> { my_module_name(self.as_mc()) }
    /// myModuleVersion (default: MainControl.myModuleVersion)
    fn my_module_version(&self) -> Option<String> { my_module_version(self.as_mc()) }
    /// userInGroups (default: MainControl.userInGroups)
    fn user_in_groups(&self, groups: &[String]) -> bool { user_in_groups(self.as_mc(), groups) }
    /// is_spider (default: MainControl.is_spider)
    fn is_spider(&self) -> bool { is_spider(self.as_mc()) }
}


// ---- small helpers ----

fn frame_stk() -> Rc<RefCell<FrameStk>> {
    FrameStk::singleton()
}
/// `FrameStk:singleton():mt()`.
fn frame_mt() -> Rc<RefCell<MT>> {
    frame_stk().borrow().mt()
}
fn frame_var_t() -> crate::frame_stk::VarT {
    frame_stk().borrow().var_t()
}
/// `varT[name] = varT[name] or Var:new(name, value, nodups, delim)`, then `f(var)`.
fn with_var(name: &str, value: Option<&str>, nodups: bool, delim: Option<&str>, f: impl FnOnce(&mut Var)) {
    let var_t = frame_var_t();
    let mut var_t = var_t.borrow_mut();
    let v = var_t.entry(name.to_string()).or_insert_with(|| Var::new(name, value, nodups, delim));
    f(v);
}
fn named_str(a: &ArgT, key: &str) -> Option<String> {
    a.get(key).map(|v| v.to_lua_string())
}
fn named_truthy(a: &ArgT, key: &str) -> bool {
    a.get(key).is_some_and(LVal::truthy)
}
fn named_num(a: &ArgT, key: &str) -> f64 {
    match a.get(key) {
        Some(LVal::Int(i)) => *i as f64,
        Some(LVal::Num(n)) => *n,
        Some(LVal::Str(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}
/// `tostring(argT[i])` (nil -> "nil").
fn tostr(a: &ArgT, i: usize) -> String {
    a.str(i).unwrap_or_else(|| "nil".into())
}
/// Copies of the MName objects for MT methods that take `&[MName]`.
/// sn() is evaluated first so the copies do not look into MT again.
fn mname_copies(m_a: &[MRef]) -> Vec<MName> {
    m_a.iter()
        .map(|m| {
            m.borrow_mut().sn();
            m.borrow().clone()
        })
        .collect()
}
fn dbg_ma(name: &str, m_a: &[MRef]) {
    if dbg::active() {
        dbg::start(&[name, "(mA={", &m_a_list(m_a), "})"]);
    }
}
fn stderr_write(parts: &[&str]) {
    let mut e = std::io::stderr();
    for p in parts {
        let _ = e.write_all(p.as_bytes());
    }
}

/// Is the message the one-table form (`LmodError{msg=...}`)?
fn is_tbl_msg(msg: &LTbl) -> bool {
    msg.keys().any(|k| matches!(k, LKey::Str(_)))
}
/// The value-list form as strings (`tostring` of each value).
fn msg_parts(msg: &LTbl) -> Vec<String> {
    (1..=tbl_len(msg)).map(|i| msg[&LKey::Int(i as i64)].to_lua_string()).collect()
}
fn tbl_str(t: &LTbl, k: &str) -> Option<String> {
    match t.get(&LKey::Str(k.into())) {
        None | Some(LVal::Tbl(_)) => None,
        Some(v) => Some(v.to_lua_string()),
    }
}
fn i18n_s(key: &str, t: &LTbl) -> String {
    i18n::i18n(key, t).unwrap_or_default()
}
/// `hook.apply("errWarnMsgHook", kind, key, msg, t) or msg`.
fn err_warn_msg_hook(kind: &str, key: Option<&str>, msg: String, t: &LTbl) -> String {
    use crate::lua::bridge::{from_lval, to_string_opt};
    use omnilua::Value;
    if !crate::hook::exists("errWarnMsgHook") {
        return msg;
    }
    let args = crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<Vec<Value>> {
        Ok(vec![
            Value::String(lua.create_string(kind)?),
            match key {
                Some(k) => Value::String(lua.create_string(k)?),
                None => Value::Nil,
            },
            Value::String(lua.create_string(&msg)?),
            from_lval(lua, &LVal::Tbl(t.clone()))?,
        ])
    });
    let Ok(args) = args else { return msg };
    crate::hook::apply("errWarnMsgHook", &args).first().and_then(to_string_opt).unwrap_or(msg)
}

/// l_generateMsg(kind, label, argA)
fn generate_msg(kind: &str, label: &str, msg: &LTbl) -> Vec<String> {
    let twidth = crate::tools::term_width::term_width();
    if is_tbl_msg(msg) {
        let (key, text) = match tbl_str(msg, "literal_msg") {
            Some(m) => (None, Some(m)),
            None => {
                let key = tbl_str(msg, "msg");
                let text = key.as_deref().and_then(|k| i18n::i18n(k, msg));
                (key, text)
            }
        };
        let text = text.unwrap_or_else(|| {
            format!("Unknown Error Message with unknown key: \"{}\"", key.as_deref().unwrap_or(""))
        });
        let text = err_warn_msg_hook(kind, key.as_deref(), text, msg);
        vec![crate::utils::build_msg(twidth, &[label, &text])]
    } else {
        let parts = msg_parts(msg);
        let mut a: Vec<&str> = vec![label];
        a.extend(parts.iter().map(String::as_str));
        vec![crate::utils::build_msg(twidth, &a)]
    }
}

/// `moduleStackTraceBack(msg)` (modfuncs.lua global).
pub fn module_stack_trace_back(msg: Option<&str>) -> String {
    use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
    let msg = msg.unwrap_or("While processing the following module(s):\n");
    let fs = frame_stk();
    if fs.borrow().empty() {
        return String::new();
    }
    let mut aa: Vec<Vec<String>> = vec![
        vec!["  ".into(), "Module fullname".into(), "Module Filename".into()],
        vec!["  ".into(), "---------------".into(), "---------------".into()],
    ];
    let a = fs.borrow().trace_back();
    for m in a {
        let mut m = m.borrow_mut();
        aa.push(vec!["  ".into(), m.full_name().unwrap_or_default(), m.fn_().unwrap_or_default()]);
    }
    let bt = BeautifulTbl::new(BeautifulTblArgs { tbl: aa, ..Default::default() });
    format!("{msg}{}", bt.build_tbl())
}

/// `LmodErrorExit(msg)` (modfuncs.lua global): print, store the message in
/// `__LMOD_LAST_ERROR`, report failure to the shell and exit 1.
pub fn lmod_error_exit(msg: Option<&str>) -> ! {
    use crate::shells::base_shell::shell;
    if let Some(msg) = msg {
        let b64_msg = crate::tools::base64::encode64(msg);
        if !crate::utils::quiet() {
            stderr_write(&[msg]);
        }
        let n = crate::utils::last_error_var_name();
        let mut v = Var::new(n, None, false, None);
        v.set(Some(&b64_msg));
        let mut var_t = crate::shells::base_shell::VarT::new();
        var_t.insert(n.to_string(), Rc::new(RefCell::new(v)));
        shell().expand(&var_t);
    }
    shell().report_failure();
    crate::utils::os_exit(1)
}

/// `unload_internal(mA)` (modfuncs.lua global).
pub fn unload_internal(m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("unload_internal", m_a);
    crate::mrc::MRC::set_display_mode("all");
    let cur = mcp();
    mcp_stack_push(cur.clone());
    let new = cur.build_unload().unwrap_or(cur);
    set_mcp(new.clone());
    let b = new.unload(m_a);
    set_mcp(mcp_stack_pop());
    dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
    dbg::fini("unload_internal");
    b
}

/// `unload_usr_internal(mA, force)` (modfuncs.lua global).
pub fn unload_usr_internal(m_a: &[MRef], force: bool) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["unload_usr_internal(mA={", &m_a_list(m_a), "},force=", &force.to_string(), ")"]);
    }
    crate::mrc::MRC::set_display_mode("all");
    mcp_stack_push(mcp());
    let new = build("unload", None);
    set_mcp(new.clone());
    let b = unload_usr(new.as_ref(), m_a, force);
    set_mcp(mcp_stack_pop());
    dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
    dbg::fini("unload_usr_internal");
    b
}

// ---- user load registry ----

/// l_registerUserLoads(mA)
fn register_user_loads(m_a: &[MRef]) {
    dbg::start(&["l_registerUserLoads(mA)"]);
    let stack_depth = frame_stk().borrow().stack_depth();
    for m in m_a {
        let user_name = m.borrow().user_name();
        g(|g| g.load_t.insert(user_name.clone(), (m.clone(), stack_depth)));
        dbg::print(&["Registering userName: ", &user_name, "\n"]);
    }
    dbg::fini("l_registerUserLoads");
}

/// l_unRegisterUserLoads(mA, force)
fn unregister_user_loads(m_a: &[MRef], force: bool) {
    if dbg::active() {
        dbg::start(&["l_unRegisterUserLoads(mA={", &m_a_list(m_a), "}, force=", &force.to_string(), ")"]);
    }
    for m in m_a {
        let user_name = m.borrow().user_name();
        let removed = g(|g| match g.load_t.get(&user_name) {
            Some((_, depth)) if *depth > 0 || force => g.load_t.remove(&user_name).is_some(),
            _ => false,
        });
        if removed {
            dbg::print(&["Unregister userName: ", &user_name, "\n"]);
        }
    }
    dbg::fini("l_unRegisterUserLoads");
}

/// l_compareRequestedLoadsWithActual() -> (showNames, userNames), sorted by userName.
fn compare_requested_loads_with_actual() -> (Vec<String>, Vec<String>) {
    dbg::start(&["l_compareRequestedLoadsWithActual()"]);
    let mt = frame_mt();
    let entries: Vec<(String, MRef)> = g(|g| g.load_t.iter().map(|(k, v)| (k.clone(), v.0.clone())).collect());
    let (mut aa, mut bb) = (Vec::new(), Vec::new());
    for (user_name, m) in entries {
        let sn = m.borrow_mut().sn();
        let active = sn.as_deref().is_some_and(|sn| mt.borrow().have(sn, "active"));
        if !active {
            let show = m.borrow_mut().show();
            dbg::print(&["not active: userName: ", &user_name, ", mname:show(): ", &show, "\n"]);
            aa.push(show);
            bb.push(user_name);
        }
    }
    dbg::fini("l_compareRequestedLoadsWithActual");
    (aa, bb)
}

/// l_check_for_valid_name(kind, name)
fn check_for_valid_name(kind: &str, name: &str) {
    let ok = crate::tools::lua_pattern::find(name, "^[a-zA-Z_][a-zA-Z0-9_]*", 1, false)
        .is_some_and(|(_, j, _)| j == name.len());
    if !ok {
        lmod_error(msg_tbl(&[("msg", "e_BadName".into()), ("kind", kind.into()), ("name", name.into())]));
    }
}

/// l_check_for_valid_alias_name(kind, name)
fn check_for_valid_alias_name(kind: &str, name: &str) {
    if name.contains([' ', '\t']) {
        lmod_error(msg_tbl(&[("msg", "e_BadAlias".into()), ("kind", kind.into()), ("name", name.into())]));
    }
}

/// l_createStackName(name)
fn create_stack_name(name: &str) -> String {
    format!("__LMOD_STACK_{name}")
}

// ---- base functions of MainControl.lua ----

/// MainControl.setenv.
pub fn setenv(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    let value = tostr(a, 2);
    let respect = a.pos.get(2).cloned().flatten().is_some_and(|v| v.truthy());
    dbg::start(&["MainControl:setenv(\"", &name, "\", \"", &value, "\", \"", &respect.to_string(), "\")"]);
    if respect && std::env::var_os(&name).is_some() {
        dbg::print(&["Respecting old value"]);
        dbg::fini("MainControl:setenv");
        return;
    }
    with_var(&name, None, false, None, |v| v.set(Some(&value)));
    dbg::fini("MainControl:setenv");
}

/// MainControl.setenv_env.
pub fn setenv_env(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    // value == false -> nil
    let value = match a.pos.get(1).cloned().flatten() {
        None | Some(LVal::Bool(false)) => None,
        Some(v) => Some(v.to_lua_string()),
    };
    dbg::start(&["MainControl:setenv_env(\"", &name, "\", \"", value.as_deref().unwrap_or("nil"), "\")"]);
    crate::var::setenv_posix(&name, value.as_deref());
    dbg::fini("MainControl:setenv_env");
}

/// MainControl.unsetenv.
pub fn unsetenv(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    let value = a.str(2);
    let respect = a.pos.get(2).cloned().flatten().is_some_and(|v| v.truthy());
    dbg::start(&["MainControl:unsetenv(\"", &name, "\", \"", value.as_deref().unwrap_or("nil"), "\")"]);
    if respect && std::env::var(&name).ok() != value {
        dbg::print(&["Respecting old value"]);
        dbg::fini("MainControl:unsetenv");
        return;
    }
    with_var(&name, None, false, None, |v| v.unset(&a.cmd_name));
    // Unset stack variable if it exists (Lua unsets varT[name] again).
    let stack_name = create_stack_name(&name);
    let var_t = frame_var_t();
    let has_stack = var_t.borrow().contains_key(&stack_name);
    if has_stack {
        with_var(&name, None, false, None, |v| v.unset(&a.cmd_name));
    }
    dbg::fini("MainControl:unsetenv");
}

/// MainControl.pushenv.
pub fn pushenv(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    let value = match a.pos.get(1).cloned().flatten() {
        None | Some(LVal::Bool(false)) => None,
        Some(v) => Some(v.to_lua_string()),
    };
    dbg::start(&["MainControl:pushenv(\"", &name, "\", \"", value.as_deref().unwrap_or("nil"), "\")"]);
    let stack_name = create_stack_name(&name);
    let v64 = match std::env::var(&name) {
        Ok(v) => crate::tools::base64::encode64(&v),
        Err(_) => "false".to_string(),
    };
    with_var(&name, None, false, None, |v| v.set(value.as_deref()));

    let nodups = false;
    match std::env::var(&stack_name) {
        Err(_) => {
            // Save old variable at top of stack that is only 1 deep.
            let var = Var::new(&stack_name, Some(&v64), nodups, Some(":"));
            frame_var_t().borrow_mut().insert(stack_name, var);
        }
        Ok(old_v) => {
            dbg::print(&["oldV: \"", &old_v, "\", value: \"", value.as_deref().unwrap_or("nil"), "\",v64: ", &v64, "\n"]);
            with_var(&stack_name, None, false, None, |v| v.prepend(Some(&v64), nodups, 0.0));
        }
    }
    dbg::fini("MainControl:pushenv");
}

/// MainControl.popenv.
pub fn popenv(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    dbg::start(&["MainControl:popenv(\"", &name, "\", \"", &tostr(a, 2), "\")"]);
    let stack_name = create_stack_name(&name);
    let mut v64 = None;
    with_var(&stack_name, None, false, None, |v| v64 = v.pop());
    dbg::print(&["stackName: ", &stack_name, ", v64: \"", v64.as_deref().unwrap_or("nil"), "\"\n"]);
    let v = match v64.as_deref() {
        Some("false") | None => None,
        Some(s) => Some(crate::tools::base64::decode64(s)),
    };
    dbg::print(&["v: ", v.as_deref().unwrap_or("nil"), "\n"]);
    with_var(&name, None, false, None, |var| var.set(v.as_deref()));
    dbg::fini("MainControl:popenv");
}

/// `name == ModulePath`.
fn is_module_path(name: &str) -> bool {
    name == "MODULEPATH"
}

/// MainControl.prepend_path.
pub fn prepend_path(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    let value = tostr(a, 2);
    let mut nodups = !crate::utils::allow_dups(!named_truthy(a, "nodups"));
    let priority = -named_num(a, "priority");
    let delim = named_str(a, "delim").unwrap_or_else(|| ":".into());
    if dbg::active() {
        dbg::start(&["MainControl:prepend_path{\"", &name, "\", \"", &value, "\", delim=\"", &delim,
            "\", nodups=\"", &nodups.to_string(), "\", priority=", &crate::lval::fmt_num(priority), "}"]);
    }
    let var_nodups = nodups;
    nodups = is_module_path(&name) || nodups;
    with_var(&name, None, var_nodups, Some(&delim), |v| v.prepend(Some(&value), nodups, priority));
    dbg::fini("MainControl:prepend_path");
}

/// MainControl.append_path.
pub fn append_path(_mc: &dyn MainControl, a: &ArgT) {
    let name = tostr(a, 1);
    let value = tostr(a, 2);
    let mut nodups = !crate::utils::allow_dups(!named_truthy(a, "nodups"));
    let priority = named_num(a, "priority");
    let delim = named_str(a, "delim").unwrap_or_else(|| ":".into());
    if dbg::active() {
        dbg::start(&["MainControl:append_path{\"", &name, "\", \"", &value, "\", delim=\"", &delim,
            "\", nodups=\"", &nodups.to_string(), "\", priority=", &crate::lval::fmt_num(priority), "}"]);
    }
    nodups = is_module_path(&name) || nodups;
    with_var(&name, None, nodups, Some(&delim), |v| v.append(Some(&value), nodups, priority));
    dbg::fini("MainControl:append_path");
}

/// MainControl.remove_path.
pub fn remove_path(_mc: &dyn MainControl, a: &ArgT) {
    remove_path_where(a, named_str(a, "where"));
}

fn remove_path_where(a: &ArgT, where_: Option<String>) {
    let name = tostr(a, 1);
    let value = tostr(a, 2);
    let mut nodups = !crate::utils::allow_dups(!named_truthy(a, "nodups"));
    let priority = named_num(a, "priority");
    let delim = named_str(a, "delim").unwrap_or_else(|| ":".into());
    let force = named_truthy(a, "force");
    let where_ = where_.unwrap_or_default();
    if dbg::active() {
        dbg::start(&["MainControl:remove_path{\"", &name, "\", \"", &value, "\", delim=\"", &delim,
            "\", nodups=", &nodups.to_string(), ", priority=", &crate::lval::fmt_num(priority),
            ", where=", &where_, ", force=", &force.to_string(), "}"]);
    }
    nodups = is_module_path(&name) || nodups;
    with_var(&name, None, nodups, Some(&delim), |v| v.remove(Some(&value), &where_, priority, nodups, force));
    dbg::fini("MainControl:remove_path");
}

/// MainControl.remove_path_first.
pub fn remove_path_first(_mc: &dyn MainControl, a: &ArgT) {
    remove_path_where(a, Some("first".into()));
}
/// MainControl.remove_path_last.
pub fn remove_path_last(_mc: &dyn MainControl, a: &ArgT) {
    remove_path_where(a, Some("last".into()));
}

/// MainControl.set_alias.
pub fn set_alias(_mc: &dyn MainControl, name: &str, value: &str) {
    let name = name.trim_matches(|c: char| c.is_ascii_whitespace());
    dbg::start(&["MainControl:set_alias(\"", name, "\", \"", value, "\")"]);
    check_for_valid_alias_name("set_alias", name);
    with_var(name, None, false, None, |v| v.set_alias(Some(value)));
    dbg::fini("MainControl:set_alias");
}
/// MainControl.unset_alias.
pub fn unset_alias(_mc: &dyn MainControl, name: &str, value: &str) {
    let name = name.trim_matches(|c: char| c.is_ascii_whitespace());
    dbg::start(&["MainControl:unset_alias(\"", name, "\", \"", value, "\")"]);
    with_var(name, None, false, None, |v| v.unset_alias());
    dbg::fini("MainControl:unset_alias");
}
/// MainControl.set_shell_function.
pub fn set_shell_function(_mc: &dyn MainControl, name: &str, bash_func: &str, csh_func: &str) {
    let name = name.trim_matches(|c: char| c.is_ascii_whitespace());
    dbg::start(&["MainControl:set_shell_function(\"", name, "\", \"", bash_func, "\"", "\", \"", csh_func, "\""]);
    check_for_valid_alias_name("set_shell_function", name);
    with_var(name, None, false, None, |v| v.set_shell_function(Some(bash_func), Some(csh_func)));
    dbg::fini("MainControl:set_shell_function");
}
/// MainControl.unset_shell_function.
pub fn unset_shell_function(_mc: &dyn MainControl, name: &str, bash_func: &str, csh_func: &str) {
    let name = name.trim_matches(|c: char| c.is_ascii_whitespace());
    dbg::start(&["MainControl:unset_shell_function(\"", name, "\", \"", bash_func, "\"", "\", \"", csh_func, "\""]);
    with_var(name, None, false, None, |v| v.unset_shell_function_def());
    dbg::fini("MainControl:unset_shell_function");
}

/// MainControl.execute.
pub fn execute(mc: &dyn MainControl, t: &ArgT) {
    dbg::start(&["MainControl:execute(t)"]);
    let my_mode = mc.mode();
    let mode_a: Vec<String> = t.get("modeA").and_then(LVal::as_tbl).map(msg_parts).unwrap_or_default();
    for m in &mode_a {
        if *m == my_mode || m.to_lowercase() == "all" {
            let cmd = named_str(t, "cmd").unwrap_or_default();
            crate::exec::Exec::singleton().borrow_mut().register(&[cmd]);
            break;
        }
    }
    dbg::fini("MainControl:execute");
}
/// MainControl.myShellName.
pub fn my_shell_name(_mc: &dyn MainControl) -> String {
    crate::shells::base_shell::shell().name()
}
/// MainControl.myShellType.
pub fn my_shell_type(_mc: &dyn MainControl) -> String {
    crate::shells::base_shell::shell().type_()
}
/// MainControl.myFileName.
pub fn my_file_name(_mc: &dyn MainControl) -> Option<String> {
    frame_stk().borrow().fn_()
}
/// MainControl.myModuleFullName.
pub fn my_module_full_name(_mc: &dyn MainControl) -> Option<String> {
    frame_stk().borrow().full_name()
}
/// MainControl.myModuleUsrName.
pub fn my_module_usr_name(_mc: &dyn MainControl) -> Option<String> {
    frame_stk().borrow().user_name()
}
/// MainControl.myModuleUsrAndAliasName.
pub fn my_module_usr_and_alias_name(mc: &dyn MainControl) -> (Option<String>, Option<String>) {
    let usr = mc.my_module_usr_name();
    let mname = frame_stk().borrow().mname();
    if mname.is_some_and(|m| m.borrow_mut().dot_hidden_alias_load()) {
        return (usr, mc.my_module_full_name());
    }
    (usr.clone(), usr)
}
/// MainControl.myModuleFullNameAndAlias.
pub fn my_module_full_name_and_alias(mc: &dyn MainControl) -> (Option<String>, Option<String>) {
    let true_full_name = mc.my_module_full_name();
    let alias = true_full_name.as_deref().map(crate::utils::strip_hide_prefix_from_full_name);
    (alias, true_full_name)
}
/// MainControl.myModuleName.
pub fn my_module_name(_mc: &dyn MainControl) -> Option<String> {
    frame_stk().borrow().sn()
}
/// MainControl.myModuleVersion.
pub fn my_module_version(_mc: &dyn MainControl) -> Option<String> {
    frame_stk().borrow().version()
}

/// MainControl.msg_raw.
pub fn msg_raw(_mc: &dyn MainControl, msg: &LTbl) {
    if crate::utils::quiet() {
        return;
    }
    let parts = msg_parts(msg);
    stderr_write(&parts.iter().map(String::as_str).collect::<Vec<_>>());
}

/// MainControl.message.
pub fn message(_mc: &dyn MainControl, msg: &LTbl) {
    i18n::build_i18n_messages();
    if crate::utils::quiet() {
        return;
    }
    let twidth = crate::tools::term_width::term_width();
    let s = if is_tbl_msg(msg) {
        let key = tbl_str(msg, "msg");
        let text = key.as_deref().and_then(|k| i18n::i18n(k, msg)).unwrap_or_else(|| "Unknown Message".into());
        let text = err_warn_msg_hook("lmodmessage", key.as_deref(), text, msg);
        crate::utils::build_msg(twidth, &[&text])
    } else {
        let parts = msg_parts(msg);
        crate::utils::build_msg(twidth, &parts.iter().map(String::as_str).collect::<Vec<_>>())
    };
    stderr_write(&[&s, "\n"]);
}

/// MainControl.warning.
pub fn warning(_mc: &dyn MainControl, msg: &LTbl) {
    i18n::build_i18n_messages();
    if !crate::utils::quiet() && crate::utils::have_warnings() {
        let label = crate::colorize::colorize(Some("red"), &i18n_s("warnTitle", &LTbl::new()));
        let mut s_a = generate_msg("lmodwarning", &label, msg);
        s_a.push("\n".into());
        s_a.push(module_stack_trace_back(None));
        s_a.push("\n".into());
        stderr_write(&[&s_a.concat(), "\n"]);
    }
}

/// MainControl.error.
pub fn error(_mc: &dyn MainControl, msg: &LTbl) {
    i18n::build_i18n_messages();
    // Check for user loads that failed.
    let missing: Vec<(String, Option<String>, String)> =
        g(|g| g.missing_module_t.iter().map(|(u, (sn, show))| (u.clone(), sn.clone(), show.clone())).collect());
    if !missing.is_empty() {
        let mt = frame_mt();
        let (mut aa, mut bb) = (Vec::new(), Vec::new());
        // BTreeMap order == sorted by userName
        for (user_name, sn, show_name) in missing {
            dbg::print(&["MainControl:error: sn: ", sn.as_deref().unwrap_or("nil"), ", userName: ", &user_name,
                ", showName: ", &show_name, "\n"]);
            let active = sn.as_deref().is_some_and(|sn| mt.borrow().have(sn, "active"));
            if !active {
                aa.push(show_name);
                bb.push(user_name);
            }
        }
        g(|g| g.missing_module_t.clear());
        if !aa.is_empty() {
            error_on_missing_loaded_modules(&aa, &bb);
        }
    }

    let label = crate::colorize::colorize(Some("red"), &i18n_s("errTitle", &LTbl::new()));
    let mut s_a = generate_msg("lmoderror", &label, msg);
    s_a.push("\n".into());

    // Lua: argA.n == 1 -> argA[1].noTraceBack (nil for a string)
    let no_trace_back = if is_tbl_msg(msg) {
        msg.get(&"noTraceBack".into()).is_some_and(LVal::truthy)
    } else {
        false
    };
    if !no_trace_back {
        let a = STACK_TRACE_BACK_A.with(|a| a.borrow().concat());
        if !a.is_empty() {
            s_a.push(a);
            s_a.push("\n".into());
        }
        s_a.push(module_stack_trace_back(None));
        s_a.push("\n".into());
    }
    lmod_error_exit(Some(&s_a.concat()))
}

/// MainControl.quiet.
pub fn quiet(_mc: &dyn MainControl) {}

/// MainControl.mustLoad.
pub fn must_load(_mc: &dyn MainControl) {
    dbg::start(&["MainControl:mustLoad()"]);
    let (aa, bb) = compare_requested_loads_with_actual();
    error_on_missing_loaded_modules(&aa, &bb);
    dbg::fini("MainControl:mustLoad");
}
/// MainControl.registerDependencyCk.
pub fn register_dependency_ck(_mc: &dyn MainControl) {
    g(|g| g.perform_dep_ck = true);
}
/// MainControl.performDependencyCk.
pub fn perform_dependency_ck(mc: &dyn MainControl) {
    if !g(|g| g.perform_dep_ck) {
        return;
    }
    dbg::start(&["MainControl:performDependencyCk()"]);
    let t0 = crate::utils::epoch();
    Hub::singleton().borrow().dependency_ck();
    crate::timer::Timer::singleton().borrow_mut().delta_t("performDependencyCk", crate::utils::epoch() - t0);
    report_missing_dep_modules(mc);
    dbg::fini("MainControl:performDependencyCk");
}

fn add_miss_dep(user_name: String, name: String) {
    g(|g| g.miss_dep_t.entry(user_name).or_default().push(name));
}

/// MainControl.dependencyCk.
pub fn dependency_ck(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:dependencyCk", m_a);
    let full_name = frame_stk().borrow().full_name().unwrap_or_default();
    for m in m_a {
        if !m.borrow_mut().isloaded() {
            add_miss_dep(m.borrow().user_name(), full_name.clone());
        }
    }
    dbg::fini("MainControl:dependencyCk");
    Vec::new()
}
/// MainControl.dependencyCk_any.
pub fn dependency_ck_any(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:dependencyCk_any", m_a);
    let (mt, full_name, sn) = {
        let fs = frame_stk();
        let fs = fs.borrow();
        (fs.mt(), fs.full_name().unwrap_or_default(), fs.sn().unwrap_or_default())
    };
    let child_sn = mt.borrow_mut().pop_depends_on_any_ck(&sn);
    let Some(child_sn) = child_sn else { return Vec::new() };
    for m in m_a {
        let sn = m.borrow_mut().sn();
        if sn.as_deref() != Some(child_sn.as_str()) {
            continue;
        }
        if !m.borrow_mut().isloaded() {
            add_miss_dep(m.borrow().user_name(), full_name.clone());
        }
    }
    dbg::fini("MainControl:dependencyCk_any");
    Vec::new()
}
/// MainControl.addMissingDepModule.
pub fn add_missing_dep_module(_mc: &dyn MainControl, user_name: &str, name: &str) {
    add_miss_dep(user_name.to_string(), name.to_string());
}
/// MainControl.reportMissingDepModules.
pub fn report_missing_dep_modules(_mc: &dyn MainControl) {
    let t = g(|g| g.miss_dep_t.clone());
    if t.is_empty() {
        return;
    }
    let term_width = crate::tools::term_width::term_width();
    let border = crate::colorize::colorize(Some("red"), &"-".repeat(term_width.saturating_sub(1)));
    let a: Vec<String> = t.iter().map(|(k, v)| format!("{k} (required by: {})", v.join(", "))).collect();
    lmod_warning(msg_tbl(&[
        ("msg", "w_MissingModules".into()),
        ("border", border.into()),
        ("missing", a.join(", ").into()),
    ]));
}

/// `myModuleName()` (modfuncs global: `mcp:myModuleName()`).
fn my_module_name_g() -> String {
    mcp().my_module_name().unwrap_or_default()
}

/// MainControl.depends_on.
pub fn depends_on(mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:depends_on", m_a);
    let mut m_b = Vec::new();
    for m in m_a {
        if !m.borrow_mut().isloaded() {
            m.borrow_mut().set_depends_on_flag(true);
            m_b.push(m.clone());
        } else {
            m.borrow_mut().sn();
            let mt = frame_mt();
            let mut copy = m.borrow().clone();
            mt.borrow_mut().safely_incr_ref_count(&mut copy);
        }
    }
    register_user_loads(&m_b);
    let a = mc.load(&m_b);

    // Get a new mt after all loads then record dependencies in myModuleName()
    let sn = my_module_name_g();
    let mut copies = mname_copies(m_a);
    frame_mt().borrow_mut().record_depends_on(&sn, &mut copies);

    register_dependency_ck(mc);
    dbg::fini("MainControl:depends_on");
    a
}

/// MainControl.depends_on_any.
pub fn depends_on_any(mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:depends_on_any", m_a);
    let sn = my_module_name_g();
    let mut m_b = Vec::new();
    for m in m_a {
        let child_sn = m.borrow_mut().sn();
        if m.borrow_mut().isloaded() {
            let mt = frame_mt();
            let mut copy = m.borrow().clone();
            mt.borrow_mut().safely_incr_ref_count(&mut copy);
            mt.borrow_mut().save_depends_on_any(&sn, child_sn.as_deref().unwrap_or(""));
            let mut copies = mname_copies(m_a);
            mt.borrow_mut().record_depends_on_any(&sn, &mut copies);
            register_dependency_ck(mc);
            dbg::fini("MainControl:depends_on_any");
            return Vec::new();
        } else if child_sn.is_some() {
            m_b.push(m.clone());
        }
    }

    if m_b.is_empty() {
        lmod_error(msg_tbl(&[("msg", "e_Failed_depends_any".into()), ("module_list", m_a_list(m_a).into())]));
        return Vec::new();
    }

    let m_c = vec![m_b[0].clone()];
    m_c[0].borrow_mut().set_depends_on_flag(true);
    let child_sn = m_c[0].borrow_mut().sn().unwrap_or_default();
    frame_mt().borrow_mut().save_depends_on_any(&sn, &child_sn);

    register_user_loads(&m_c);
    let a = mc.load(&m_c);

    let mut copies = mname_copies(m_a);
    frame_mt().borrow_mut().record_depends_on_any(&sn, &mut copies);

    register_dependency_ck(mc);
    dbg::fini("MainControl:depends_on_any");
    a
}

/// MainControl.forgo.
pub fn forgo(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:forgo", m_a);
    let mut m_b = Vec::new();
    for m in m_a {
        let Some(sn) = m.borrow_mut().sn() else { continue };
        let ref_count = frame_mt().borrow_mut().decr_ref_count(&sn);
        if ref_count.is_some_and(|r| r < 1) {
            m_b.push(m.clone());
        }
    }
    unregister_user_loads(&m_b, false);
    let aa = unload_internal(&m_b);
    dbg::fini("MainControl:forgo");
    aa
}

/// MainControl.forgo_any.
pub fn forgo_any(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:forgo_any", m_a);
    let child_sn = frame_mt().borrow_mut().pop_depends_on_any(&my_module_name_g());
    let Some(child_sn) = child_sn else { return Vec::new() };
    let mut m_b = Vec::new();
    for m in m_a {
        let Some(sn) = m.borrow_mut().sn() else { continue };
        if sn != child_sn {
            continue;
        }
        // The only depends_on_any module that we "loaded": decrement the
        // ref count and unload when it is zero.
        let ref_count = frame_mt().borrow_mut().decr_ref_count(&sn);
        if ref_count.is_some_and(|r| r < 1) {
            m_b.push(m.clone());
        }
        break;
    }
    unregister_user_loads(&m_b, false);
    let aa = unload_internal(&m_b);
    dbg::fini("MainControl:forgo_any");
    aa
}

/// MainControl.setOriginalUserRequest.
pub fn set_original_user_request(_mc: &dyn MainControl, m_a: &[MRef]) {
    let entries: Vec<RequestedEntry> = m_a
        .iter()
        .map(|m| RequestedEntry { user_name: m.borrow().user_name(), show_name: m.borrow_mut().show(), mname: m.clone() })
        .collect();
    g(|g| g.all_requested = entries);
}

/// MainControl.load_usr.
pub fn load_usr(mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:load_usr", m_a);
    let count = frame_stk().borrow().count();
    if crate::utils::check_syntax_mode() && count > 1 {
        dbg::print(&["frameStk:count(): ", &count.to_string(), "\n"]);
        dbg::fini("MainControl:load_usr");
        return Vec::new();
    }
    register_user_loads(m_a);
    let a = mc.load(m_a);
    dbg::fini("MainControl:load_usr");
    a
}

/// MainControl.load.
pub fn load(mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:load", m_a);
    let hub = Hub::singleton();
    let a = hub.borrow().load(m_a);
    if !crate::utils::quiet() {
        register_admin_msg(mc, m_a);
    }
    dbg::fini("MainControl:load");
    vec![a]
}

/// MainControl.load_any.
pub fn load_any(mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:load_any", m_a);
    let mut b = Vec::new();
    let mut u_a = Vec::new();
    let mut result = false;
    for m in m_a {
        b = mc.try_load(std::slice::from_ref(m));
        if m.borrow_mut().isloaded() {
            result = true;
            break;
        }
        u_a.push(m.borrow().user_name());
    }
    if !result {
        lmod_error(msg_tbl(&[("msg", "e_Failed_Load_any".into()), ("module_list", u_a.join(" ").into())]));
    }
    dbg::fini("MainControl:load_any");
    b
}

/// MainControl.mgrload.
pub fn mgrload(_mc: &dyn MainControl, required: bool, active: &LTbl) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["MainControl:mgrload(required: ", &required.to_string(), ", active=",
            &tbl_str(active, "userName").unwrap_or_default(), ")"]);
    }
    if required {
        crate::utils::activate_warning();
    } else {
        crate::utils::deactivate_warning();
    }
    let status = Hub::singleton().borrow().mgrload(active);
    dbg::fini("MainControl:mgrload");
    vec![status]
}

/// MainControl.mgr_unload.
pub fn mgr_unload(_mc: &dyn MainControl, required: bool, active: &LTbl) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["MainControl:mgr_unload(required: ", &required.to_string(), ", active=",
            &tbl_str(active, "userName").unwrap_or_default(), ")"]);
    }
    // Lua passes a single MName (not an array) to unload_internal, so #mA
    // is 0 and nothing is unloaded; keep that behavior.
    let status = unload_internal(&[]);
    dbg::fini("MainControl:mgr_unload");
    status
}

/// MainControl.try_load.
pub fn try_load(mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg::start(&["MainControl:try_load(mA)"]);
    mc.load(m_a);
    dbg::fini("MainControl:try_load");
    Vec::new()
}

/// MainControl.unload.
pub fn unload(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:unload", m_a);
    unregister_user_loads(m_a, false);
    let aa = Hub::singleton().borrow().unload(m_a);
    dbg::fini("MainControl:unload");
    aa.iter().map(Option::is_some).collect()
}

/// MainControl.build_unload (None never: returns build("unload")).
pub fn build_unload(_mc: &dyn MainControl) -> Option<Rc<dyn MainControl>> {
    let m = build("unload", None);
    dbg::print(&["MC:build_unload: Setting mcp to ", m.name(), "\n"]);
    Some(m)
}
/// MainControl.do_not_build_unload (None = keep self as mcp).
pub fn do_not_build_unload(_mc: &dyn MainControl) -> Option<Rc<dyn MainControl>> {
    None
}

/// MainControl.unload_usr.
pub fn unload_usr(mc: &dyn MainControl, m_a: &[MRef], force: bool) -> Vec<bool> {
    dbg::start(&["MainControl:unload_usr(mA)"]);
    unload(mc, m_a);
    Hub::singleton().borrow().reload_sticky(force);
    register_dependency_ck(mc);
    dbg::fini("MainControl:unload_usr");
    Vec::new()
}

/// MainControl.fake_load.
pub fn fake_load(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    if dbg::active() {
        dbg_ma("MainControl:fake_load", m_a);
        dbg::fini("MainControl:fake_load");
    }
    Vec::new()
}
/// MainControl.fake_depends_on.
pub fn fake_depends_on(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:fake_depends_on", m_a);
    let sn = my_module_name_g();
    let mut copies = mname_copies(m_a);
    frame_mt().borrow_mut().record_depends_on(&sn, &mut copies);
    dbg::fini("MainControl:fake_depends_on");
    Vec::new()
}
/// MainControl.fake_depends_on_any.
pub fn fake_depends_on_any(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg_ma("MainControl:fake_depends_on_any", m_a);
    let sn = my_module_name_g();
    let mut copies = mname_copies(m_a);
    frame_mt().borrow_mut().record_depends_on_any(&sn, &mut copies);
    dbg::fini("MainControl:fake_depends_on_any");
    Vec::new()
}

/// MainControl.conflict.
pub fn conflict(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg::start(&["MainControl:conflict(mA)"]);
    let (mt, full_name, fs_mname) = {
        let fs = frame_stk();
        let fs = fs.borrow();
        (fs.mt(), fs.full_name().unwrap_or_default(), fs.mname())
    };
    let ds_conflicts = crate::tools::cosmic::value("LMOD_DOWNSTREAM_CONFLICTS");
    let mut a = Vec::new();
    for m in m_a {
        let mut copy = {
            m.borrow_mut().sn();
            m.borrow().clone()
        };
        let user_name = copy.conflict_ck(&mt.borrow());
        if let Some(u) = user_name {
            a.push(u);
        }
    }
    if !a.is_empty() {
        lmod_error(msg_tbl(&[
            ("msg", "e_Conflict".into()),
            ("name", full_name.into()),
            ("module_list", a.join(" ").into()),
        ]));
    }
    if ds_conflicts.as_deref() == Some("yes") {
        if let Some(fm) = fs_mname {
            let mut me = fm.borrow().clone();
            let copies = mname_copies(m_a);
            frame_mt().borrow_mut().register_conflicts(&mut me, &copies);
        }
    }
    dbg::fini("MainControl:conflict");
    Vec::new()
}

/// MainControl.removeConflict.
pub fn remove_conflict(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    dbg::start(&["MainControl:removeConflict(mA)"]);
    if crate::tools::cosmic::value("LMOD_DOWNSTREAM_CONFLICTS").as_deref() == Some("yes") {
        let fs_mname = frame_stk().borrow().mname();
        if let Some(fm) = fs_mname {
            let mut me = fm.borrow().clone();
            frame_mt().borrow_mut().remove_conflicts(&mut me);
        }
    }
    dbg::fini("MainControl:removeConflict");
    Vec::new()
}

/// MainControl.prereq.
pub fn prereq(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg::start(&["MainControl:prereq(mA)"]);
    let full_name = frame_stk().borrow().full_name().unwrap_or_default();
    let a: Vec<String> = m_a.iter().filter_map(|m| m.borrow_mut().prereq()).collect();
    dbg::print(&["number found: ", &a.len().to_string(), "\n"]);
    if !a.is_empty() {
        lmod_error(msg_tbl(&[
            ("msg", "e_Prereq".into()),
            ("name", full_name.into()),
            ("module_list", a.join(" ").into()),
        ]));
    }
    dbg::fini("MainControl:prereq");
    Vec::new()
}

/// MainControl.prereq_any.
pub fn prereq_any(_mc: &dyn MainControl, m_a: &[MRef]) -> Vec<bool> {
    dbg::start(&["MainControl:prereq_any(mA)"]);
    let full_name = frame_stk().borrow().full_name().unwrap_or_default();
    let mut found = false;
    let mut a = Vec::new();
    for m in m_a {
        match m.borrow_mut().prereq() {
            None => {
                found = true;
                break;
            }
            Some(v) => a.push(v),
        }
    }
    if !found {
        lmod_error(msg_tbl(&[
            ("msg", "e_Prereq_Any".into()),
            ("name", full_name.into()),
            ("module_list", a.join(" ").into()),
        ]));
    }
    dbg::fini("MainControl:prereq_any");
    Vec::new()
}

/// MainControl.family.
pub fn family(mc: &dyn MainControl, name: &str) {
    dbg::start(&["MainControl:family(", name, ")"]);
    let full_name = frame_stk().borrow().full_name().unwrap_or_default();
    let sn = MName::new("mt", &full_name, None, None, None).sn().unwrap_or_default();
    let auto_swap = crate::tools::cosmic::value("LMOD_AUTO_SWAP");
    let _ = mc;
    check_for_valid_name("family", name);
    let old_name = frame_mt().borrow().getfamily(name);
    if let Some(old_name) = old_name {
        if old_name != sn && !crate::utils::expert() {
            if auto_swap.as_deref() != Some("no") {
                family_stack_push(&old_name, &sn);
            } else {
                lmod_error(msg_tbl(&[
                    ("msg", "e_Family_Conflict".into()),
                    ("name", name.into()),
                    ("oldName", old_name.into()),
                    ("fullName", full_name.clone().into()),
                ]));
            }
        }
    }
    frame_mt().borrow_mut().setfamily(name, &sn);
    dbg::fini("MainControl:family");
}
/// MainControl.unset_family.
pub fn unset_family(_mc: &dyn MainControl, name: &str) {
    dbg::start(&["MainControl:unset_family(", name, ")"]);
    frame_mt().borrow_mut().unsetfamily(name);
    dbg::fini("MainControl:unset_family");
}

/// MainControl.registerAdminMsg.
pub fn register_admin_msg(_mc: &dyn MainControl, m_a: &[MRef]) {
    dbg::start(&["MainControl:registerAdminMsg(mA)"]);
    let admin_a = crate::utils::read_admin();
    let mt = frame_mt();
    for m in m_a {
        let Some(sn) = m.borrow_mut().sn() else { continue };
        let (active, fn_, full_name) = {
            let mt = mt.borrow();
            (mt.have(&sn, "active"), mt.fn_(&sn).unwrap_or_default(), mt.full_name(&sn).unwrap_or_default())
        };
        if !active {
            continue;
        }
        let find = |s: &str, p: &str| crate::tools::lua_pattern::find(s, p, 1, false).is_some();
        let message = admin_a.iter().find_map(|(pattern, msg)| {
            let hit = find(&full_name, pattern)
                || full_name == *pattern
                || (pattern.starts_with('/') && (find(&fn_, pattern) || fn_ == *pattern));
            hit.then(|| msg.clone())
        });
        if let Some(message) = message {
            g(|g| g.admin_t.insert(full_name, message));
        }
    }
    dbg::fini("MainControl:registerAdminMsg");
}

/// MainControl.loaded_modules.
pub fn loaded_modules(_mc: &dyn MainControl) -> Vec<String> {
    dbg::start(&["MainControl::loaded_modules()"]);
    let a = match frame_mt().borrow().list("fullName", "active") {
        ListResult::Names(a) => a,
        ListResult::Entries(e) => e.into_iter().map(|e| e.full_name).collect(),
    };
    dbg::fini("MainControl::loaded_modules");
    a
}

/// MainControl.add_property.
pub fn add_property(_mc: &dyn MainControl, name: &str, value: &str) {
    let sn = frame_stk().borrow().sn().unwrap_or_default();
    check_for_valid_name("add_property", name);
    frame_mt().borrow_mut().add_property(&sn, name.trim(), value);
}
/// MainControl.remove_property.
pub fn remove_property(_mc: &dyn MainControl, name: &str, value: &str) {
    let sn = frame_stk().borrow().sn().unwrap_or_default();
    check_for_valid_name("remove_property", name);
    frame_mt().borrow_mut().remove_property(&sn, name.trim(), value);
}

/// MainControl.purge.
pub fn purge(_mc: &dyn MainControl, force: bool) {
    let total_a = match frame_mt().borrow().list("short", "any") {
        ListResult::Names(a) => a,
        ListResult::Entries(e) => e.into_iter().map(|e| e.sn).collect(),
    };
    if total_a.is_empty() {
        return;
    }
    let m_a: Vec<MRef> =
        total_a.iter().rev().map(|n| Rc::new(RefCell::new(MName::new("mt", n, None, None, None)))).collect();
    g(|g| g.purge_flg = true);
    unload_usr_internal(&m_a, force);
    g(|g| g.purge_flg = false);
}

/// MainControl.is_spider.
pub fn is_spider(_mc: &dyn MainControl) -> bool {
    dbg::start(&["MainControl:is_spider()"]);
    dbg::print(&["This function is deprecated: use mode instead\n"]);
    dbg::fini("MainControl:is_spider");
    false
}
/// MainControl.inherit.
pub fn inherit(_mc: &dyn MainControl) {
    dbg::start(&["MainControl:inherit()"]);
    Hub::singleton().borrow().inherit_module();
    dbg::fini("MainControl:inherit");
}

/// Run sh2mf commands in the sandbox; LmodError e_Unable_2_Load on failure.
fn run_sh2mf_cmds(sn: &str, mcmd_a: &[String], fn_: Option<String>) {
    let whole = mcmd_a.join("\n");
    dbg::print(&["whole:\n ", &whole, "\n"]);
    let status = crate::lua::sandbox::with_lua(|lua| {
        crate::lua::sandbox::sandbox_run(lua, whole.as_bytes()).map(|_| ()).map_err(|e| e.to_string())
    });
    if let Err(msg) = status {
        let user_name = frame_mt().borrow().user_name(sn).unwrap_or_default();
        lmod_error(msg_tbl(&[
            ("msg", "e_Unable_2_Load".into()),
            ("name", user_name.into()),
            ("fn", fn_.unwrap_or_default().into()),
            ("message", msg.into()),
        ]));
    }
}

/// MainControl.source_sh.
pub fn source_sh(_mc: &dyn MainControl, shell_name: &str, script: &str) {
    dbg::start(&["MainControl:source_sh(shellName: \"", shell_name, "\", script: \"", script, "\")"]);
    let sn = frame_stk().borrow().sn().unwrap_or_default();
    let mut mcmd_a = frame_mt().borrow().get_sh2mf_cmds(&sn, script);
    if mcmd_a.is_none() {
        let (success, msg, a) = crate::convert_sh2mf::convert_sh2mf(shell_name, "lua", false, script);
        if !success {
            lmod_error(msg_list(&[&msg]));
        }
        frame_mt().borrow_mut().add_sh2mf_cmds(&sn, script, &a);
        mcmd_a = Some(a);
    }
    let fn_ = frame_mt().borrow().fn_(&sn);
    run_sh2mf_cmds(&sn, &mcmd_a.unwrap_or_default(), fn_);
    dbg::fini("MainControl:source_sh");
}
/// MainControl.un_source_sh.
pub fn un_source_sh(_mc: &dyn MainControl, shell_name: &str, script: &str) {
    dbg::start(&["MainControl:un_source_sh(shellName: \"", shell_name, "\", script: \"", script, "\")"]);
    let sn = frame_stk().borrow().sn().unwrap_or_default();
    let mcmd_a = frame_mt().borrow().get_sh2mf_cmds(&sn, script).unwrap_or_default();
    // Lua calls mt:nf(sn) here (a typo that would raise); use mt:fn(sn).
    let fn_ = frame_mt().borrow().fn_(&sn);
    run_sh2mf_cmds(&sn, &mcmd_a, fn_);
    dbg::fini("MainControl:un_source_sh");
}

/// MainControl.complete.
pub fn complete(mc: &dyn MainControl, shell_name: &str, name: &str, args: &str) {
    dbg::start(&["MainControl:complete(shellName: \"", shell_name, "\", name: \"", name, "\", args: \"", args, "\""]);
    if my_shell_name(mc) != shell_name {
        dbg::fini("MainControl:complete");
        return;
    }
    let n = crate::utils::wrap_kind("complete", name);
    with_var(&n, None, false, None, |v| v.complete(Some(args)));
    dbg::fini("MainControl:complete");
}
/// MainControl.uncomplete.
pub fn uncomplete(mc: &dyn MainControl, shell_name: &str, name: &str, args: &str) {
    dbg::start(&["MainControl:uncomplete(shellName: \"", shell_name, "\", name: \"", name, "\", args: \"", args, "\""]);
    if my_shell_name(mc) != shell_name {
        dbg::fini("MainControl:complete");
        return;
    }
    let n = crate::utils::wrap_kind("complete", name);
    with_var(&n, None, false, None, |v| v.uncomplete());
    dbg::fini("MainControl:uncomplete");
}
/// MainControl.export_shell_function.
pub fn export_shell_function(_mc: &dyn MainControl, func_name: &str) {
    dbg::start(&["MainControl:export_shell_function(funcName: \"", func_name, "\")"]);
    let n = crate::utils::wrap_kind("export_shell_function", func_name);
    with_var(&n, None, false, None, |v| v.export_shell_function());
    dbg::fini("MainControl:export_shell_function");
}
/// MainControl.unexport_shell_function.
pub fn unexport_shell_function(_mc: &dyn MainControl, func_name: &str) {
    dbg::start(&["MainControl:unexport_shell_function(funcName: \"", func_name, "\")"]);
    let n = crate::utils::wrap_kind("export_shell_function", func_name);
    with_var(&n, None, false, None, |v| v.unset_shell_function());
    dbg::fini("MainControl:unexport_shell_function");
}
/// MainControl.color_banner.
pub fn color_banner(_mc: &dyn MainControl, color: Option<&str>) {
    if crate::utils::quiet() {
        return;
    }
    let term_width = crate::tools::term_width::term_width();
    let border = crate::colorize::colorize(Some(color.unwrap_or("red")), &"=".repeat(term_width.saturating_sub(1)));
    stderr_write(&[&border, "\n"]);
}

/// MainControl.LmodBreak: unregister this module and drop its frame. The
/// unwinding `error({code="LmodBreak"})` is raised by the caller
/// (modfuncs.LmodBreak) when `take_lmod_break()` is true.
pub fn lmod_break(_mc: &dyn MainControl, msg: Option<&str>) {
    dbg::start(&["MainControl:LmodBreak(msg=\"", msg.unwrap_or("nil"), "\")"]);
    if crate::tools::cosmic::value("LMOD_TRACING").as_deref() == Some("yes") {
        let stack_depth = frame_stk().borrow().stack_depth();
        let indent = "  ".repeat((stack_depth + 1).max(0) as usize);
        crate::shells::base_shell::shell().echo(&[&format!("{indent}LmodBreak called\n")]);
    }
    if let Some(m) = msg.filter(|m| !m.is_empty()) {
        lmod_message(msg_list(&[m]));
    }
    // Remove this module from the list of user requested modules to load.
    let mname = frame_stk().borrow().mname();
    if let Some(m) = mname {
        if dbg::active() {
            let sn = m.borrow_mut().sn().unwrap_or_default();
            dbg::print(&["sn: ", &sn, ", userName: ", &m.borrow().user_name(), "\n"]);
        }
        unregister_user_loads(&[m], true);
    }
    // Copy the previous frame on top of the current stack, then stop the module.
    frame_stk().borrow_mut().lmod_break();
    LMOD_BREAK.with(|b| b.set(true));
    dbg::fini("MainControl:LmodBreak");
}

/// MainControl.userInGroups.
pub fn user_in_groups(_mc: &dyn MainControl, groups: &[String]) -> bool {
    let (grps, _) = crate::tools::capture::capture("groups 2> /dev/null", None);
    for gname in crate::tools::string_utils::split(&grps, "[ \n]") {
        if groups.contains(&gname) {
            return true;
        }
    }
    let (user_id, _) = crate::tools::capture::capture("id -u 2> /dev/null", None);
    let is_root = user_id.trim().parse::<f64>().is_ok_and(|v| v == 0.0);
    let rt = crate::options::master_tbl().borrow().rt;
    dbg::print(&["M.userInGroups: isRoot: ", &is_root.to_string(), ", RT: ", &rt.to_string(), "\n"]);
    is_root && !rt
}

/// MainControl.add_missing_module.
pub fn add_missing_module(_mc: &dyn MainControl, user_name: &str, sn: Option<&str>, show_name: &str) {
    dbg::start(&["mcp:add_missing_module(userName: ", user_name, ", sn: ", sn.unwrap_or("nil"), ", showName: ", show_name, ")"]);
    g(|g| g.missing_module_t.insert(user_name.into(), (sn.map(Into::into), show_name.into())));
    dbg::fini("mcp:add_missing_module");
}
/// MainControl.remove_missing_module.
pub fn remove_missing_module(_mc: &dyn MainControl, user_name: &str, sn: Option<&str>, show_name: &str) {
    dbg::start(&["mcp:remove_missing_module(userName: ", user_name, ", sn: ", sn.unwrap_or("nil"), ", showName: ", show_name, ")"]);
    g(|g| {
        g.missing_module_t.remove(user_name);
        g.missing_module_t.remove(show_name);
    });
    dbg::fini("mcp:remove_missing_module");
}
/// MainControl.haveDynamicMPATH (empty outside spider mode).
pub fn have_dynamic_mpath(_mc: &dyn MainControl) {}

// ---- module-level functions (no self) ----

/// mAList(mA): comma-joined userNames (global in Lua).
pub fn m_a_list(m_a: &[MRef]) -> String {
    m_a.iter().map(|m| m.borrow().user_name()).collect::<Vec<_>>().join(", ")
}
/// MainControl.familyStackPush(oldName, sn).
pub fn family_stack_push(old_name: &str, sn: &str) {
    dbg::start(&["familyStackPush(", old_name, ", ", sn, ")"]);
    let mt = frame_mt();
    let (old_user, old_full, new_user, new_full) = {
        let mt = mt.borrow();
        (mt.user_name(old_name), mt.full_name(old_name), mt.user_name(sn), mt.full_name(sn))
    };
    dbg::print(&["removing old sn: ", old_name, ",old userName: ", old_user.as_deref().unwrap_or("nil"), "\n"]);
    g(|g| {
        if let Some(u) = &old_user {
            g.load_t.remove(u);
        }
        g.module_stk.push(FamilyEntry { sn: old_name.into(), full_name: old_full, user_name: old_user });
        g.module_stk.push(FamilyEntry { sn: sn.into(), full_name: new_full, user_name: new_user });
    });
    dbg::fini("familyStackPush");
}
/// MainControl.familyStackTop() -> (old, new).
pub fn family_stack_top() -> (Option<FamilyEntry>, Option<FamilyEntry>) {
    g(|g| {
        let n = g.module_stk.len();
        let new = g.module_stk.last().cloned();
        let old = if n >= 2 { g.module_stk.get(n - 2).cloned() } else { None };
        (old, new)
    })
}
/// MainControl.familyStackPop() -> (old, new).
pub fn family_stack_pop() -> (Option<FamilyEntry>, Option<FamilyEntry>) {
    g(|g| {
        let new = g.module_stk.pop();
        let old = g.module_stk.pop();
        (old, new)
    })
}
/// MainControl.processFamilyStack(fullName).
pub fn process_family_stack(full_name: &str) -> bool {
    g(|g| g.module_stk.last().is_some_and(|e| e.full_name.as_deref() == Some(full_name)))
}
/// MainControl.familyStackEmpty().
pub fn family_stack_empty() -> bool {
    GLOBALS.with(|g| g.borrow().module_stk.is_empty())
}
/// MainControl.reportAdminMsgs().
pub fn report_admin_msgs() {
    use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
    dbg::start(&["MainControl:reportAdminMsgs()"]);
    let t = g(|g| g.admin_t.clone());
    if !t.is_empty() {
        let term_width = crate::tools::term_width::term_width();
        let border = crate::colorize::colorize(Some("red"), &"-".repeat(term_width.saturating_sub(1)));
        let args = msg_tbl(&[("border", border.into())]);
        stderr_write(&[&i18n_s("m_Module_Msgs", &args)]);
        for (k, v) in &t {
            stderr_write(&["\n", k, ":\n"]);
            let max_len = crate::tools::string_utils::split(v, "\n").iter().map(String::len).max().unwrap_or(0);
            if max_len < term_width.saturating_sub(1) {
                stderr_write(&[v, "\n"]);
            } else {
                let bt = BeautifulTbl::new(BeautifulTblArgs {
                    tbl: vec![vec![" ".into(), v.clone()]],
                    wrapped: true,
                    column: term_width.saturating_sub(1),
                    ..Default::default()
                });
                stderr_write(&[&bt.build_tbl(), "\n"]);
            }
        }
        stderr_write(&[&i18n_s("m_Module_Msgs_close", &args)]);
    }
    dbg::fini("MainControl:reportAdminMsgs");
}
/// purgeFlg() (global in Lua).
pub fn purge_flg() -> bool {
    GLOBALS.with(|g| g.borrow().purge_flg)
}

// ---- "show command to load module on failure" (Issue #805) ----

type Path = Vec<String>;
/// (userName, mname:sn()) of each s_allRequestedT entry.
type ReqA = [(String, Option<String>)];

fn tget<'a>(t: &'a LTbl, k: &str) -> Option<&'a LVal> {
    t.get(&LKey::Str(k.into()))
}
fn tget_tbl<'a>(t: &'a LTbl, k: &str) -> Option<&'a LTbl> {
    tget(t, k).and_then(LVal::as_tbl)
}
/// Array part 1..#t.
fn items(t: &LTbl) -> Vec<&LVal> {
    (1..=tbl_len(t)).map(|i| &t[&LKey::Int(i as i64)]).collect()
}
fn to_path(v: &LVal) -> Option<Path> {
    v.as_tbl().map(|t| items(t).iter().map(|x| x.to_lua_string()).collect())
}
fn wv_of(e: &LTbl) -> String {
    tbl_str(e, "wV").or_else(|| tbl_str(e, "pV")).unwrap_or_default()
}
/// Entries of dbT[sn] (pairs order = key order here).
fn module_data<'a>(db_t: &'a LTbl, sn: &str) -> Option<Vec<&'a LTbl>> {
    tget_tbl(db_t, sn).map(|m| m.values().filter_map(LVal::as_tbl).collect())
}

/// l_extract_sn: userName:match("([^/]+)") or userName
fn extract_sn(user_name: &str) -> String {
    user_name.split('/').find(|s| !s.is_empty()).unwrap_or(user_name).to_string()
}
/// l_is_unversioned
fn is_unversioned(user_name: &str) -> bool {
    user_name == extract_sn(user_name)
}
/// l_path_suffix_match
fn path_suffix_match(entry: &[String], path: &[String]) -> bool {
    if entry.len() > path.len() {
        return false;
    }
    let off = path.len() - entry.len();
    entry.iter().enumerate().all(|(i, e)| *e == path[off + i])
}
/// l_find_db_entry
fn find_db_entry<'a>(full_name: &str, db_t: &'a LTbl) -> Option<&'a LTbl> {
    module_data(db_t, &extract_sn(full_name))?
        .into_iter()
        .find(|e| tbl_str(e, "fullName").as_deref() == Some(full_name))
}
/// l_dep_fixed_fullName
fn dep_fixed_full_name(dep: &LTbl) -> Option<String> {
    let version = tget_tbl(dep, "version")?;
    if tbl_str(version, "kind").as_deref() != Some("fixed") {
        return None;
    }
    let sn = tbl_str(dep, "sn").unwrap_or_default();
    let value = tbl_str(version, "value").unwrap_or_default();
    Some(crate::tools::file_ops::path_join(&[&sn, &value]))
}
/// l_version_satisfies_between
fn version_satisfies_between(version_str: &str, desc: &LTbl) -> bool {
    if tbl_str(desc, "kind").as_deref() != Some("between") {
        return false;
    }
    let Some(bounds) = tget_tbl(desc, "value") else { return false };
    let pv = crate::parse_version::parse_version(version_str);
    let lower = bounds.get(&LKey::Int(1)).map_or(" ".into(), |b| crate::parse_version::parse_version(&b.to_lua_string()));
    let upper = bounds.get(&LKey::Int(2)).map_or("~".into(), |b| crate::parse_version::parse_version(&b.to_lua_string()));
    pv >= lower && pv <= upper
}
/// l_dep_between_fullName
fn dep_between_full_name(dep: &LTbl, db_t: &LTbl) -> Option<String> {
    let desc = tget_tbl(dep, "version")?;
    if tbl_str(desc, "kind").as_deref() != Some("between") {
        return None;
    }
    let dep_sn = tbl_str(dep, "sn").unwrap_or_default();
    let mut best: Option<(String, String)> = None; // (wV, fullName)
    for e in module_data(db_t, &dep_sn)? {
        let full_name = tbl_str(e, "fullName").unwrap_or_default();
        let version = tbl_str(e, "Version").or_else(|| crate::utils::extract_version(&full_name, &dep_sn));
        if version.is_some_and(|v| version_satisfies_between(&v, desc)) {
            let wv = wv_of(e);
            if best.as_ref().is_none_or(|(bw, _)| wv > *bw) {
                best = Some((wv, full_name));
            }
        }
    }
    best.map(|b| b.1)
}
/// l_collect_resolvable_dep_fullNames
fn collect_resolvable_dep_full_names(dep_t: Option<&LTbl>, db_t: &LTbl) -> Vec<String> {
    let mut out = Vec::new();
    let Some(dep_t) = dep_t else { return out };
    let mut add = |dep: &LTbl| {
        if let Some(f) = dep_fixed_full_name(dep).or_else(|| dep_between_full_name(dep, db_t)) {
            out.push(f);
        }
    };
    if let Some(dep_a) = tget_tbl(dep_t, "depA") {
        for d in items(dep_a).into_iter().filter_map(LVal::as_tbl) {
            add(d);
        }
    }
    // depends_on_any: use a group only when it is a single choice.
    if let Some(doa_a) = tget_tbl(dep_t, "doaA") {
        for grp in items(doa_a).into_iter().filter_map(LVal::as_tbl) {
            if tbl_len(grp) == 1 {
                if let Some(d) = grp[&LKey::Int(1)].as_tbl() {
                    add(d);
                }
            }
        }
    }
    out
}
/// l_module_depends_on_fixed
fn module_depends_on_fixed(db_t: &LTbl, child: &str, parent: &str) -> bool {
    let Some(entry) = find_db_entry(child, db_t) else { return false };
    let Some(dep_t) = tget_tbl(entry, "depT") else { return false };
    collect_resolvable_dep_full_names(Some(dep_t), db_t).iter().any(|f| f == parent)
}
/// l_path_elems_compatible
fn path_elems_compatible(parent: &str, elem: &str, db_t: &LTbl) -> bool {
    parent == elem || module_depends_on_fixed(db_t, elem, parent)
}
/// l_path_prefix_match_compat
fn path_prefix_match_compat(entry: &[String], path: &[String], db_t: &LTbl) -> bool {
    entry.len() <= path.len() && entry.iter().enumerate().all(|(i, e)| path_elems_compatible(e, &path[i], db_t))
}
/// l_path_suffix_match_compat
fn path_suffix_match_compat(entry: &[String], path: &[String], db_t: &LTbl) -> bool {
    if entry.len() > path.len() {
        return false;
    }
    let off = path.len() - entry.len();
    entry.iter().enumerate().all(|(i, e)| path_elems_compatible(e, &path[off + i], db_t))
}
/// l_module_conflicts_with_path
fn module_conflicts_with_path(user_name: &str, path: &[String], db_t: &LTbl) -> bool {
    let user_sn = extract_sn(user_name);
    for p in path {
        if let Some(entry) = find_db_entry(p, db_t) {
            if let Some(dep_t) = tget_tbl(entry, "depT") {
                for dep_fn in collect_resolvable_dep_full_names(Some(dep_t), db_t) {
                    if extract_sn(&dep_fn) == user_sn && dep_fn != user_name {
                        return true;
                    }
                }
            }
        }
    }
    false
}
/// l_normalize_prereq_path: drop a trailing element that is the module itself.
fn normalize_prereq_path(path: Path, user_name: &str) -> Path {
    if path.is_empty() {
        return path;
    }
    if extract_sn(&path[path.len() - 1]) == extract_sn(user_name) && path.len() > 1 {
        return path[..path.len() - 1].to_vec();
    }
    path
}
/// l_find_db_entry_for_request
fn find_db_entry_for_request<'a>(user_name: &str, path: &[String], db_t: &'a LTbl) -> Option<&'a LTbl> {
    let sn = extract_sn(user_name);
    let mut best: Option<&LTbl> = None;
    let (mut best_len, mut best_wv) = (0usize, String::new());
    for e in module_data(db_t, &sn)? {
        let full_name = tbl_str(e, "fullName").unwrap_or_default();
        if user_name != sn && user_name != full_name {
            continue; // version-mismatched entry
        }
        let Some(parent_aa) = tget_tbl(e, "parentAA") else { continue };
        for p in items(parent_aa).into_iter().filter_map(to_path) {
            let p = normalize_prereq_path(p, &full_name);
            if path_prefix_match_compat(&p, path, db_t) || path_suffix_match_compat(&p, path, db_t) {
                let wv = wv_of(e);
                // Longest parent match wins; equal length prefers highest wV.
                if p.len() > best_len || (p.len() == best_len && wv > best_wv) {
                    best_len = p.len();
                    best_wv = wv;
                    best = Some(e);
                }
            }
        }
    }
    best
}
/// l_resolve_suffix_module
fn resolve_suffix_module(user_name: &str, path: &[String], db_t: &LTbl, pinned: &BTreeMap<String, String>) -> String {
    if !is_unversioned(user_name) {
        return user_name.into();
    }
    if let Some(p) = pinned.get(&extract_sn(user_name)) {
        return p.clone();
    }
    find_db_entry_for_request(user_name, path, db_t)
        .and_then(|e| tbl_str(e, "fullName"))
        .unwrap_or_else(|| user_name.into())
}
/// l_sn_in_request
fn sn_in_request(sn: &str, req: &ReqA) -> bool {
    req.iter().any(|(u, s)| s.clone().unwrap_or_else(|| extract_sn(u)) == sn)
}
/// l_path_satisfies_dep
fn path_satisfies_dep(path: &[String], dep_fn: &str, db_t: &LTbl) -> bool {
    path.iter().any(|p| p == dep_fn || module_depends_on_fixed(db_t, p, dep_fn))
}
/// l_prefer_toolchain_path
fn prefer_toolchain_path(a: &Path, b: &Path, db_t: &LTbl) -> Path {
    if b.len() > a.len() {
        return b.clone();
    }
    if a.len() > b.len() {
        return a.clone();
    }
    for i in 0..a.len() {
        if a[i] != b[i] {
            if module_depends_on_fixed(db_t, &a[i], &b[i]) {
                return a.clone();
            }
            return b.clone();
        }
    }
    a.clone()
}
/// l_collect_all_parentAA
fn collect_all_parent_aa(user_name: &str, db_t: &LTbl) -> Option<Vec<Path>> {
    let sn = extract_sn(user_name);
    let mut all: Vec<Path> = Vec::new();
    let mut seen = BTreeSet::new();
    for e in module_data(db_t, &sn)? {
        let m = tbl_str(e, "fullName").as_deref() == Some(user_name) || user_name == sn;
        let Some(parent_aa) = tget_tbl(e, "parentAA").filter(|_| m) else { continue };
        for p in items(parent_aa).into_iter().filter_map(to_path) {
            let p = normalize_prereq_path(p, user_name);
            if !p.is_empty() && seen.insert(p.join("|")) {
                all.push(p);
            }
        }
    }
    (!all.is_empty()).then_some(all)
}
/// l_paths_compatible: prefix or suffix (or toolchain merge at the diverge
/// point); returns the longer path.
fn paths_compatible(a: &Path, b: &Path, db_t: Option<&LTbl>) -> Option<Path> {
    let (shorter, longer) = if a.len() > b.len() { (b, a) } else { (a, b) };
    let mut prefix_ok = true;
    for i in 0..shorter.len() {
        if shorter[i] != longer[i] {
            if let Some(db_t) = db_t.filter(|_| i + 1 == shorter.len()) {
                if module_depends_on_fixed(db_t, &longer[i], &shorter[i]) {
                    return Some(longer.clone());
                }
                if module_depends_on_fixed(db_t, &shorter[i], &longer[i]) {
                    return Some(shorter.clone());
                }
            }
            prefix_ok = false;
            break;
        }
    }
    if prefix_ok || path_suffix_match(shorter, longer) {
        return Some(longer.clone());
    }
    None
}
/// l_find_common_paths
fn find_common_paths(failing: &[String], db_t: &LTbl) -> Vec<Path> {
    if failing.is_empty() {
        return Vec::new();
    }
    let Some(first_paths) = collect_all_parent_aa(&failing[0], db_t) else { return Vec::new() };
    if failing.len() == 1 {
        return first_paths;
    }
    let mut common: Vec<Path> = Vec::new();
    for cand in &first_paths {
        let mut candidate = cand.clone();
        let mut is_common = true;
        for other in &failing[1..] {
            let Some(other_paths) = collect_all_parent_aa(other, db_t) else {
                is_common = false;
                break;
            };
            let found = other_paths.iter().find_map(|o| paths_compatible(&candidate, o, Some(db_t)));
            match found {
                Some(c) => candidate = prefer_toolchain_path(&candidate, &c, db_t),
                None => {
                    is_common = false;
                    break;
                }
            }
        }
        if is_common && !common.contains(&candidate) {
            common.push(candidate);
        }
    }
    common
}

/// l_build_modules_for_path: user-requested modules to put after the path,
/// dropping ones that conflict with it (failing modules are always kept).
fn build_modules_for_path(path: &[String], failing: &BTreeSet<String>, db_t: &LTbl, req: &ReqA) -> Vec<String> {
    let path_sn: BTreeSet<String> = path.iter().map(|p| extract_sn(p)).collect();
    let mut out: Vec<String> = Vec::new();
    let mut seen_sn = path_sn.clone();
    let mut list_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut pinned: BTreeMap<String, String> = BTreeMap::new();

    let add_suffix = |full_name: &str, force_replace: bool, out: &mut Vec<String>, seen_sn: &mut BTreeSet<String>,
                      list_idx: &mut BTreeMap<String, usize>, pinned: &mut BTreeMap<String, String>| {
        let sn = extract_sn(full_name);
        if path_sn.contains(&sn) {
            return;
        }
        if seen_sn.contains(&sn) {
            if let Some(&idx) = list_idx.get(&sn) {
                if force_replace || (is_unversioned(&out[idx]) && !is_unversioned(full_name)) {
                    out[idx] = full_name.into();
                    pinned.insert(sn, full_name.into());
                }
            }
            return;
        }
        seen_sn.insert(sn.clone());
        out.push(full_name.into());
        list_idx.insert(sn.clone(), out.len() - 1);
        pinned.insert(sn, full_name.into());
    };

    // Pass 1a: decide include + keep dbEntry
    struct Item<'a> {
        user_name: String,
        db_entry: Option<&'a LTbl>,
        inject: Vec<String>,
        full_name: String,
    }
    let mut include_a: Vec<Item> = Vec::new();
    for (user_name, sn) in req {
        let sn = sn.clone().unwrap_or_else(|| extract_sn(user_name));
        let include = failing.contains(user_name)
            || (!path_sn.contains(&sn) && !module_conflicts_with_path(user_name, path, db_t));
        if include {
            include_a.push(Item {
                user_name: user_name.clone(),
                db_entry: find_db_entry_for_request(user_name, path, db_t),
                inject: Vec::new(),
                full_name: String::new(),
            });
        }
    }
    // Pass 1b: collect co-requested inject deps into pinned first
    for item in include_a.iter_mut() {
        if let Some(dep_t) = item.db_entry.and_then(|e| tget_tbl(e, "depT")) {
            for dep_fn in collect_resolvable_dep_full_names(Some(dep_t), db_t) {
                if !path_satisfies_dep(path, &dep_fn, db_t) && sn_in_request(&extract_sn(&dep_fn), req) {
                    pinned.insert(extract_sn(&dep_fn), dep_fn.clone());
                    item.inject.push(dep_fn);
                }
            }
        }
    }
    // Pass 1c: resolve fullNames with inject pins already known
    for item in include_a.iter_mut() {
        let sn = extract_sn(&item.user_name);
        // l_should_pin_suffix
        let pin = is_unversioned(&item.user_name) && (pinned.contains_key(&sn) || item.db_entry.is_some());
        item.full_name = if pin {
            resolve_suffix_module(&item.user_name, path, db_t, &pinned)
        } else if let Some(p) = pinned.get(&sn) {
            p.clone()
        } else {
            item.user_name.clone()
        };
    }
    // Pass 2: emit inject deps before each module (upgrade/replace as needed)
    for item in &include_a {
        for d in &item.inject {
            add_suffix(d, true, &mut out, &mut seen_sn, &mut list_idx, &mut pinned);
        }
        let mut full_name = item.full_name.clone();
        let sn = extract_sn(&full_name);
        if let Some(p) = pinned.get(&sn) {
            // Co-requested fixed dep wins over path-default resolution
            if is_unversioned(&full_name) || (*p != full_name && is_unversioned(&item.user_name)) {
                full_name = p.clone();
            }
        }
        if !path_sn.contains(&extract_sn(&full_name)) {
            add_suffix(&full_name, false, &mut out, &mut seen_sn, &mut list_idx, &mut pinned);
        }
    }
    out
}

/// l_collect_loaded_paths: parentAA of the active modules ((sn, fn) pairs).
fn collect_loaded_paths(active: &[(String, String)], db_t: &LTbl) -> Vec<Path> {
    use crate::tools::file_ops::path_regularize;
    let mut out: Vec<Path> = Vec::new();
    let mut seen = BTreeSet::new();
    for (sn, fn_) in active {
        let Some(md) = tget_tbl(db_t, sn) else { continue };
        let entry = md.get(&LKey::Str(fn_.clone())).and_then(LVal::as_tbl).or_else(|| {
            let norm = path_regularize(fn_, false);
            md.iter().find_map(|(k, v)| match k {
                LKey::Str(k) if path_regularize(k, false) == norm => v.as_tbl(),
                _ => None,
            })
        });
        let Some(parent_aa) = entry.and_then(|e| tget_tbl(e, "parentAA")) else { continue };
        for p in items(parent_aa).into_iter().filter_map(to_path) {
            if !p.is_empty() && seen.insert(p.join("|")) {
                out.push(p);
            }
        }
    }
    out
}

/// l_path_element_in_active_set
fn path_element_in_active_set(element: &str, active: &BTreeSet<String>) -> bool {
    use crate::tools::file_ops::path_regularize;
    if active.contains(element) {
        return true;
    }
    let el_norm = path_regularize(element, false);
    let el_sn = extract_sn(element);
    active.iter().any(|f| extract_sn(f) == el_sn && path_regularize(f, false) == el_norm)
}
/// l_path_second_element_requested
fn path_second_element_requested(path: &[String], req: &ReqA) -> bool {
    if path.len() < 2 {
        return false;
    }
    let sn2 = extract_sn(&path[1]);
    req.iter().any(|(_, s)| s.as_deref() == Some(sn2.as_str()))
}
/// l_block_stack_root_promo
fn block_stack_root_promo(path: &[String], loaded: &[Path], active: &BTreeSet<String>, req: &ReqA) -> bool {
    if loaded.is_empty() {
        return false;
    }
    if path_second_element_requested(path, req) {
        return true;
    }
    if !loaded.iter().any(|l| l.len() > 1) {
        return false;
    }
    loaded.iter().any(|lp| {
        lp.len() == 1 && extract_sn(&lp[0]) == extract_sn(&path[0]) && !path_element_in_active_set(&path[0], active)
    })
}
/// l_path_stack_root_swap_compatible
fn path_stack_root_swap_compatible(
    path: &[String],
    loaded_path: &[String],
    loaded: &[Path],
    active: &BTreeSet<String>,
    req: &ReqA,
) -> bool {
    use crate::tools::file_ops::path_regularize;
    if path.is_empty() || loaded_path.len() != 1 {
        return false;
    }
    if extract_sn(&path[0]) != extract_sn(&loaded_path[0]) || path[0] == loaded_path[0] {
        return false;
    }
    if path_regularize(&path[0], false) == path_regularize(&loaded_path[0], false) {
        return false;
    }
    !block_stack_root_promo(path, loaded, active, req)
}
/// l_is_deliberate_stack_version_swap
fn is_deliberate_stack_version_swap(path: &[String], active: &BTreeSet<String>) -> bool {
    if path.is_empty() {
        return false;
    }
    let first_sn = extract_sn(&path[0]);
    active.iter().any(|f| extract_sn(f) == first_sn && !path_element_in_active_set(&path[0], active))
}
/// l_path_compatible_with_loaded
fn path_compatible_with_loaded(path: &Path, loaded: &[Path]) -> bool {
    loaded.is_empty() || loaded.iter().any(|l| paths_compatible(path, l, None).is_some())
}
/// l_path_allowed_for_suggestion
fn path_allowed_for_suggestion(path: &Path, loaded: &[Path], active: &BTreeSet<String>, req: &ReqA) -> bool {
    if path_compatible_with_loaded(path, loaded) {
        return true;
    }
    if loaded.iter().any(|l| path_stack_root_swap_compatible(path, l, loaded, active, req)) {
        return true;
    }
    is_deliberate_stack_version_swap(path, active) && !block_stack_root_promo(path, loaded, active, req)
}
/// l_strip_active_from_path: None if nothing was stripped.
fn strip_active_from_path(path: &[String], active: &BTreeSet<String>) -> Option<Path> {
    let stripped: Path = path.iter().filter(|p| !path_element_in_active_set(p, active)).cloned().collect();
    (stripped.len() != path.len()).then_some(stripped)
}
/// l_path_swap_metrics -> (swapCount, earliestSwapDepth)
fn path_swap_metrics(path: &[String], active: &BTreeSet<String>) -> (usize, usize) {
    let mut count = 0;
    let mut earliest = usize::MAX;
    for (i, p) in path.iter().enumerate() {
        if !path_element_in_active_set(p, active) {
            let sn = extract_sn(p);
            if active.iter().any(|f| extract_sn(f) == sn) {
                count += 1;
                earliest = earliest.min(i + 1);
            }
        }
    }
    if count == 0 {
        (0, 0)
    } else {
        (count, earliest)
    }
}

struct Suggestion {
    cmd: String,
    tokens: usize,
    swap: u8,
    swap_count: usize,
    swap_depth: usize,
}

/// l_format_dependency_commands(kA, kB, dbT, loadedPathsAA, mt): the
/// "Or load any one of these options" text, or None. `active` is the set of
/// active fullNames, `req` the user's original request.
fn format_dependency_commands(
    k_b: &[String],
    db_t: &LTbl,
    loaded: &[Path],
    active: &BTreeSet<String>,
    req: &ReqA,
) -> Option<String> {
    if db_t.is_empty() {
        return None;
    }
    const MAX_COMMANDS: usize = 5;
    let mut sugg: Vec<Suggestion> = Vec::new();
    let mut seen_cmd = BTreeSet::new();
    let mut add = |sugg: &mut Vec<Suggestion>, cmd: String, swap_required: bool, path: &[String]| {
        if !seen_cmd.insert(cmd.clone()) {
            return;
        }
        let (swap_count, swap_depth) = path_swap_metrics(path, active);
        let tokens = cmd.split_ascii_whitespace().count();
        sugg.push(Suggestion { cmd, tokens, swap: swap_required as u8, swap_count, swap_depth });
    };

    let failing: BTreeSet<String> = k_b.iter().cloned().collect();
    let common = find_common_paths(k_b, db_t);

    if !common.is_empty() {
        for path in &common {
            if path.is_empty() || !path_allowed_for_suggestion(path, loaded, active, req) {
                continue;
            }
            let swap_required = path_swap_metrics(path, active).0 > 0;
            let mods = build_modules_for_path(path, &failing, db_t, req);
            let suffix = if mods.is_empty() { String::new() } else { format!(" {}", mods.join(" ")) };
            let explicit = format!("module load {}{suffix}", path.join(" "));
            add(&mut sugg, explicit.clone(), swap_required, path);
            if let Some(stripped) = strip_active_from_path(path, active).filter(|s| !s.is_empty()) {
                let minimal = format!("module load {}{suffix}", stripped.join(" "));
                if minimal != explicit {
                    add(&mut sugg, minimal, swap_required, &stripped);
                }
            }
        }
    } else {
        // Disjoint hierarchies: suggest only paths of the most-constrained
        // module(s), i.e. those with the fewest paths.
        let counts: Vec<Option<Vec<Path>>> = k_b.iter().map(|u| collect_all_parent_aa(u, db_t)).collect();
        let n_of = |c: &Option<Vec<Path>>| c.as_ref().map_or(0, Vec::len);
        let min_count = counts.iter().map(n_of).filter(|&n| n > 0).min().unwrap_or(usize::MAX);
        let candidates: Vec<&Path> = counts
            .iter()
            .filter(|c| n_of(c) == min_count)
            .flat_map(|c| c.as_ref().unwrap().iter())
            .filter(|p| !p.is_empty())
            .collect();
        let n_contributors = counts.iter().filter(|c| n_of(c) > 0 && n_of(c) == min_count).count();
        let filter_candidates = n_contributors > 1;
        let max_path_len = candidates.iter().map(|p| p.len()).max().unwrap_or(0);
        for cand in candidates {
            if cand.len() < max_path_len {
                continue;
            }
            let mut parent_a = Some(cand.clone());
            if filter_candidates {
                let mut upgraded = cand.clone();
                let mut works_for_all = true;
                for other in counts.iter().flatten() {
                    match other.iter().find_map(|o| paths_compatible(&upgraded, o, Some(db_t))) {
                        Some(c) => upgraded = prefer_toolchain_path(&upgraded, &c, db_t),
                        None => {
                            works_for_all = false;
                            break;
                        }
                    }
                }
                parent_a = works_for_all.then_some(upgraded);
            }
            if let Some(p) = parent_a.filter(|p| !p.is_empty() && path_compatible_with_loaded(p, loaded)) {
                let mods = build_modules_for_path(&p, &failing, db_t, req);
                add(&mut sugg, format!("module load {} {}", p.join(" "), mods.join(" ")), false, &p);
            }
        }
        if sugg.is_empty() && filter_candidates && n_contributors >= 2 {
            return Some("   These modules cannot be loaded together - they require incompatible toolchains.\n".into());
        }
    }

    if sugg.is_empty() && !loaded.is_empty() {
        return Some(
            "   The requested module(s) require a toolchain that is incompatible with the currently loaded environment.\n"
                .into(),
        );
    }
    if sugg.is_empty() {
        return None;
    }
    // Fewest modules first; swap-required last; among swaps prefer fewer
    // conflicts and deeper swaps.
    sugg.sort_by(|a, b| {
        a.swap
            .cmp(&b.swap)
            .then(a.tokens.cmp(&b.tokens))
            .then(a.swap_count.cmp(&b.swap_count))
            .then(b.swap_depth.cmp(&a.swap_depth))
            .then(a.cmd.cmp(&b.cmd))
    });
    let shown: Vec<String> = sugg.iter().take(MAX_COMMANDS).map(|s| format!("      {}", s.cmd)).collect();
    let mut result = format!("   Or load any one of these options:\n{}\n", shown.join("\n"));
    if sugg.len() > MAX_COMMANDS {
        result += &format!("      ... and {} more options\n", sugg.len() - MAX_COMMANDS);
    }
    Some(result)
}

/// (sn, fn, fullName) of the active modules.
fn active_entries(mt: &MT) -> Vec<(String, String, String)> {
    match mt.list("fullName", "active") {
        ListResult::Entries(e) => e.into_iter().map(|e| (e.sn, e.fn_, e.full_name)).collect(),
        ListResult::Names(a) => a.into_iter().map(|n| (String::new(), String::new(), n)).collect(),
    }
}

/// l_error_on_missing_loaded_modules(aa, bb)
fn error_on_missing_loaded_modules(aa: &[String], bb: &[String]) {
    if aa.is_empty() {
        return;
    }
    dbg::start(&["l_error_on_missing_loaded_modules(aa,bb)"]);
    // Clear s_missingModuleT so mcp:report below does not process it again.
    g(|g| g.missing_module_t.clear());

    // Lua runs `lua lmod.in.lua bash ... spider`; Rmod runs itself.
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "rmod".into());
    let mut cmd_a: Vec<String> = vec![
        exe,
        "lmod".into(),
        "bash".into(),
        if dbg::active() { "-D".into() } else { " ".into() },
        "--regexp --no_redirect --spider_timeout 2.0 spider".into(),
    ];
    let count = cmd_a.len();

    let (mut u_a, mut i_a, mut k_a, mut k_b) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if crate::utils::expert() {
        u_a = aa.to_vec();
    } else {
        let output_direction = if dbg::active() { "2> spider.log" } else { "2> /dev/null" };
        for (i, b) in bb.iter().enumerate() {
            if b.starts_with("__") {
                i_a.push(b.clone());
            } else {
                cmd_a.truncate(count);
                cmd_a.push(format!("'^{}$'", crate::tools::string_utils::escape(b)));
                cmd_a.push(output_direction.into());
                let (result, _) = crate::tools::capture::capture(&cmd_a.join(" "), None);
                dbg::print(&["result: ", &result, "\n"]);
                if result.contains("\nfalse") {
                    u_a.push(aa[i].clone());
                } else {
                    k_a.push(aa[i].clone());
                    k_b.push(b.clone());
                }
            }
        }
    }

    if !i_a.is_empty() {
        mcp().report(&msg_tbl(&[("msg", "e_Illegal_Load".into()), ("module_list", i_a.join(" ").into())]));
    }
    if !u_a.is_empty() {
        let n_req = g(|g| g.all_requested.len());
        let hint = if n_req > 1 { format!("\n{}\n", i18n_s("e_Failed_Load_multi_hint", &LTbl::new())) } else { String::new() };
        mcp().report(&msg_tbl(&[
            ("msg", "e_Failed_Load".into()),
            ("module_list", u_a.join(" ").into()),
            ("multi_load_hint", hint.into()),
        ]));
    }
    if !k_a.is_empty() {
        let mut cmd_text = None;
        let cache = crate::cache::Cache::singleton(crate::cache::CacheOpts { build_cache: true, quiet: true, ..Default::default() });
        if let Some(tbls) = crate::cache::Cache::build(&cache, false) {
            let db_t = tbls.db_t.borrow();
            if !db_t.is_empty() {
                let mt = frame_mt();
                let entries = active_entries(&mt.borrow());
                let sn_fn: Vec<(String, String)> = entries.iter().map(|e| (e.0.clone(), e.1.clone())).collect();
                let active: BTreeSet<String> = entries.into_iter().map(|e| e.2).collect();
                let loaded = collect_loaded_paths(&sn_fn, &db_t);
                let req = requested_snapshot();
                cmd_text = format_dependency_commands(&k_b, &db_t, &loaded, &active, &req);
            }
        }
        mcp().report(&msg_tbl(&[
            ("msg", "e_Failed_Load_2".into()),
            ("kA", k_a.join(", ").into()),
            ("kB", k_b.join(" ").into()),
            ("suggest_cmd", cmd_text.unwrap_or_default().into()),
        ]));
    }
    dbg::fini("l_error_on_missing_loaded_modules");
}

/// (userName, mname:sn()) of s_allRequestedT.
fn requested_snapshot() -> Vec<(String, Option<String>)> {
    let entries: Vec<(String, MRef)> = g(|g| g.all_requested.iter().map(|e| (e.user_name.clone(), e.mname.clone())).collect());
    entries.into_iter().map(|(u, m)| (u, m.borrow_mut().sn())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spider dbT for an EasyBuild-like hierarchy (Issue #805 cases).
    const DB_T: &str = r#"return {
  GCC = {
    ["/m/Core/GCC/12.3.0.lua"] = { fullName = "GCC/12.3.0", wV = "000000012.000000003.*zfinal",
      parentAA = { { "GCCcore/12.3.0" } },
      depT = { depA = { { sn = "GCCcore", version = { kind = "fixed", value = "12.3.0" } } } } },
  },
  GCCcore = {
    ["/m/Core/GCCcore/12.3.0.lua"] = { fullName = "GCCcore/12.3.0", wV = "a12" },
    ["/m/Core/GCCcore/13.2.0.lua"] = { fullName = "GCCcore/13.2.0", wV = "a13.2" },
    ["/m/Core/GCCcore/13.3.0.lua"] = { fullName = "GCCcore/13.3.0", wV = "a13.3" },
  },
  OpenMPI = {
    ["/m/Compiler/GCC/12.3.0/OpenMPI/4.1.5.lua"] = { fullName = "OpenMPI/4.1.5", wV = "a4",
      parentAA = { { "GCC/12.3.0" } } },
  },
  Python = {
    ["/m/Compiler/GCCcore/12.3.0/Python/3.11.3.lua"] = { fullName = "Python/3.11.3", wV = "b3.11",
      parentAA = { { "GCCcore/12.3.0" } } },
    ["/m/Compiler/GCCcore/13.2.0/Python/3.11.5.lua"] = { fullName = "Python/3.11.5", wV = "b3.115",
      parentAA = { { "GCCcore/13.2.0" } } },
    ["/m/Compiler/GCCcore/13.3.0/Python/3.12.3.lua"] = { fullName = "Python/3.12.3", wV = "b3.12",
      parentAA = { { "GCCcore/13.3.0" } } },
  },
  QGIS = {
    ["/m/MPI/GCC/12.3.0/OpenMPI/4.1.5/QGIS/3.28.1.lua"] = { fullName = "QGIS/3.28.1", wV = "c3",
      parentAA = { { "GCC/12.3.0", "OpenMPI/4.1.5" } } },
  },
  CubeWriter = {
    ["/m/Compiler/GCCcore/13.3.0/CubeWriter/4.8.2.lua"] = { fullName = "CubeWriter/4.8.2", wV = "d4",
      parentAA = { { "GCCcore/13.3.0" } } },
  },
  boost = {
    ["/m/Compiler/gcc/10/boost/1.75.lua"] = { fullName = "boost/1.75", wV = "e1", parentAA = { { "gcc/10" } } },
    ["/m/Compiler/intel/19/boost/1.75.lua"] = { fullName = "boost/1.75", wV = "e1", parentAA = { { "intel/19" } } },
    ["/m/Compiler/gcc/11/boost/1.80.lua"] = { fullName = "boost/1.80", wV = "e2", parentAA = { { "gcc/11" } } },
  },
}"#;

    fn db_t() -> LTbl {
        let lua = omnilua::Lua::new();
        let v: omnilua::Value = lua.load(DB_T).eval().unwrap();
        crate::lua::bridge::to_lval(&v).unwrap().as_tbl().unwrap().clone()
    }

    fn run(k_b: &[&str], req: &[(&str, Option<&str>)], loaded: &[&[&str]], active: &[&str]) -> Option<String> {
        let k_b: Vec<String> = k_b.iter().map(|s| s.to_string()).collect();
        let req: Vec<(String, Option<String>)> = req.iter().map(|(u, s)| (u.to_string(), s.map(String::from))).collect();
        let loaded: Vec<Path> = loaded.iter().map(|p| p.iter().map(|s| s.to_string()).collect()).collect();
        let active: BTreeSet<String> = active.iter().map(|s| s.to_string()).collect();
        format_dependency_commands(&k_b, &db_t(), &loaded, &active, &req)
    }

    // Expected texts are the output of l_format_dependency_commands from
    // src/MainControl.lua run under Lua 5.1 with the same data.
    #[test]
    fn suggestions_match_lua() {
        let opts = |a: &[&str]| {
            format!("   Or load any one of these options:\n{}\n", a.iter().map(|c| format!("      {c}")).collect::<Vec<_>>().join("\n"))
        };
        assert_eq!(
            run(&["Python", "QGIS"], &[("Python", None), ("QGIS", None)], &[], &[]),
            Some(opts(&["module load GCC/12.3.0 OpenMPI/4.1.5 Python/3.11.3 QGIS/3.28.1"]))
        );
        assert_eq!(
            run(&["CubeWriter", "QGIS"], &[("CubeWriter", None), ("QGIS", None)], &[], &[]).as_deref(),
            Some("   These modules cannot be loaded together - they require incompatible toolchains.\n")
        );
        assert_eq!(
            run(&["QGIS"], &[("QGIS", None)], &[&["GCCcore/12.3.0"]], &["GCC/12.3.0", "GCCcore/12.3.0"]).as_deref(),
            Some("   The requested module(s) require a toolchain that is incompatible with the currently loaded environment.\n")
        );
        assert_eq!(
            run(
                &["CubeWriter"],
                &[("GCC/12.3.0", Some("GCC")), ("OpenMPI/4.1.5", Some("OpenMPI")), ("CubeWriter", None), ("QGIS", Some("QGIS"))],
                &[&["GCCcore/12.3.0"], &["GCC/12.3.0"]],
                &["GCC/12.3.0", "OpenMPI/4.1.5", "GCCcore/12.3.0"],
            ),
            Some(opts(&["module load GCCcore/13.3.0 GCC/12.3.0 OpenMPI/4.1.5 CubeWriter/4.8.2 QGIS"]))
        );
        assert_eq!(
            run(&["boost/1.75", "Python"], &[("boost/1.75", None), ("Python", None)], &[], &[]),
            Some(opts(&["module load gcc/10 boost/1.75 Python", "module load intel/19 boost/1.75 Python"]))
        );
        assert_eq!(
            run(&["Python"], &[("Python", None)], &[], &[]),
            Some(opts(&[
                "module load GCCcore/12.3.0 Python/3.11.3",
                "module load GCCcore/13.2.0 Python/3.11.5",
                "module load GCCcore/13.3.0 Python/3.12.3",
            ]))
        );
        assert_eq!(
            run(&["Python"], &[("Python", None)], &[], &["GCCcore/13.2.0"]),
            Some(opts(&[
                "module load GCCcore/13.2.0 Python/3.11.5",
                "module load GCCcore/12.3.0 Python/3.11.3",
                "module load GCCcore/13.3.0 Python/3.12.3",
            ]))
        );
        assert_eq!(run(&["Python"], &[], &[], &[]).is_some(), true);
        assert_eq!(format_dependency_commands(&[], &LTbl::new(), &[], &BTreeSet::new(), &[]), None);
    }

    #[test]
    fn path_helpers() {
        assert_eq!(extract_sn("boost/1.75.0"), "boost");
        assert_eq!(extract_sn("gcc"), "gcc");
        let p = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Path>();
        assert_eq!(paths_compatible(&p(&["GCC"]), &p(&["release", "GCC"]), None), Some(p(&["release", "GCC"])));
        assert_eq!(paths_compatible(&p(&["a", "b"]), &p(&["a"]), None), Some(p(&["a", "b"])));
        assert_eq!(paths_compatible(&p(&["a"]), &p(&["b"]), None), None);
        assert_eq!(normalize_prereq_path(p(&["gcc/10", "boost/1"]), "boost"), p(&["gcc/10"]));
    }

    #[test]
    fn msg_forms() {
        assert!(is_tbl_msg(&msg_tbl(&[("msg", "e_X".into())])));
        let l = msg_list(&["a", "b"]);
        assert!(!is_tbl_msg(&l));
        assert_eq!(msg_parts(&l), vec!["a", "b"]);
        assert_eq!(create_stack_name("FOO"), "__LMOD_STACK_FOO");
    }
}
