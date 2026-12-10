//! Port of src/myGlobals.lua: cosmic defaults and global constants.
//! `@...@` values are configure-time substitutions: an install reads them
//! from its configured copy of myGlobals.lua (`sed_values`); in the source
//! tree every sedV is "@" and the default wins.

use crate::lval::{array, LVal};
use crate::tools::cosmic::{self, Init};
use crate::tools::file_ops::{path_join, path_regularize};
use crate::tools::lua_pattern::gmatch;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const MODULE_PATH: &str = "MODULEPATH";
pub const LMOD_CACHE_VERSION: i64 = 5;
pub const LMOD_COLUMN_TABLE_WIDTH: usize = 80;
/// `LuaV` in Lmod: the Lua version of the interpreter (omnilua is 5.4).
pub const LUA_V: &str = "5.4";

/// Repo/install root: `$RMOD_ROOT`, else the install tree of the running
/// binary (`<root>/libexec/rmod`, found by `<exe_dir>/../messageDir`), else
/// the repo this binary was built in.
pub fn project_dir() -> PathBuf {
    if let Some(r) = std::env::var_os("RMOD_ROOT") {
        return PathBuf::from(r);
    }
    install_exe_dir().map(|d| d.join("..")).unwrap_or_else(build_tree)
}

/// The source tree this binary was built in. Used only when it is still a
/// source tree owned by us or root, so a copied binary cannot run another
/// user's SitePackage.lua found at the build path.
fn build_tree() -> PathBuf {
    let d = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
    if is_own_source_tree(&d) {
        return d;
    }
    eprintln!("rmod: cannot find the Lmod install tree (no <exe dir>/../messageDir) or the source tree {}; set RMOD_ROOT", d.display());
    crate::utils::os_exit(1)
}

/// `cmdDir()`: the directory of the Lmod programs (`<root>/src`, or the
/// binary's own dir in an install). The install wrappers set `RMOD_CMD_DIR`
/// to their own dir (Lua: dirname of arg[0]).
pub fn cmd_dir() -> String {
    if let Ok(d) = crate::tools::bytes::var("RMOD_CMD_DIR") {
        return d;
    }
    let d = match (std::env::var_os("RMOD_ROOT"), install_exe_dir()) {
        (None, Some(d)) => d,
        _ => project_dir().join("src"),
    };
    path_regularize(&d.to_string_lossy(), true)
}

fn is_own_source_tree(d: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let ours = |p: &std::path::Path| std::fs::metadata(p).is_ok_and(|m| m.uid() == 0 || m.uid() == crate::tools::ctime::uid());
    ours(d) && ours(&d.join("src/lmod.in.lua")) && d.join("rmod/Cargo.toml").is_file()
}

/// True when running from an install tree (not the source tree / rt tests).
pub fn installed() -> bool {
    std::env::var_os("RMOD_ROOT").is_none() && install_exe_dir().is_some()
}

/// Dir of the running binary (symlinks resolved) when it sits in an install tree.
fn install_exe_dir() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_path_buf();
    d.join("../messageDir").is_dir().then_some(d)
}

/// Configure-time `sedV` values by cosmic name. The install puts a copy of
/// src/myGlobals.lua with the `@...@` placeholders replaced in cmdDir
/// (Makefile.in `libexec` target); in the source tree they stay `@...@`.
fn sed_values() -> &'static BTreeMap<String, String> {
    static M: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    M.get_or_init(|| {
        let whole = std::fs::read_to_string(crate::tools::bytes::path(path_join(&[&cmd_dir(), "myGlobals.lua"]))).unwrap_or_default();
        gmatch(&whole, r#"name%s*=%s*"([%w_]+)"%s*,[^}]-sedV%s*=%s*"([^"]*)""#).into_iter().map(|c| (c[0].as_str(), c[1].as_str())).collect()
    })
}

/// `cosmic:init(t)` with the configured sedV of `t.name`, if any.
fn with_sed(mut t: Init<'_>) -> Init<'_> {
    if t.sed_v.is_none() {
        t.sed_v = sed_values().get(t.name).map(String::as_str);
    }
    t
}

fn getenv(n: &str) -> Option<String> {
    crate::tools::bytes::var(n).ok()
}

fn s(v: &str) -> Option<Option<LVal>> {
    Some(Some(LVal::Str(v.into())))
}

fn yn(name: &'static str, dflt: &'static str) -> Init<'static> {
    Init { name, yn: Some(dflt), ..Default::default() }
}

