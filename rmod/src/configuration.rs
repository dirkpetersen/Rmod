//! Port of src/Configuration.lua: the report of `module --config`,
//! `--miniConfig` and `--config_json`.
//!
//! The report itself is pure: every value the Lua code reads is a field of
//! [`ConfigInput`]. `Configuration::singleton()` gathers them.

use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::tools::beautiful_tbl::beautiful_tbl;
use crate::tools::column_table::lua_len;
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use crate::tools::{cosmic, json};
use std::cell::RefCell;
use std::rc::Rc;

/// One entry of the `Cosmic` table. `None` is Lua nil (entries made by
/// `cosmic:assign` have a nil default; the report prints "nil").
#[derive(Clone, Debug)]
pub struct CosmicEntry {
    pub name: String,
    /// "Where Set": `D`, `E`, `C`, `lmod_cfg`, `SitePkg`, `Other`, ...
    pub kind: String,
    pub value: Option<LVal>,
    pub default: Option<LVal>,
    /// `isNum`: `cosmic:value()` returns `tonumber(value)`.
    pub is_num: bool,
}

/// One entry of `ReadLmodRC:scDescriptT()`.
#[derive(Clone, Debug)]
pub struct ScDescript {
    pub dir: String,
    pub timestamp: String,
}

/// Every value `Configuration.lua` reads. The source in Lua is given per field.
#[derive(Clone, Debug)]
pub struct ConfigInput {
    /// All `Cosmic` entries before `Configuration:singleton()`.
    pub cosmic: Vec<CosmicEntry>,
    /// `cosmic:get_key()` at singleton time (kind given to `cosmic:assign`).
    pub cosmic_key: String,
    /// `locatePkg("SitePackage")` after the hash check: "unknown", "standard" or the path.
    pub site_pkg: String,
    /// `Version.git()` and `Version.tag()`.
    pub version_git: String,
    pub version_tag: String,
    /// Output of `cmdDir()/print_os.sh`, or "<N/A>".
    pub os_name: String,
    /// `Pkg.name() or "unknown"`.
    pub pkg_name: String,
    /// `capture("uname -a")` (keeps the trailing newline).
    pub uname: String,
    /// `findAdminFn()`: file name and whether it is readable.
    pub admin_fn: String,
    pub admin_readable: bool,
    /// `haveTermSupport() and "true" or colorize("red","false")`.
    pub active_term: String,
    /// `usingFastTCLInterp()`.
    pub using_fast_tcl: String,
    /// "<N/A>" or `capture("echo 'puts [info patchlevel]' | $LMOD_TCLSH")`.
    pub tcl_version: String,
    /// `exists(LMOD_MODULERC)` and `posix.access(LMOD_MODULERC, "r")`.
    pub modulerc_exists: bool,
    pub modulerc_readable: bool,
    /// `isFile(LMOD_MODULEPATH_INIT)`.
    pub mpath_init_is_file: bool,
    /// `myShellName()`.
    pub shell: String,
    /// Global `usrCacheDir`.
    pub usr_cache_dir: String,
    /// Lua `_VERSION`, for example "Lua 5.1".
    pub lua_version: String,
    /// `posix.version or posix._VERSION`.
    pub posix_version: String,
    /// `os.getenv("MODULEPATH")`.
    pub modulepath: Option<String>,
    /// `ReadLmodRC:rcFileA()` as read, and the same paths after `realpath()`.
    pub rc_files: Vec<String>,
    pub rc_files_real: Vec<String>,
    /// `ReadLmodRC:scDescriptT()`.
    pub sc_descript: Vec<ScDescript>,
    /// `ReadLmodRC:propT()`.
    pub prop_t: LVal,
    /// `Banner:singleton():width()`.
    pub term_width: usize,
}

/// Configuration singleton: the gathered input.
#[derive(Debug, Clone)]
pub struct Configuration {
    pub input: ConfigInput,
}

