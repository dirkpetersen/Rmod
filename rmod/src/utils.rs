//! Port of src/utils.lua (i18n parts are in tools/i18n.rs).

// ---- core helpers ported in phase 0 (owner: core) ----

/// Flush stdout and stderr, then exit (Lua `os.exit(code)`).
pub fn os_exit(code: i32) -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    std::process::exit(code)
}

/// `path2pathA(path, delim, clearDoubleSlash)`; `None` path gives `[]`.
pub fn path2path_a(path: Option<&str>, delim: &str, clear_double_slash: bool) -> Vec<String> {
    use crate::tools::lua_pattern::gsub;
    let Some(path) = path else { return Vec::new() };
    if path.is_empty() {
        return vec![String::new()];
    }
    // Keep "::" (an empty entry) but squeeze ":::" to "::".
    let path = gsub(path, &format!("{delim}{delim}+"), &format!("{delim}{delim}"));
    let mut path_a: Vec<String> = crate::tools::string_utils::split(&path, delim)
        .iter()
        .map(|v| {
            let p = crate::tools::file_ops::path_regularize(v, false);
            if clear_double_slash {
                gsub(&gsub(&p, "//+", "/"), "/$", "")
            } else {
                p
            }
        })
        .collect();
    let mut i = path_a.len();
    while i > 0 && (path_a[i - 1].is_empty() || path_a[i - 1] == " ") {
        i -= 1;
    }
    path_a.truncate((i + 1).min(path_a.len()));
    path_a
}

/// `quiet()`: LMOD_QUIET or LMOD_EXPERT is set.
pub fn quiet() -> bool {
    std::env::var_os("LMOD_QUIET").is_some() || std::env::var_os("LMOD_EXPERT").is_some()
}

/// `allow_dups(dupsIn)`: dupsIn when LMOD_DUPLICATE_PATHS is yes, else false.
pub fn allow_dups(dups_in: bool) -> bool {
    crate::tools::cosmic::yes("LMOD_DUPLICATE_PATHS") && dups_in
}

/// `prepend_order(n)` -> (is, ie, iskip), set by LMOD_PREPEND_BLOCK.
pub fn prepend_order(n: i64) -> (i64, i64, i64) {
    let block = crate::tools::cosmic::value("LMOD_PREPEND_BLOCK").unwrap_or_default();
    if matches!(block.as_str(), "no" | "reverse") {
        (1, n, 1)
    } else {
        (n, 1, -1)
    }
}

/// `tracing_msg{...}`: echo indented by frame stack depth through the Shell.
pub fn tracing_msg(msg_a: &[&str]) {
    let depth = crate::frame_stk::FrameStk::singleton().borrow().stack_depth();
    let msg = format!("{}{}\n", "  ".repeat((depth + 1).max(0) as usize), msg_a.concat());
    crate::shells::base_shell::shell().echo(&[&msg]);
}

/// `LmodErrorExit(msg)` of src/modfuncs.lua: print msg, store it base64 in
/// `__LMOD_LAST_ERROR`, report failure to the shell, exit 1.
pub fn lmod_error_exit(msg: Option<&str>) -> ! {
    use std::io::Write;
    use std::{cell::RefCell, rc::Rc};
    let shell = crate::shells::base_shell::shell();
    if let Some(msg) = msg {
        let b64_msg = crate::tools::base64::encode64(msg);
        if !quiet() {
            let _ = std::io::stderr().write_all(msg.as_bytes());
        }
        let n = last_error_var_name();
        let mut v = crate::var::Var::new(n, None, false, None);
        v.set(Some(&b64_msg));
        let var_t: crate::shells::base_shell::VarT = [(n.to_string(), Rc::new(RefCell::new(v)))].into_iter().collect();
        shell.expand(&var_t);
    }
    shell.report_failure();
    os_exit(1)
}

// ---- rest of src/utils.lua (owner: package that owns utils.rs) ----

use crate::lval::LTbl;
use crate::modfuncs::ArgT;
use std::collections::BTreeMap;

/// `buildMsg(width, argA)`: join args, wrapping to the terminal width.
pub fn build_msg(_width: usize, _arg_a: &[&str]) -> String {
    todo!("utils.lua:buildMsg")
}

/// `build_fullName(sn, version)`
pub fn build_full_name(sn: &str, version: Option<&str>) -> String {
    todo!("utils.lua:build_fullName {sn}{version:?}")
}

/// `build_MT_envT(vstr)`: base64 MT split into `_ModuleTableNNN_` vars and `_ModuleTable_Sz_`.
pub fn build_mt_env_t(_vstr: &str) -> BTreeMap<String, String> {
    todo!("utils.lua:build_MT_envT")
}

/// `findLuaProg()`: LmodError when no lua found.
pub fn find_lua_prog() -> String {
    todo!("utils.lua:findLuaProg")
}