fn dflt(name: &'static str, d: Option<&str>) -> Init<'static> {
    Init { name, default: Some(d.map(|v| LVal::Str(v.into()))), ..Default::default() }
}

/// Like Lua `name = env or computed`; `assign_v = nil` when both are absent.
fn opt(v: Option<String>) -> Option<Option<LVal>> {
    v.map(|v| Some(LVal::Str(v)))
}

/// `findInPath(exe)`: first executable on PATH.
fn find_in_path(exe: &str) -> Option<String> {
    let path = getenv("PATH")?;
    path.split(':').filter(|d| !d.is_empty()).map(|d| format!("{d}/{exe}")).find(|p| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(crate::tools::bytes::path(p)).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

/// Run all `cosmic:init{...}` of myGlobals.lua, in the same order.
/// Safe to call more than once (later calls re-read the env).
pub fn init_cosmic() {
    // myGlobals.lua: setenv_posix("LC_ALL","C",true); also makes tclsh pass non-UTF-8 bytes through.
    std::env::set_var("LC_ALL", "C");
    let mpath_init = getenv("LMOD_MODULEPATH_INIT").or_else(|| {
        let g = "/etc/lmod/.modulespath";
        Some(if std::path::Path::new(g).exists() { g.into() } else { "@PKG@/init/.modulespath".into() })
    });
    let rcfiles = getenv("LMOD_RC");
    let name_autoswap = getenv("LMOD_DISABLE_NAME_AUTOSWAP").or_else(|| getenv("LMOD_DISABLE_SAME_NAME_AUTOSWAP"));
    let default_modules = getenv("LMOD_SYSTEM_DEFAULT_MODULES");
    let pkg_root = getenv("LMOD_ROOT").unwrap_or_else(|| path_join(&[&cmd_dir(), "../.."]));
    let etc_dir = path_join(&[&pkg_root, "etc"]);
    let mut rc_dflt = path_join(&[&etc_dir, "rc.lua"]);
    if !std::path::Path::new(&rc_dflt).is_file() {
        rc_dflt = path_join(&[&etc_dir, "rc"]);
    }
    let rc = getenv("LMOD_MODULERC").or_else(|| getenv("LMOD_MODULERCFILE")).or_else(|| getenv("MODULERCFILE"));
    let show_hidden = getenv("LMOD_SHOW_HIDDEN");
    let nag = getenv("LMOD_ADMIN_FILE");
    let style = getenv("LMOD_AVAIL_STYLE");
    let ld_lib_path = getenv("LD_LIBRARY_PATH").filter(|v| !v.is_empty());
    let ld_preload = getenv("LD_PRELOAD").filter(|v| !v.is_empty());

    let num = |env: &str, d: i64| -> (Option<String>, Option<Option<LVal>>, Option<Option<LVal>>) {
        let e = getenv(env);
        let assign = e.as_deref().and_then(|v| v.trim().parse::<f64>().ok()).map(|n| Some(LVal::Num(n)));
        (e, assign, Some(Some(LVal::Int(d))))
    };

    let mut inits: Vec<Init> = vec![
        Init { name: "LMOD_BRANCH", default: s("main"), assign_v: s(crate::version::branch()), ..Default::default() },
        dflt("LMOD_SITEPACKAGE_PREPEND", None),
        Init { name: "LMOD_MODULEPATH_INIT", default: s("@PKG@/init/.modulespath"), assign_v: opt(mpath_init), ..Default::default() },
        Init { name: "SITE_CONTROLLED_PREFIX", no_env: true, ..dflt("SITE_CONTROLLED_PREFIX", Some("no")) },
        dflt("LMOD_USE_DOT_CONFIG_ONLY", Some("no")),
        yn("LMOD_TRACING", "no"),
        yn("LMOD_DYNAMIC_SPIDER_CACHE", "yes"),
        yn("LMOD_CASE_INDEPENDENT_SORTING", "no"),
        yn("LMOD_KSH_SUPPORT", "no"),
        yn("LMOD_REDIRECT", "no"),
        Init { name: "LMOD_DOWNSTREAM_CONFLICTS", default: s("no"), assign_v: s("no"), ..Default::default() },
        Init { name: "LMOD_RC", default: s(""), env_v: rcfiles.clone(), assign_v: opt(rcfiles), ..Default::default() },
        yn("LMOD_FAST_TCL_INTERP", "yes"),
        Init { name: "LMOD_USING_FAST_TCL_INTERP", yn: Some("yes"), default: s("yes"), ..Default::default() },
        dflt("LMOD_SITEPACKAGE_LOCATION", Some("<srctree>")),
        dflt("LMOD_CONFIG_LOCATION", Some("no")),
        dflt("LMOD_SITE_NAME", None),
        dflt("LMOD_CONFIG_DIR", Some("/etc/lmod")),
        dflt("LMOD_TERSE_DECORATIONS", Some("yes")),
    ];
    // cosmic:assign("LMOD_PACKAGE_PATH", ...) comes between these inits.
    let rest_a: Vec<Init> = vec![
        dflt("LMOD_SYSHOST", None),
        dflt("LMOD_SYSTEM_NAME", None),
        yn("LMOD_TMOD_FIND_FIRST", "no"),
        Init { name: "LMOD_DISABLE_NAME_AUTOSWAP", yn: Some("no"), env_v: name_autoswap.clone(), assign_v: opt(name_autoswap), ..Default::default() },
        yn("LMOD_PIN_VERSIONS", "no"),
        yn("LMOD_AUTO_SWAP", "yes"),
        yn("LMOD_AVAIL_EXTENSIONS", "yes"),
        yn("LMOD_EXACT_MATCH", "no"),
        yn("LMOD_EXPORT_MODULE", "yes"),
        yn("LMOD_MPATH_AVAIL", "no"),
        yn("LMOD_ALLOW_TCL_MFILES", "yes"),
        yn("LMOD_TMOD_PATH_RULE", "no"),
        yn("LMOD_DUPLICATE_PATHS", "no"),
        yn("LMOD_IGNORE_CACHE", "no"),
        yn("LMOD_CACHED_LOADS", "no"),
        dflt("LMOD_PAGER", Some("less")),
        dflt("LMOD_PAGER_OPTS", Some("-XqMREF")),
        Init {
            name: "LMOD_SYSTEM_DEFAULT_MODULES",
            env_v: default_modules.clone(),
            assign_v: s(&default_modules.unwrap_or_default()),
            default: s("__unknown__"),
            ..Default::default()
        },
        Init { name: "LMOD_MODULERC", default: s(&rc_dflt), env_v: rc.clone(), assign_v: opt(rc), kind: Some("file"), ..Default::default() },
        yn("LMOD_EXTENDED_DEFAULT", "yes"),
        yn("LMOD_DOT_HIDDEN_LOAD_ALIAS", "no"),
        Init { name: "LMOD_SHOW_HIDDEN", default: s("no"), env_v: show_hidden.clone(), assign_v: opt(show_hidden), ..Default::default() },
        Init {
            name: "LMOD_ADMIN_FILE",
            default: s(&path_join(&[&etc_dir, "admin.list"])),
            env_v: nag.clone(),
            assign_v: opt(nag),
            ..Default::default()
        },
        Init { name: "LMOD_AVAIL_STYLE", default: s("<system>"), env_v: style.clone(), assign_v: opt(style), ..Default::default() },
        Init { name: "LFS_VERSION", default: s("1.6.3"), kind: Some("D"), assign_v: s("1.8.0"), ..Default::default() },
        Init { name: "LMOD_COLORIZE", lower: true, ..dflt("LMOD_COLORIZE", Some("yes")) },
        dflt("LMOD_TCLSH", Some("tclsh")),
        Init {
            name: "LMOD_LD_LIBRARY_PATH",
            default: Some(None),
            env_v: ld_lib_path.clone(),
            assign_v: Some(ld_lib_path.map(LVal::Str)),
            ..Default::default()
        },
        Init {
            name: "LMOD_LD_PRELOAD",
            default: Some(None),
            env_v: ld_preload.clone(),
            assign_v: ld_preload.map(|v| Some(LVal::Str(v))),
            ..Default::default()
        },
        dflt("LMOD_SITE_MSG_FILE", None),
        dflt("LMOD_OVERRIDE_LANG", None),
    ];
    inits.extend(rest_a);
    cosmic::with(|c| {
        let mut it = inits.into_iter();
        for t in it.by_ref().take(19) {
            c.init(with_sed(t));
        }
        c.assign("LMOD_PACKAGE_PATH", Some(LVal::Str(getenv("LMOD_PACKAGE_PATH").unwrap_or_default())));
        for t in it {
            c.init(with_sed(t));
        }
    });

    let lang_env = getenv("LMOD_LANG").or_else(|| getenv("LANG")).map(|l| l.split('_').next().unwrap_or("").to_string());
    let lang = cosmic::value("LMOD_OVERRIDE_LANG").or(lang_env.clone());
    let (nfd_env, nfd, nfd_d) = num("LMOD_NEARLY_FORBIDDEN_DAYS", 14);
    let (anc_env, anc, anc_d) = num("LMOD_ANCIENT_TIME", 86400);
    let (st_env, st, st_d) = num("LMOD_SHORT_TIME", 2);
    let (th_env, th, th_d) = num("LMOD_THRESHOLD", 1);
    let hashsum = ["gsha1sum", "sha1sum", "shasum", "md5sum", "md5"].iter().find_map(|e| find_in_path(e));

    let pattern_a = LVal::Tbl(array(["%.version[-._].*".into(), "%.modulerc[-._].*".into()]));
    let ignore_env = getenv("LMOD_FILE_IGNORE_PATTERNS");
    let ignore_v = ignore_env.as_deref().map(eval_lua_value);

    let inits2: Vec<Init> = vec![
        Init { name: "LMOD_LANG", default: s("en"), env_v: lang_env, assign_v: opt(lang), ..Default::default() },
        yn("LMOD_SETTARG_FULL_SUPPORT", "no"),
        Init { name: "LMOD_NEARLY_FORBIDDEN_DAYS", is_num: true, default: nfd_d, env_v: nfd_env, assign_v: nfd, ..Default::default() },
        Init { name: "LMOD_ANCIENT_TIME", is_num: true, default: anc_d, env_v: anc_env, assign_v: anc, ..Default::default() },
        Init { name: "LMOD_SHORT_TIME", is_num: true, default: st_d, env_v: st_env, assign_v: st, ..Default::default() },
        Init { name: "LMOD_THRESHOLD", is_num: true, default: th_d, env_v: th_env, assign_v: th, ..Default::default() },
        yn("LMOD_ALLOW_ROOT_USE", "yes"),
        yn("LMOD_HAVE_LUA_TERM", "no"),
        dflt("MODULEPATH_ROOT", Some("")),
        Init { name: "LMOD_HASHSUM_PATH", default: Some(hashsum.map(LVal::Str)), ..Default::default() },
        dflt("MODULES_AUTO_HANDLING", Some("no")),
        dflt("PATH_TO_LUA", Some("lua")),
        Init { name: "LMOD_PREPEND_BLOCK", lower: true, ..dflt("LMOD_PREPEND_BLOCK", Some("normal")) },
        Init { name: "LMOD_MAXDEPTH", is_num: true, ..dflt("LMOD_MAXDEPTH", Some("")) },
        yn("LMOD_HIDDEN_ITALIC", "no"),
        Init {
            name: "LMOD_FILE_IGNORE_PATTERNS",
            assign_v: Some(Some(pattern_a.clone())),
            env_v: None,
            default: Some(Some(pattern_a)),
            ..Default::default()
        },
    ];
    cosmic::with(|c| {
        for t in inits2 {
            c.init(with_sed(t));
        }
        // envV for LMOD_FILE_IGNORE_PATTERNS is a Lua table, not a string.
        if let Some(Some(v)) = ignore_v {
            let e = c.entry("LMOD_FILE_IGNORE_PATTERNS").cloned().unwrap();
            c.set_entry("LMOD_FILE_IGNORE_PATTERNS", crate::tools::cosmic::Entry { value: Some(v), kind: "E".into(), ..e });
        }
    });
}

/// `load("X = " .. env)`: evaluate a Lua expression from an env var.
fn eval_lua_value(src: &str) -> Option<LVal> {
    let lua = crate::lua::host::new_lua();
    match lua.load(format!("return {src}")).eval::<omnilua::Value>() {
        Ok(v) => crate::lua::bridge::to_lval(&v),
        Err(e) => {
            eprintln!("{e}");
            crate::utils::os_exit(1)
        }
    }
}

/// `usrCacheDir`: `$HOME/.cache/lmod`.
pub fn usr_cache_dir() -> String {
    path_join(&[&getenv("HOME").unwrap_or_default(), ".cache/lmod"])
}

/// `shortLifeCache = ancient/12`.
pub fn short_life_cache() -> f64 {
    cosmic::value_num("LMOD_ANCIENT_TIME").unwrap_or(86400.0) / 12.0
}

// ---- runtime globals of myGlobals.lua (thread-local cells) ----

thread_local! {
    static SHOW_RESULTS_A: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static STACK_TRACE_BACK_A: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static MODULE_FN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static FULL_NAME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static TRACE_COUNTER: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
    static RELOAD_ALL_CNTR: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// `ShowResultsA[#ShowResultsA+1] = s`
pub fn show_results_push(s: &str) {
    SHOW_RESULTS_A.with(|a| a.borrow_mut().push(s.to_string()));
}
/// `ShowResultsA` (a copy).
pub fn show_results_a() -> Vec<String> {
    SHOW_RESULTS_A.with(|a| a.borrow().clone())
}
/// `stackTraceBackA[#stackTraceBackA+1] = s`
pub fn stack_trace_back_push(s: String) {
    STACK_TRACE_BACK_A.with(|a| a.borrow_mut().push(s));
}
/// `stackTraceBackA` (a copy).
pub fn stack_trace_back_a() -> Vec<String> {
    STACK_TRACE_BACK_A.with(|a| a.borrow().clone())
}
/// `ModuleFn`
pub fn module_fn() -> Option<String> {
    MODULE_FN.with(|v| v.borrow().clone())
}
pub fn set_module_fn(v: Option<String>) {
    MODULE_FN.with(|c| *c.borrow_mut() = v);
}
/// `FullName`
pub fn full_name() -> Option<String> {
    FULL_NAME.with(|v| v.borrow().clone())
}
pub fn set_full_name(v: Option<String>) {
    FULL_NAME.with(|c| *c.borrow_mut() = v);
}
/// `TraceCounter = TraceCounter + 1`; returns the new value.
pub fn trace_counter_incr() -> i64 {
    TRACE_COUNTER.with(|c| {
        c.set(c.get() + 1);
        c.get()
    })
}
/// `ReloadAllCntr`
pub fn reload_all_cntr() -> i64 {
    RELOAD_ALL_CNTR.with(|c| c.get())
}
pub fn set_reload_all_cntr(v: i64) {
    RELOAD_ALL_CNTR.with(|c| c.set(v));
}

#[cfg(test)]
mod tests {
    #[test]
    fn build_tree_fallback_needs_source_tree() {
        let d = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
        assert!(super::is_own_source_tree(d));
        assert!(!super::is_own_source_tree(&d.join("rmod/src")));
        assert!(!super::is_own_source_tree(std::path::Path::new("/nonexistent/rmod_tree")));
    }

    #[test]
    fn sed_values_of_source_tree_are_placeholders() {
        let m = super::sed_values();
        assert_eq!(m.get("LMOD_SITE_NAME").map(String::as_str), Some("@site_name@"));
        assert!(m.len() > 30, "{}", m.len());
    }

    #[test]
    fn defaults() {
        std::env::remove_var("LMOD_PAGER");
        super::init_cosmic();
        assert_eq!(crate::tools::cosmic::value("LMOD_PAGER").as_deref(), Some("less"));
        assert_eq!(crate::tools::cosmic::value("LMOD_SITE_NAME"), None);
        assert_eq!(crate::tools::cosmic::value_num("LMOD_ANCIENT_TIME"), Some(86400.0));
        assert!(super::cmd_dir().ends_with("/src"));
    }
}