thread_local! {
    static S_CONFIGURATION: RefCell<Option<Rc<RefCell<Configuration>>>> = const { RefCell::new(None) };
}

impl Configuration {
    /// Configuration:singleton()
    pub fn singleton() -> Rc<RefCell<Configuration>> {
        if let Some(c) = S_CONFIGURATION.with(|s| s.borrow().clone()) {
            return c;
        }
        let c = Rc::new(RefCell::new(Configuration { input: gather() }));
        S_CONFIGURATION.with(|s| *s.borrow_mut() = Some(c.clone()));
        c
    }

    /// Configuration:report{mini=...}
    pub fn report(&self, mini: bool) -> String {
        build_report(&self.input, mini)
    }

    /// Configuration:report_json()
    pub fn report_json(&self) -> String {
        build_report_json(&self.input)
    }
}

/// `l_new`: read the live Cosmic, ReadLmodRC and system state.
/// Applies the Lua side effects on Cosmic (LMOD_SITEPACKAGE_LOCATION, LMOD_USING_FAST_TCL_INTERP).
fn gather() -> ConfigInput {
    use crate::tools::capture::capture;
    use crate::tools::file_ops::{exists, is_file};
    let cv = |n: &str| cosmic::with(|c| c.get(n, None)).unwrap_or_default();

    let mut site_pkg = crate::utils::locate_pkg("SitePackage").unwrap_or_else(|| "unknown".into());
    if site_pkg != "unknown" {
        let hashsum = cv("LMOD_HASHSUM_PATH");
        let std = if hashsum.contains("md5") { "eecfd1922d4a1c6b4218591088f6150a" } else { "219922f578b6ed46bf0f0998736e62ce0f5fbb2c" };
        let r = capture(&format!("{hashsum} {site_pkg}"), None).0;
        let r = r.rsplit_once('=').map_or(r.as_str(), |x| x.1).trim_start();
        if r.split(' ').next() == Some(std) {
            site_pkg = "standard".into();
        }
    }
    let print_os = format!("{}/print_os.sh", crate::my_globals::cmd_dir());
    let os_name = if is_file(&print_os) { capture(&print_os, None).0 } else { "<N/A>".into() };
    let (admin_fn, readable) = crate::utils::find_admin_fn();
    let tcl_version = if cv("LMOD_ALLOW_TCL_MFILES") == "yes" && !crate::options::master_tbl().borrow().rt {
        capture(&format!("echo 'puts [info patchlevel]' | {}", cv("LMOD_TCLSH")), None).0
    } else {
        "<N/A>".into()
    };
    let rc = cv("LMOD_MODULERC");
    let rlrc = crate::read_lmodrc::ReadLmodRC::singleton();
    let rlrc = rlrc.borrow();
    let rc_files: Vec<String> = rlrc.rc_file_a().to_vec();
    let cosmic_entries = cosmic::with(|c| {
        c.entries()
            .iter()
            .map(|(k, e)| CosmicEntry {
                name: k.clone(),
                kind: e.kind.clone(),
                value: Some(e.value.clone().unwrap_or(LVal::Bool(false))),
                default: if e.default_nil { None } else { Some(e.default.clone().unwrap_or(LVal::Bool(false))) },
                is_num: e.is_num,
            })
            .collect()
    });
    let inp = ConfigInput {
        cosmic: cosmic_entries,
        cosmic_key: cosmic::with(|c| c.get_key().to_string()),
        site_pkg,
        version_git: crate::version::git(),
        version_tag: crate::version::tag().into(),
        os_name,
        // shortcut: the Pkg class is not chosen yet in Rmod (PkgBase.build is a stub); Lua default is "Pkg".
        pkg_name: "Pkg".into(),
        uname: capture("uname -a", None).0,
        admin_readable: readable == "yes",
        admin_fn,
        active_term: if crate::tools::term_width::have_term_support() { "true".into() } else { crate::colorize::colorize(Some("red"), "false") },
        using_fast_tcl: crate::utils::using_fast_tcl_interp().into(),
        tcl_version,
        modulerc_exists: exists(&rc),
        modulerc_readable: std::fs::File::open(&rc).is_ok(),
        mpath_init_is_file: is_file(&cv("LMOD_MODULEPATH_INIT")),
        shell: crate::main_control::my_shell_name(&*crate::main_control::mcp()),
        usr_cache_dir: crate::my_globals::usr_cache_dir(),
        lua_version: format!("Lua {} (omnilua, embedded)", crate::my_globals::LUA_V),
        posix_version: "rmod".into(),
        modulepath: crate::tools::bytes::var("MODULEPATH").ok(),
        rc_files_real: rc_files.iter().map(|f| std::fs::canonicalize(f).map_or(f.clone(), |p| p.display().to_string())).collect(),
        rc_files,
        sc_descript: rlrc
            .sc_descript_t()
            .iter()
            .map(|e| ScDescript { dir: e.dir.clone(), timestamp: e.timestamp.clone().unwrap_or_default() })
            .collect(),
        prop_t: LVal::Tbl(rlrc.prop_t().clone()),
        term_width: crate::tools::term_width::term_width(),
    };
    let (_, after) = build(&inp);
    cosmic::with(|c| {
        for e in after.iter().filter(|e| ["LMOD_SITEPACKAGE_LOCATION", "LMOD_USING_FAST_TCL_INTERP"].contains(&e.name.as_str())) {
            c.assign(&e.name, e.value.clone());
        }
    });
    inp
}

