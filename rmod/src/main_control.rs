//! Port of src/MainControl.lua.
//!
//! The base functions of MainControl.lua are free functions
//! `fn name(mc: &dyn MainControl, ...)`. The trait `MainControl` has one
//! method per action that a MC_<Mode>.lua table assigns; the default body is
//! the load meaning. Each mc/<mode>.rs overrides what its Lua file reassigns.
//! Module lists (mA) are `&[MRef]`: MName:buildA objects are mutated later
//! (sType override, ref counts) and kept in frames and s_allRequestedT.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use crate::lval::LTbl;
use crate::mc;
use crate::mname::MName;
use crate::modfuncs::ArgT;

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
#[allow(dead_code)]
#[derive(Default)]
struct McGlobals {
    /// s_adminT: fullName -> admin message.
    admin_t: BTreeMap<String, String>,
    /// s_loadT: userName -> (mname, stackDepth).
    load_t: BTreeMap<String, (MRef, usize)>,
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
    todo!("cosmic:value(\"MODULES_AUTO_HANDLING\") == \"yes\"")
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
        v.unwrap_or_else(|| todo!("MainControl.lua:popModule LmodError e_BrokenQ"))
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

// ---- base functions of MainControl.lua ----

/// MainControl.setenv.
pub fn setenv(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:setenv")
}
/// MainControl.setenv_env.
pub fn setenv_env(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:setenv_env")
}
/// MainControl.unsetenv.
pub fn unsetenv(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:unsetenv")
}
/// MainControl.pushenv.
pub fn pushenv(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:pushenv")
}
/// MainControl.popenv.
pub fn popenv(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:popenv")
}
/// MainControl.prepend_path.
pub fn prepend_path(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:prepend_path")
}
/// MainControl.append_path.
pub fn append_path(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:append_path")
}
/// MainControl.remove_path.
pub fn remove_path(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:remove_path")
}
/// MainControl.remove_path_first.
pub fn remove_path_first(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:remove_path_first")
}
/// MainControl.remove_path_last.
pub fn remove_path_last(_mc: &dyn MainControl, _a: &ArgT) {
    todo!("MainControl.lua:remove_path_last")
}
/// MainControl.set_alias.
pub fn set_alias(_mc: &dyn MainControl, _name: &str, _value: &str) {
    todo!("MainControl.lua:set_alias")
}
/// MainControl.unset_alias.
pub fn unset_alias(_mc: &dyn MainControl, _name: &str, _value: &str) {
    todo!("MainControl.lua:unset_alias")
}
/// MainControl.set_shell_function.
pub fn set_shell_function(_mc: &dyn MainControl, _name: &str, _bash_func: &str, _csh_func: &str) {
    todo!("MainControl.lua:set_shell_function")
}
/// MainControl.unset_shell_function.
pub fn unset_shell_function(_mc: &dyn MainControl, _name: &str, _bash_func: &str, _csh_func: &str) {
    todo!("MainControl.lua:unset_shell_function")
}
/// MainControl.execute.
pub fn execute(_mc: &dyn MainControl, _t: &ArgT) {
    todo!("MainControl.lua:execute")
}
/// MainControl.myShellName.
pub fn my_shell_name(_mc: &dyn MainControl) -> String {
    todo!("MainControl.lua:myShellName")
}
/// MainControl.myShellType.
pub fn my_shell_type(_mc: &dyn MainControl) -> String {
    todo!("MainControl.lua:myShellType")
}
/// MainControl.myFileName.
pub fn my_file_name(_mc: &dyn MainControl) -> Option<String> {
    todo!("MainControl.lua:myFileName")
}
/// MainControl.myModuleFullName.
pub fn my_module_full_name(_mc: &dyn MainControl) -> Option<String> {
    todo!("MainControl.lua:myModuleFullName")
}
/// MainControl.myModuleUsrName.
pub fn my_module_usr_name(_mc: &dyn MainControl) -> Option<String> {
    todo!("MainControl.lua:myModuleUsrName")
}
/// MainControl.myModuleUsrAndAliasName.
pub fn my_module_usr_and_alias_name(_mc: &dyn MainControl) -> (Option<String>, Option<String>) {
    todo!("MainControl.lua:myModuleUsrAndAliasName")
}
/// MainControl.myModuleFullNameAndAlias.
pub fn my_module_full_name_and_alias(_mc: &dyn MainControl) -> (Option<String>, Option<String>) {
    todo!("MainControl.lua:myModuleFullNameAndAlias")
}
/// MainControl.myModuleName.
pub fn my_module_name(_mc: &dyn MainControl) -> Option<String> {
    todo!("MainControl.lua:myModuleName")
}
/// MainControl.myModuleVersion.
pub fn my_module_version(_mc: &dyn MainControl) -> Option<String> {
    todo!("MainControl.lua:myModuleVersion")
}
/// MainControl.msg_raw.
pub fn msg_raw(_mc: &dyn MainControl, _msg: &LTbl) {
    todo!("MainControl.lua:msg_raw")
}
/// MainControl.message.
pub fn message(_mc: &dyn MainControl, _msg: &LTbl) {
    todo!("MainControl.lua:message")
}
/// MainControl.warning.
pub fn warning(_mc: &dyn MainControl, _msg: &LTbl) {
    todo!("MainControl.lua:warning")
}
/// MainControl.error.
pub fn error(_mc: &dyn MainControl, _msg: &LTbl) {
    todo!("MainControl.lua:error")
}
/// MainControl.quiet.
pub fn quiet(_mc: &dyn MainControl) {
    todo!("MainControl.lua:quiet")
}
/// MainControl.mustLoad.
pub fn must_load(_mc: &dyn MainControl) {
    todo!("MainControl.lua:mustLoad")
}
/// MainControl.registerDependencyCk.
pub fn register_dependency_ck(_mc: &dyn MainControl) {
    todo!("MainControl.lua:registerDependencyCk")
}
/// MainControl.performDependencyCk.
pub fn perform_dependency_ck(_mc: &dyn MainControl) {
    todo!("MainControl.lua:performDependencyCk")
}
/// MainControl.dependencyCk.
pub fn dependency_ck(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:dependencyCk")
}
/// MainControl.dependencyCk_any.
pub fn dependency_ck_any(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:dependencyCk_any")
}
/// MainControl.addMissingDepModule.
pub fn add_missing_dep_module(_mc: &dyn MainControl, _user_name: &str, _name: &str) {
    todo!("MainControl.lua:addMissingDepModule")
}
/// MainControl.reportMissingDepModules.
pub fn report_missing_dep_modules(_mc: &dyn MainControl) {
    todo!("MainControl.lua:reportMissingDepModules")
}
/// MainControl.depends_on.
pub fn depends_on(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:depends_on")
}
/// MainControl.depends_on_any.
pub fn depends_on_any(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:depends_on_any")
}
/// MainControl.forgo.
pub fn forgo(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:forgo")
}
/// MainControl.forgo_any.
pub fn forgo_any(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:forgo_any")
}
/// MainControl.setOriginalUserRequest.
pub fn set_original_user_request(_mc: &dyn MainControl, _m_a: &[MRef]) {
    todo!("MainControl.lua:setOriginalUserRequest")
}
/// MainControl.load_usr.
pub fn load_usr(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:load_usr")
}
/// MainControl.load.
pub fn load(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:load")
}
/// MainControl.load_any.
pub fn load_any(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:load_any")
}
/// MainControl.mgrload.
pub fn mgrload(_mc: &dyn MainControl, _required: bool, _active: &LTbl) -> Vec<bool> {
    todo!("MainControl.lua:mgrload")
}
/// MainControl.mgr_unload.
pub fn mgr_unload(_mc: &dyn MainControl, _required: bool, _active: &LTbl) -> Vec<bool> {
    todo!("MainControl.lua:mgr_unload")
}
/// MainControl.try_load.
pub fn try_load(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:try_load")
}
/// MainControl.unload.
pub fn unload(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:unload")
}
/// MainControl.build_unload (None never: returns build("unload")).
pub fn build_unload(_mc: &dyn MainControl) -> Option<Rc<dyn MainControl>> {
    todo!("MainControl.lua:build_unload")
}
/// MainControl.do_not_build_unload (None = keep self as mcp).
pub fn do_not_build_unload(_mc: &dyn MainControl) -> Option<Rc<dyn MainControl>> {
    todo!("MainControl.lua:do_not_build_unload")
}
/// MainControl.unload_usr.
pub fn unload_usr(_mc: &dyn MainControl, _m_a: &[MRef], _force: bool) -> Vec<bool> {
    todo!("MainControl.lua:unload_usr")
}
/// MainControl.fake_load.
pub fn fake_load(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:fake_load")
}
/// MainControl.fake_depends_on.
pub fn fake_depends_on(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:fake_depends_on")
}
/// MainControl.fake_depends_on_any.
pub fn fake_depends_on_any(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:fake_depends_on_any")
}
/// MainControl.conflict.
pub fn conflict(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:conflict")
}
/// MainControl.removeConflict.
pub fn remove_conflict(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:removeConflict")
}
/// MainControl.prereq.
pub fn prereq(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:prereq")
}
/// MainControl.prereq_any.
pub fn prereq_any(_mc: &dyn MainControl, _m_a: &[MRef]) -> Vec<bool> {
    todo!("MainControl.lua:prereq_any")
}
/// MainControl.family.
pub fn family(_mc: &dyn MainControl, _name: &str) {
    todo!("MainControl.lua:family")
}
/// MainControl.unset_family.
pub fn unset_family(_mc: &dyn MainControl, _name: &str) {
    todo!("MainControl.lua:unset_family")
}
/// MainControl.registerAdminMsg.
pub fn register_admin_msg(_mc: &dyn MainControl, _m_a: &[MRef]) {
    todo!("MainControl.lua:registerAdminMsg")
}
/// MainControl.loaded_modules.
pub fn loaded_modules(_mc: &dyn MainControl) -> Vec<String> {
    todo!("MainControl.lua:loaded_modules")
}
/// MainControl.add_property.
pub fn add_property(_mc: &dyn MainControl, _name: &str, _value: &str) {
    todo!("MainControl.lua:add_property")
}
/// MainControl.remove_property.
pub fn remove_property(_mc: &dyn MainControl, _name: &str, _value: &str) {
    todo!("MainControl.lua:remove_property")
}
/// MainControl.purge.
pub fn purge(_mc: &dyn MainControl, _force: bool) {
    todo!("MainControl.lua:purge")
}
/// MainControl.is_spider.
pub fn is_spider(_mc: &dyn MainControl) -> bool {
    todo!("MainControl.lua:is_spider")
}
/// MainControl.inherit.
pub fn inherit(_mc: &dyn MainControl) {
    todo!("MainControl.lua:inherit")
}
/// MainControl.source_sh.
pub fn source_sh(_mc: &dyn MainControl, _shell_name: &str, _script: &str) {
    todo!("MainControl.lua:source_sh")
}
/// MainControl.un_source_sh.
pub fn un_source_sh(_mc: &dyn MainControl, _shell_name: &str, _script: &str) {
    todo!("MainControl.lua:un_source_sh")
}
/// MainControl.complete.
pub fn complete(_mc: &dyn MainControl, _shell_name: &str, _name: &str, _args: &str) {
    todo!("MainControl.lua:complete")
}
/// MainControl.uncomplete.
pub fn uncomplete(_mc: &dyn MainControl, _shell_name: &str, _name: &str, _args: &str) {
    todo!("MainControl.lua:uncomplete")
}
/// MainControl.export_shell_function.
pub fn export_shell_function(_mc: &dyn MainControl, _func_name: &str) {
    todo!("MainControl.lua:export_shell_function")
}
/// MainControl.unexport_shell_function.
pub fn unexport_shell_function(_mc: &dyn MainControl, _func_name: &str) {
    todo!("MainControl.lua:unexport_shell_function")
}
/// MainControl.color_banner.
pub fn color_banner(_mc: &dyn MainControl, _color: Option<&str>) {
    todo!("MainControl.lua:color_banner")
}
/// MainControl.LmodBreak (unwinds with the LmodBreak error).
pub fn lmod_break(_mc: &dyn MainControl, _msg: Option<&str>) {
    todo!("MainControl.lua:LmodBreak")
}
/// MainControl.userInGroups.
pub fn user_in_groups(_mc: &dyn MainControl, _groups: &[String]) -> bool {
    todo!("MainControl.lua:userInGroups")
}
/// MainControl.add_missing_module.
pub fn add_missing_module(_mc: &dyn MainControl, _user_name: &str, _sn: Option<&str>, _show_name: &str) {
    todo!("MainControl.lua:add_missing_module")
}
/// MainControl.remove_missing_module.
pub fn remove_missing_module(_mc: &dyn MainControl, _user_name: &str, _sn: Option<&str>, _show_name: &str) {
    todo!("MainControl.lua:remove_missing_module")
}
/// MainControl.haveDynamicMPATH (empty outside spider mode).
pub fn have_dynamic_mpath(_mc: &dyn MainControl) {
    todo!("MainControl.lua:haveDynamicMPATH")
}

// ---- module-level functions (no self) ----

/// mAList(mA): comma-joined userNames (global in Lua).
pub fn m_a_list(_m_a: &[MRef]) -> String {
    todo!("MainControl.lua:mAList")
}
/// MainControl.familyStackPush(oldName, sn).
pub fn family_stack_push(_old_name: &str, _sn: &str) {
    todo!("MainControl.lua:familyStackPush")
}
/// MainControl.familyStackTop() -> (old, new).
pub fn family_stack_top() -> (Option<FamilyEntry>, Option<FamilyEntry>) {
    todo!("MainControl.lua:familyStackTop")
}
/// MainControl.familyStackPop() -> (old, new).
pub fn family_stack_pop() -> (Option<FamilyEntry>, Option<FamilyEntry>) {
    todo!("MainControl.lua:familyStackPop")
}
/// MainControl.processFamilyStack(fullName).
pub fn process_family_stack(_full_name: &str) -> bool {
    todo!("MainControl.lua:processFamilyStack")
}
/// MainControl.familyStackEmpty().
pub fn family_stack_empty() -> bool {
    GLOBALS.with(|g| g.borrow().module_stk.is_empty())
}
/// MainControl.reportAdminMsgs().
pub fn report_admin_msgs() {
    todo!("MainControl.lua:reportAdminMsgs")
}
/// purgeFlg() (global in Lua).
pub fn purge_flg() -> bool {
    GLOBALS.with(|g| g.borrow().purge_flg)
}