/// `colorizePropA(style, mt, modT, mrc, propT, legendT, forbiddenT)`.
/// modT has fullName, origUserName, sn, fn; legendT gets prop key -> description.
pub fn colorize_prop_a(
    _style: &str,
    _mt: &crate::mt::MT,
    _mod_t: &LTbl,
    _mrc: &crate::mrc::MRC,
    _prop_t: Option<&LTbl>,
    _legend_t: &mut BTreeMap<String, String>,
    _forbidden_t: Option<&LTbl>,
) -> Vec<String> {
    todo!("utils.lua:colorizePropA")
}

/// `expert()`: LMOD_EXPERT is set (cached).
pub fn expert() -> bool {
    todo!("utils.lua:expert")
}

/// `extractFullName(mpath, file)`: strip mpath and `.lua`.
pub fn extract_full_name(mpath: &str, file: &str) -> String {
    todo!("utils.lua:extractFullName {mpath}{file}")
}

/// `extractVersion(fullName, sn)`: None when fullName == sn.
pub fn extract_version(full_name: &str, sn: &str) -> Option<String> {
    todo!("utils.lua:extractVersion {full_name}{sn}")
}

/// `stripHidePrefixFromFullName(fullName)`: drop one leading '.' per segment.
pub fn strip_hide_prefix_from_full_name(full_name: &str) -> String {
    todo!("utils.lua:stripHidePrefixFromFullName {full_name}")
}

/// `versionPrefixMatch(reqVersion, loadedVersion)`: "1" matches "1.0", not "10".
pub fn version_prefix_match(req_version: Option<&str>, loaded_version: Option<&str>) -> bool {
    todo!("utils.lua:versionPrefixMatch {req_version:?}{loaded_version:?}")
}

/// `findAdminFn()` -> (adminFn, "yes"/"no" readable).
pub fn find_admin_fn() -> (String, String) {
    todo!("utils.lua:findAdminFn")
}

/// `readAdmin()`: the global `adminA`, read once: (module pattern, message) pairs.
pub fn read_admin() -> Vec<(String, String)> {
    todo!("utils.lua:readAdmin")
}

/// `getMT()`: decoded `_ModuleTable*_` env vars, None when absent.
pub fn get_mt() -> Option<String> {
    todo!("utils.lua:getMT")
}

/// `getModuleRCT(remove_MRC_home)` -> [(file, "s"|"u")] in weight order.
pub fn get_module_rc_t(remove_mrc_home: bool) -> Vec<(String, String)> {
    todo!("utils.lua:getModuleRCT {remove_mrc_home}")
}

/// `isMarked(wV)`: the char after the last '/' is >= '^'.
pub fn is_marked(w_v: &str) -> bool {
    todo!("utils.lua:isMarked {w_v}")
}

/// `length(s)`: string length without ANSI color codes.
pub fn length(s: &str) -> usize {
    todo!("utils.lua:length {s}")
}

/// `paired2pathT(path)`: "a:1:b:2" -> {a=1, b=2}.
pub fn paired2path_t(path: Option<&str>) -> BTreeMap<String, i64> {
    todo!("utils.lua:paired2pathT {path:?}")
}

/// `regular_cmp(x, y)`: x.pV < y.pV.
pub fn regular_cmp(x_pv: &str, y_pv: &str) -> bool {
    todo!("utils.lua:regular_cmp {x_pv}{y_pv}")
}

/// `case_independent_cmp(x, y)` on pV.
pub fn case_independent_cmp(x_pv: &str, y_pv: &str) -> bool {
    todo!("utils.lua:case_independent_cmp {x_pv}{y_pv}")
}

/// `sanizatizeTbl(rplmntA, inT, outT)`: replace strings in keys and values,
/// drop keys starting with "__".
pub fn sanizatize_tbl(_rplmnt_a: &[(String, String)], _in_t: &LTbl, _out_t: &mut LTbl) {
    todo!("utils.lua:sanizatizeTbl")
}

/// `setenv_lmod_version()`: LMOD_VERSION*, ModuleTool, ModuleToolVersion.
pub fn setenv_lmod_version() {
    todo!("utils.lua:setenv_lmod_version")
}

/// `ShowCmdA(name, mA)`: `name(mA[1]:show(),...)\n`.
pub fn show_cmd_a(_name: &str, _m_a: &[crate::mname::MName]) -> String {
    todo!("utils.lua:ShowCmdA")
}

/// `s_indent(i)`: change show indent level by i.
pub fn s_indent(i: i64) {
    todo!("utils.lua:s_indent {i}")
}

/// `ShowCmdStr(name, argT)`: positional args quoted (booleans bare).
pub fn show_cmd_str(_name: &str, _arg_t: &ArgT) -> String {
    todo!("utils.lua:ShowCmdStr")
}