struct Row {
    key: &'static str,
    k: &'static str,
    v: Option<LVal>,
    n: Option<&'static str>,
}

/// `Configuration:report{mini=mini}` without the version banner.
pub fn build_report(inp: &ConfigInput, mini: bool) -> String {
    let (rows, cosmic) = build(inp);
    let mut b: Vec<String> = Vec::new();
    if !mini {
        let mut a = vec![sv(&["Description", "Value"]), sv(&["-----------", "-----"])];
        for r in &rows {
            let mut d = r.k.to_string();
            if let Some(n) = r.n {
                d += &format!(" ({n})");
            }
            // {descript, nil} is a one column row in Lua.
            a.push(match &r.v {
                None => vec![d],
                v => vec![d, tostring(v)],
            });
        }
        b.push(btbl(&a));
        b.push("\n".into());
    }
    let aa = report_changes(&cosmic);
    let posix_v = match inp.posix_version.rfind("luaposix ") {
        Some(i) => &inp.posix_version[i + 9..],
        None => &inp.posix_version,
    };
    b.push(format!("Lmod Version:     {}", lmod_version(inp)));
    b.push(format!("Lua Version:      {}", inp.lua_version.replace("Lua ", "")));
    b.push(format!("Luaposix Version: {posix_v}"));
    b.push(format!("MODULEPATH:       {}", inp.modulepath.as_deref().unwrap_or("<unknown>")));
    b.push(format!("OS Name:          {}", inp.os_name));
    b.push("\n".into());
    b.push("Changes from Default Configuration".into());
    b.push("----------------------------------\n".into());
    if aa.is_empty() {
        b.push("--- None ---".into());
    } else {
        b.push(btbl(&aa));
        b.push("\n".into());
        b.push("Where Set -> D: default, E: environment, C: configuration".into());
        b.push("             lmod_cfg: lmod_config.lua SitePkg: SitePackage StdPkg: StandardPackage".into());
        b.push("             S1, S2 ... from LMOD_SITEPACKAGE_PREPEND".into());
        b.push("             Other: Set somewhere outside of normal locations\n".into());
    }
    if !mini {
        // `if (#rcFileA)` is always true in Lua.
        b.push("Active RC file(s):".into());
        b.push("------------------".into());
        b.extend(inp.rc_files_real.iter().cloned());
        b.push("\n".into());
        if !inp.sc_descript.is_empty() {
            let mut a = vec![sv(&["Cache Directory", "Time Stamp File"]), sv(&["---------------", "---------------"])];
            for e in &inp.sc_descript {
                a.push(vec![e.dir.clone(), e.timestamp.clone()]);
            }
            b.push(btbl(&a));
            b.push("\n".into());
        }
        let width = (inp.term_width as i64 - 4 - 2).clamp(0, 1000) as usize;
        let border = format!("    {}\n", "-".repeat(width));
        b.push(border.clone());
        b.push(" Lmod Property Table (LMOD_RC):".into());
        b.push(border);
        b.push("\n".into());
        let o = Opts { name: Some("propT".into()), indent: Some(String::new()), ..Default::default() };
        b.push(serialize_tbl(&o, &inp.prop_t));
        b.push("\n".into());
    }
    b.join("\n")
}

/// `Configuration:report_json()`. Object keys are sorted (Lua emits them in
/// hash order, which is not stable across Lua versions).
pub fn build_report_json(inp: &ConfigInput) -> String {
    let (rows, _) = build(inp);
    let mut res = LTbl::new();
    let config: LTbl = rows.into_iter().filter_map(|r| Some((LKey::from(r.key), r.v?))).collect();
    if !inp.sc_descript.is_empty() {
        let c = inp.sc_descript.iter().map(|e| LVal::Tbl(array([s(&e.dir), s(&e.timestamp)])));
        res.insert("cache".into(), LVal::Tbl(array(c)));
    }
    res.insert("configT".into(), LVal::Tbl(config));
    res.insert("propT".into(), inp.prop_t.clone());
    res.insert("rcfileA".into(), LVal::Tbl(array(inp.rc_files.iter().map(|x| s(x)))));
    json::encode(&LVal::Tbl(res))
}

fn s(x: &str) -> LVal {
    LVal::Str(x.to_string())
}

fn sv(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

/// `BeautifulTbl:new{tbl=a}:build_tbl()`
fn btbl(a: &[Vec<String>]) -> String {
    beautiful_tbl(a, "", 0, false, lua_len).unwrap_or_default()
}

fn truthy(v: &Option<LVal>) -> bool {
    v.as_ref().is_some_and(LVal::truthy)
}

/// Lua `tostring` (nil included).
fn tostring(v: &Option<LVal>) -> String {
    v.as_ref().map_or("nil".into(), LVal::to_lua_string)
}

fn lmod_version(inp: &ConfigInput) -> String {
    if inp.version_git.is_empty() {
        inp.version_tag.clone()
    } else {
        inp.version_git.replace(['(', ')'], "")
    }
}

/// `cosmic:value(name)`.
fn value(cosmic: &[CosmicEntry], name: &str) -> Option<LVal> {
    let e = cosmic.iter().find(|e| e.name == name)?;
    match (&e.value, e.is_num) {
        (Some(LVal::Str(x)), true) => x.trim().parse().ok().map(LVal::Num),
        (v, _) => v.clone(),
    }
}

/// Port of `l_new`: the side effects on Cosmic and the report table.
fn build(inp: &ConfigInput) -> (Vec<Row>, Vec<CosmicEntry>) {
    let mut cosmic = inp.cosmic.clone();
    let assign = |cosmic: &mut Vec<CosmicEntry>, name: &str, v: LVal| match cosmic.iter_mut().find(|e| e.name == name) {
        Some(e) => {
            e.value = Some(v);
            e.kind = inp.cosmic_key.clone();
        }
        None => cosmic.push(CosmicEntry { name: name.into(), kind: inp.cosmic_key.clone(), value: Some(v), default: None, is_num: false }),
    };
    if inp.site_pkg != "unknown" {
        let loc = if inp.site_pkg == "standard" { "<srctree>" } else { &inp.site_pkg };
        assign(&mut cosmic, "LMOD_SITEPACKAGE_LOCATION", s(loc));
    }
    let g = |n: &str| value(&cosmic, n);
    let or_empty = |n: &str| {
        let v = g(n);
        if truthy(&v) { v } else { Some(s("<empty>")) }
    };
    let empty_if_blank = |n: &str| {
        let v = g(n);
        if v == Some(s("")) { Some(s("<empty>")) } else { v }
    };

    let mut pat = String::from("{");
    if let Some(LVal::Tbl(a)) = g("LMOD_FILE_IGNORE_PATTERNS") {
        for i in 1..=tbl_len(&a) {
            pat += &format!("\"{}\", ", a[&LKey::Int(i as i64)].to_lua_string());
        }
    }
    pat += "}";
    let pat = pat.replace(", }", "}");

    let mut rc = tostring(&g("LMOD_MODULERC"));
    if !rc.contains(':') {
        if !inp.modulerc_exists {
            rc += " -> <empty>";
        } else if !inp.modulerc_readable {
            rc += " -> <unreadable>";
        }
    }
    let mut admin = inp.admin_fn.clone();
    if !inp.admin_readable {
        admin += " -> <empty>";
    }
    let mut mpath_init = tostring(&g("LMOD_MODULEPATH_INIT"));
    if !inp.mpath_init_is_file {
        mpath_init += " -> <empty>";
    }

    let st = |x: &str| Some(s(x));
    // rmod has no Lua interpreter or Lua search path. The source tree keeps
    // Lua's rows (rt gold files show them); an install says so.
    const NO_LUA: &str = "none (embedded Lua)";
    let installed = crate::my_globals::installed();
    let r = |key, k, v, n| Row { key, k, v, n };
    let c = |key, k, name: &'static str| Row { key, k, v: g(name), n: Some(name) };
    let mut rows = vec![
        r("allowRoot", "Allow root to use Lmod", g("LMOD_ALLOW_ROOT_USE"), Some("LMOD_ALLOW_ROOT_USE")),
        r("allowTCL", "Allow TCL modulefiles", g("LMOD_ALLOW_TCL_MFILES"), Some("LMOD_ALLOW_TCL_FILES")),
        c("avail_style", "Avail Style", "LMOD_AVAIL_STYLE"),
        c("autoSwap", "Auto swapping", "LMOD_AUTO_SWAP"),
        c("case", "Case Independent Sorting", "LMOD_CASE_INDEPENDENT_SORTING"),
        c("colorize", "Colorize Lmod", "LMOD_COLORIZE"),
        c("configDir", "Configuration dir", "LMOD_CONFIG_DIR"),
        c("disable1N", "Disable Same Name AutoSwap", "LMOD_DISABLE_NAME_AUTOSWAP"),
        c("disp_av_ext", "Display Extension w/ avail", "LMOD_AVAIL_EXTENSIONS"),
        c("dotConfOnly", "Use ~/.config dir only", "LMOD_USE_DOT_CONFIG_ONLY"),
        c("dupPaths", "Allow duplicate paths", "LMOD_DUPLICATE_PATHS"),
        c("dynamicC", "Dynamic Spider Cache", "LMOD_DYNAMIC_SPIDER_CACHE"),
        c("extendDflt", "Allow extended default", "LMOD_EXTENDED_DEFAULT"),
        c("exactMatch", "Require Exact Match/no defaults", "LMOD_EXACT_MATCH"),
        c("expMCmd", "Export the module command", "LMOD_EXPORT_MODULE"),
        c("fastTCL", "Use attached TCL over system call", "LMOD_FAST_TCL_INTERP"),
        r("fastTCLUsing", "Is fast TCL interp available", st(&inp.using_fast_tcl), Some("LMOD_USING_FAST_TCL_INTERP")),
        r("fileIgnPatt", "File ignore patterns", st(&pat), Some("LMOD_FILE_IGNORE_PATTERNS")),
        c("hiddenItalic", "Use italic instead of dim", "LMOD_HIDDEN_ITALIC"),
        c("ksh_support", "KSH Support", "LMOD_KSH_SUPPORT"),
        c("lang", "Language used for err/msg/warn", "LMOD_LANG"),
        r("lang_site", "Site message file", or_empty("LMOD_SITE_MSG_FILE"), Some("LMOD_SITE_MSG_FILE")),
        r("lua_cpath", "LUA_CPATH", st(if installed { NO_LUA } else { "@sys_lua_cpath@" }), None),
        r("lua_path", "LUA_PATH", st(if installed { NO_LUA } else { "@sys_lua_path@" }), None),
        r("ld_preload", "LD_PRELOAD at config time", or_empty("LMOD_LD_PRELOAD"), Some("LMOD_LD_PRELOAD")),
        r("ld_lib_path", "LD_LIBRARY_PATH at config time", or_empty("LMOD_LD_LIBRARY_PATH"), Some("LMOD_LD_LIBRARY_PATH")),
        r("lfsV", "LuaFileSystem version", g("LFS_VERSION"), None),
        c("lmod_cfg", "lmod_config.lua location", "LMOD_CONFIG_LOCATION"),
        r("lmodV", "Lmod version", st(&lmod_version(inp)), None),
        c("lmod_branch", "Lmod branch", "LMOD_BRANCH"),
        r("luaV", "Lua Version", st(&inp.lua_version), None),
        c("lua_term", "System lua-term", "LMOD_HAVE_LUA_TERM"),
        r("lua_term_A", "Active lua-term", st(&inp.active_term), None),
        c("mAutoHndl", "Modules Auto Handling", "MODULES_AUTO_HANDLING"),
        c("mpath_av", "avail: Include modulepath dir", "LMOD_MPATH_AVAIL"),
        r("mpath_init", "MODULEPATH_INIT", st(&mpath_init), Some("LMOD_MODULEPATH_INIT")),
        c("mpath_root", "MODULEPATH_ROOT", "MODULEPATH_ROOT"),
        r("modRC", "MODULERC", st(&rc), Some("LMOD_MODULERC")),
        r("nag", "NAG File", g("LMOD_ADMIN_FILE"), Some("LMOD_ADMIN_FILE")),
        r("numSC", "number of cache dirs", Some(LVal::Int(inp.sc_descript.len() as i64)), None),
        r("os_name", "OS Name", st(&inp.os_name), None),
        c("pager", "Pager", "LMOD_PAGER"),
        c("pager_opts", "Pager Options", "LMOD_PAGER_OPTS"),
        r("path_hash", "Path to HashSum", g("LMOD_HASHSUM_PATH"), Some("LMOD_HASHSUM_PATH")),
        r("path_lua", "Path to Lua", if installed { st(NO_LUA) } else { g("PATH_TO_LUA") }, None),
        c("dsConflicts", "Downstream Module Conflicts", "LMOD_DOWNSTREAM_CONFLICTS"),
        c("pin_v", "Pin Versions in restore", "LMOD_PIN_VERSIONS"),
        r("pkg", "Pkg Class name", st(&inp.pkg_name), None),
        r("prefix", "Lmod prefix", st("@PREFIX@"), None),
        r("prefix_site", "Site controlled prefix", g("SITE_CONTROLLED_PREFIX"), Some("SITE_CONTROLLED_PREFIX")),
        r("prpnd_blk", "Prepend order", g("LMOD_PREPEND_BLOCK"), Some("LMOD_PREPEND_BLOCK")),
        r("rc", "LMOD_RC", empty_if_blank("LMOD_RC"), Some("LMOD_RC")),
        c("settarg", "Supporting Full Settarg Use", "LMOD_SETTARG_FULL_SUPPORT"),
        r("shell", "User shell", st(&inp.shell), None),
        r("siteName", "Site Name", or_empty("LMOD_SITE_NAME"), Some("LMOD_SITE_NAME")),
        r("sitePkg", "Site Pkg location", st(&inp.site_pkg), None),
        r("sitePkgPrepend", "SitePackage_Prepend", or_empty("LMOD_SITEPACKAGE_PREPEND"), Some("LMOD_SITEPACKAGE_PREPEND")),
        r("spdr_ignore", "Ignore Cache", g("LMOD_IGNORE_CACHE"), Some("LMOD_IGNORE_CACHE")),
        r("spdr_loads", "Cached loads", g("LMOD_CACHED_LOADS"), Some("LMOD_CACHED_LOADS")),
        r("sysDfltM", "System Default Modules", empty_if_blank("LMOD_SYSTEM_DEFAULT_MODULES"), Some("LMOD_SYSTEM_DEFAULT_MODULES")),
        r("sysName", "System Name", or_empty("LMOD_SYSTEM_NAME"), Some("LMOD_SYSTEM_NAME")),
        r("syshost", "SYSHOST (cluster name)", or_empty("LMOD_SYSHOST"), Some("LMOD_SYSHOST")),
        r("tcl_version", "TCL Version", st(&inp.tcl_version), None),
        c("terse_decorate", "Terse Decorations", "LMOD_TERSE_DECORATIONS"),
        r("tm_ancient", "User cache valid time(sec)", g("LMOD_ANCIENT_TIME"), Some("LMOD_ANCIENT_TIME")),
        r("tm_short", "Write cache after (sec)", g("LMOD_SHORT_TIME"), Some("LMOD_SHORT_TIME")),
        r("tm_threshold", "Threshold (sec)", g("LMOD_THRESHOLD"), Some("LMOD_THRESHOLD")),
        // Lua labels both rows LMOD_TMOD_PATH_RULE; kept as is.
        r("tmod_find1st", "Tmod find first rule", g("LMOD_TMOD_FIND_FIRST"), Some("LMOD_TMOD_PATH_RULE")),
        c("tmod_rule", "Tmod prepend PATH Rule", "LMOD_TMOD_PATH_RULE"),
        c("tracing", "Tracing", "LMOD_TRACING"),
        r("uname", "uname -a", st(&inp.uname), None),
        r("usrCacheDir", "User Cache Directory", st(&inp.usr_cache_dir), None),
        c("redirect", "Redirect to stdout", "LMOD_REDIRECT"),
        r("z01_admin", "Admin file", st(&admin), None),
    ];
    rows.sort_by(|a, b| a.key.cmp(b.key));
    assign(&mut cosmic, "LMOD_USING_FAST_TCL_INTERP", s(&inp.using_fast_tcl));
    (rows, cosmic)
}

/// `cosmic:reportChangesFromDefault()` on the nil-aware entries.
// shortcut: own copy of tools::cosmic::Cosmic::report_changes_from_default, because
// cosmic::Entry cannot tell nil from false; merge when Entry can.
fn report_changes(cosmic: &[CosmicEntry]) -> Vec<Vec<String>> {
    let build_string = |v: &Option<LVal>| match v {
        Some(t @ LVal::Tbl(_)) => Some(s(&serialize_tbl(&Opts::default(), t).replace('\n', ""))),
        _ => v.clone(),
    };
    let mut sorted: Vec<&CosmicEntry> = cosmic.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut a = vec![sv(&["Name", "Where Set", "Default", "Value"]), sv(&["----", "---------", "-------", "-----"])];
    for e in sorted {
        let (value, default) = (build_string(&e.value), build_string(&e.default));
        if value != default {
            let value = if value == Some(s("")) { Some(s("<empty>")) } else { value };
            a.push(vec![e.name.clone(), e.kind.clone(), tostring(&default), tostring(&value)]);
        }
    }
    if a.len() < 3 {
        Vec::new()
    } else {
        a
    }
}