/// `ShowCmdTbl(name, argT)`: name .. serializeTbl{tight} of argT.
pub fn show_cmd_tbl(_name: &str, _arg_t: &ArgT) -> String {
    todo!("utils.lua:ShowCmdTbl")
}

/// `ShowHelpStr(...)`: `help([[...]],[[...]])`.
pub fn show_help_str(_arg_a: &[&str]) -> String {
    todo!("utils.lua:ShowHelpStr")
}

/// `decorateModule(name, resultT, forbiddenT)`: kind is
/// resultT.moduleKindT.kind, forbidden_state is forbiddenT.forbiddenState.
pub fn decorate_module(name: &str, kind: Option<&str>, forbidden_state: Option<&str>) -> String {
    todo!("utils.lua:decorateModule {name}{kind:?}{forbidden_state:?}")
}

/// `UUIDString(epoch)`: "YYYY_MM_DD_hh_mm_ss-<uuid>".
pub fn uuid_string(epoch: f64) -> String {
    todo!("utils.lua:UUIDString {epoch}")
}

/// `activateWarning()`
pub fn activate_warning() {
    todo!("utils.lua:activateWarning")
}

/// `deactivateWarning()`
pub fn deactivate_warning() {
    todo!("utils.lua:deactivateWarning")
}

/// `haveWarnings()`
pub fn have_warnings() -> bool {
    todo!("utils.lua:haveWarnings")
}

/// `setStatusFlag()`
pub fn set_status_flag() {
    todo!("utils.lua:setStatusFlag")
}

/// `getStatusFlag()`
pub fn get_status_flag() -> bool {
    todo!("utils.lua:getStatusFlag")
}

/// Global `runTCLprog(TCLprog, tcl_args)` -> (output, success); tclsh shell-out.
pub fn run_tcl_prog(tcl_prog: &str, tcl_args: &str) -> (String, bool) {
    todo!("utils.lua:l_runTCLprog {tcl_prog}{tcl_args}")
}

/// `usingFastTCLInterp()`: always "no" (no built-in tcl2lua in Rmod).
pub fn using_fast_tcl_interp() -> &'static str {
    "no"
}

/// Global `accept_fn(fn)`: false for non-.lua files when LMOD_ALLOW_TCL_MFILES=no.
pub fn accept_fn(fname: &str) -> bool {
    todo!("utils.lua:l_build_accept_function {fname}")
}

/// Global `epoch()`: seconds since 1970 with microseconds.
pub fn epoch() -> f64 {
    todo!("utils.lua:epoch")
}

/// `setSyntaxMode(state)`
pub fn set_syntax_mode(state: bool) {
    todo!("utils.lua:setSyntaxMode {state}")
}

/// `checkSyntaxMode()`
pub fn check_syntax_mode() -> bool {
    todo!("utils.lua:checkSyntaxMode")
}

/// Global `QuarantineT`: env var names from LMOD_QUARANTINE_VARS.
pub fn is_quarantined(name: &str) -> bool {
    todo!("utils.lua:QuarantineT {name}")
}

/// `save_set_env(name, value)`: setenv, remember the old value for reset_env.
pub fn save_set_env(name: &str, value: &str) {
    todo!("utils.lua:save_set_env {name}{value}")
}

/// `reset_env()`: undo all save_set_env calls.
pub fn reset_env() {
    todo!("utils.lua:reset_env")
}

/// `mergeEnvVars(...)`: join with ':', squeeze and trim colons.
pub fn merge_env_vars(arg_a: &[&str]) -> String {
    todo!("utils.lua:mergeEnvVars {arg_a:?}")
}

/// `initialize_lmod()`: version env vars, StandardPackage, site packages,
/// lmod_config.lua, i18n, cosmic-driven globals, colorize.
pub fn initialize_lmod() {
    todo!("utils.lua:initialize_lmod")
}

/// `dynamic_shell(shellNm)` -> (shell name, success).
pub fn dynamic_shell(shell_nm: &str) -> (String, bool) {
    todo!("utils.lua:dynamic_shell {shell_nm}")
}

/// `locatePkg(pkg)`: realpath of `<pkg>.lua` on the Lua package.path.
pub fn locate_pkg(pkg: &str) -> Option<String> {
    todo!("utils.lua:locatePkg {pkg}")
}

/// `wrap_kind(kind, name)`: "kind<name>".
pub fn wrap_kind(kind: &str, name: &str) -> String {
    format!("{kind}<{name}>")
}

/// `unwrap_kind(kind, name)`: inner name of "kind<name>".
pub fn unwrap_kind(kind: &str, name: &str) -> Option<String> {
    todo!("utils.lua:unwrap_kind {kind}{name}")
}

/// `lastErrorVarName()`
pub fn last_error_var_name() -> &'static str {
    "__LMOD_LAST_ERROR"
}
