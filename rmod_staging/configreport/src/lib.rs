//! Port of Lmod `src/Configuration.lua`: the report printed by
//! `module --config`, `--miniConfig` and `--config_json`.
//!
//! The crate is pure: every value the Lua code reads (from `Cosmic`,
//! `ReadLmodRC`, the file system or a subprocess) is an explicit field of
//! [`ConfigInput`]. The caller writes the `version()` banner that
//! `lmod.in.lua` puts in front of `--config` / `--miniConfig`, and the "\n"
//! that it puts after `--config_json`.

/// A Lua value as Lmod keeps it in `Cosmic` and in `propT`.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    /// Lua table with keys 1..n.
    List(Vec<Val>),
    /// Lua table with string keys (any order; output is sorted).
    Map(Vec<(String, Val)>),
}

/// One entry of the `Cosmic` singleton table (`cosmic.__T[name]`).
#[derive(Clone, Debug)]
pub struct CosmicEntry {
    pub name: String,
    /// "Where Set": `D`, `E`, `C`, `lmod_cfg`, `SitePkg`, `Other`, ...
    pub kind: String,
    pub value: Val,
    pub default: Val,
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
    /// All `Cosmic` entries as set up by `myGlobals.lua`, `myConfig.lua`,
    /// `lmod_config.lua` and SitePackage, *before* `Configuration:singleton()`.
    pub cosmic: Vec<CosmicEntry>,
    /// `cosmic:get_key()` at singleton time (kind given to `cosmic:assign`).
    pub cosmic_key: String,
    /// `locatePkg("SitePackage")` after the hash check: "unknown", "standard"
    /// (hash matches the stock file) or the real path.
    pub site_pkg: String,
    /// `Version.git()` and `Version.tag()`.
    pub version_git: String,
    pub version_tag: String,
    /// Output of `cmdDir()/print_os.sh`, or "<N/A>" if it is missing.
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
    /// "<N/A>", or when `LMOD_ALLOW_TCL_MFILES == "yes"` and not
    /// `--regression_testing`: `capture("echo 'puts [info patchlevel]' | $LMOD_TCLSH")`.
    pub tcl_version: String,
    /// `exists(LMOD_MODULERC)` and `posix.access(LMOD_MODULERC, "r")`.
    pub modulerc_exists: bool,
    pub modulerc_readable: bool,
    /// `isFile(LMOD_MODULEPATH_INIT)`.
    pub mpath_init_is_file: bool,
    /// `myShellName()`.
    pub shell: String,
    /// Global `usrCacheDir` (`$HOME/.cache/lmod`).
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
    pub prop_t: Val,
    /// `Banner:singleton():width()` (terminal width).
    pub term_width: usize,
}

struct Row {
    key: &'static str,
    k: &'static str,
    v: Val,
    n: Option<&'static str>,
}

/// `Configuration:report{mini=mini}`.
pub fn report(inp: &ConfigInput, mini: bool) -> String {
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
            a.push(if r.v == Val::Nil { vec![d] } else { vec![d, tostring(&r.v)] });
        }
        b.push(beautiful_tbl(&a));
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
        b.push(beautiful_tbl(&aa));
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
            b.push(beautiful_tbl(&a));
            b.push("\n".into());
        }
        let width = (inp.term_width as i64 - 4 - 2).clamp(0, 1000) as usize;
        let border = format!("    {}\n", "-".repeat(width));
        b.push(border.clone());
        b.push(" Lmod Property Table (LMOD_RC):".into());
        b.push(border);
        b.push("\n".into());
        b.push(serialize_tbl(Some("propT"), &inp.prop_t, true));
        b.push("\n".into());
    }
    b.join("\n")
}

/// `Configuration:report_json()`. Object keys are sorted (Lua emits them in
/// hash order, which is not stable across Lua versions).
pub fn report_json(inp: &ConfigInput) -> String {
    let (rows, _) = build(inp);
    let config: Vec<(String, Val)> =
        rows.into_iter().filter(|r| r.v != Val::Nil).map(|r| (r.key.to_string(), r.v)).collect();
    let mut res = Vec::new();
    if !inp.sc_descript.is_empty() {
        let c = inp.sc_descript.iter().map(|e| Val::List(vec![s(&e.dir), s(&e.timestamp)])).collect();
        res.push(("cache".to_string(), Val::List(c)));
    }
    res.push(("configT".into(), Val::Map(config)));
    res.push(("propT".into(), inp.prop_t.clone()));
    res.push(("rcfileA".into(), Val::List(inp.rc_files.iter().map(|x| s(x)).collect())));
    json(&Val::Map(res))
}

fn s(x: &str) -> Val {
    Val::Str(x.to_string())
}

fn sv(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

fn truthy(v: &Val) -> bool {
    !matches!(v, Val::Nil | Val::Bool(false))
}

fn lmod_version(inp: &ConfigInput) -> String {
    if inp.version_git.is_empty() {
        inp.version_tag.clone()
    } else {
        inp.version_git.replace(['(', ')'], "")
    }
}

/// `cosmic:value(name)`.
fn value(cosmic: &[CosmicEntry], name: &str) -> Val {
    let Some(e) = cosmic.iter().find(|e| e.name == name) else { return Val::Nil };
    match (&e.value, e.is_num) {
        (Val::Str(x), true) => x.trim().parse().map(Val::Num).unwrap_or(Val::Nil),
        (v, _) => v.clone(),
    }
}

/// Port of `l_new`: the side effects on Cosmic and the report table.
fn build(inp: &ConfigInput) -> (Vec<Row>, Vec<CosmicEntry>) {
    let mut cosmic = inp.cosmic.clone();
    let assign = |cosmic: &mut Vec<CosmicEntry>, name: &str, v: Val| match cosmic.iter_mut().find(|e| e.name == name) {
        Some(e) => {
            e.value = v;
            e.kind = inp.cosmic_key.clone();
        }
        None => cosmic.push(CosmicEntry { name: name.into(), kind: inp.cosmic_key.clone(), value: v, default: Val::Nil, is_num: false }),
    };
    if inp.site_pkg != "unknown" {
        let loc = if inp.site_pkg == "standard" { "<srctree>" } else { &inp.site_pkg };
        assign(&mut cosmic, "LMOD_SITEPACKAGE_LOCATION", s(loc));
    }
    let g = |n: &str| value(&cosmic, n);
    let or_empty = |n: &str| {
        let v = g(n);
        if truthy(&v) { v } else { s("<empty>") }
    };
    let empty_if_blank = |n: &str| {
        let v = g(n);
        if v == s("") { s("<empty>") } else { v }
    };

    let mut pat = String::from("{");
    if let Val::List(a) = g("LMOD_FILE_IGNORE_PATTERNS") {
        for p in &a {
            pat += &format!("\"{}\", ", tostring(p));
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
        r("fastTCLUsing", "Is fast TCL interp available", s(&inp.using_fast_tcl), Some("LMOD_USING_FAST_TCL_INTERP")),
        r("fileIgnPatt", "File ignore patterns", s(&pat), Some("LMOD_FILE_IGNORE_PATTERNS")),
        c("hiddenItalic", "Use italic instead of dim", "LMOD_HIDDEN_ITALIC"),
        c("ksh_support", "KSH Support", "LMOD_KSH_SUPPORT"),
        c("lang", "Language used for err/msg/warn", "LMOD_LANG"),
        r("lang_site", "Site message file", or_empty("LMOD_SITE_MSG_FILE"), Some("LMOD_SITE_MSG_FILE")),
        r("lua_cpath", "LUA_CPATH", s("@sys_lua_cpath@"), None),
        r("lua_path", "LUA_PATH", s("@sys_lua_path@"), None),
        r("ld_preload", "LD_PRELOAD at config time", or_empty("LMOD_LD_PRELOAD"), Some("LMOD_LD_PRELOAD")),
        r("ld_lib_path", "LD_LIBRARY_PATH at config time", or_empty("LMOD_LD_LIBRARY_PATH"), Some("LMOD_LD_LIBRARY_PATH")),
        r("lfsV", "LuaFileSystem version", g("LFS_VERSION"), None),
        c("lmod_cfg", "lmod_config.lua location", "LMOD_CONFIG_LOCATION"),
        r("lmodV", "Lmod version", s(&lmod_version(inp)), None),
        c("lmod_branch", "Lmod branch", "LMOD_BRANCH"),
        r("luaV", "Lua Version", s(&inp.lua_version), None),
        c("lua_term", "System lua-term", "LMOD_HAVE_LUA_TERM"),
        r("lua_term_A", "Active lua-term", s(&inp.active_term), None),
        c("mAutoHndl", "Modules Auto Handling", "MODULES_AUTO_HANDLING"),
        c("mpath_av", "avail: Include modulepath dir", "LMOD_MPATH_AVAIL"),
        r("mpath_init", "MODULEPATH_INIT", s(&mpath_init), Some("LMOD_MODULEPATH_INIT")),
        c("mpath_root", "MODULEPATH_ROOT", "MODULEPATH_ROOT"),
        r("modRC", "MODULERC", s(&rc), Some("LMOD_MODULERC")),
        r("nag", "NAG File", g("LMOD_ADMIN_FILE"), Some("LMOD_ADMIN_FILE")),
        r("numSC", "number of cache dirs", Val::Num(inp.sc_descript.len() as f64), None),
        r("os_name", "OS Name", s(&inp.os_name), None),
        c("pager", "Pager", "LMOD_PAGER"),
        c("pager_opts", "Pager Options", "LMOD_PAGER_OPTS"),
        r("path_hash", "Path to HashSum", g("LMOD_HASHSUM_PATH"), Some("LMOD_HASHSUM_PATH")),
        r("path_lua", "Path to Lua", g("PATH_TO_LUA"), None),
        c("dsConflicts", "Downstream Module Conflicts", "LMOD_DOWNSTREAM_CONFLICTS"),
        c("pin_v", "Pin Versions in restore", "LMOD_PIN_VERSIONS"),
        r("pkg", "Pkg Class name", s(&inp.pkg_name), None),
        r("prefix", "Lmod prefix", s("@PREFIX@"), None),
        r("prefix_site", "Site controlled prefix", g("SITE_CONTROLLED_PREFIX"), Some("SITE_CONTROLLED_PREFIX")),
        r("prpnd_blk", "Prepend order", g("LMOD_PREPEND_BLOCK"), Some("LMOD_PREPEND_BLOCK")),
        r("rc", "LMOD_RC", empty_if_blank("LMOD_RC"), Some("LMOD_RC")),
        c("settarg", "Supporting Full Settarg Use", "LMOD_SETTARG_FULL_SUPPORT"),
        r("shell", "User shell", s(&inp.shell), None),
        r("siteName", "Site Name", or_empty("LMOD_SITE_NAME"), Some("LMOD_SITE_NAME")),
        r("sitePkg", "Site Pkg location", s(&inp.site_pkg), None),
        r("sitePkgPrepend", "SitePackage_Prepend", or_empty("LMOD_SITEPACKAGE_PREPEND"), Some("LMOD_SITEPACKAGE_PREPEND")),
        r("spdr_ignore", "Ignore Cache", g("LMOD_IGNORE_CACHE"), Some("LMOD_IGNORE_CACHE")),
        r("spdr_loads", "Cached loads", g("LMOD_CACHED_LOADS"), Some("LMOD_CACHED_LOADS")),
        r("sysDfltM", "System Default Modules", empty_if_blank("LMOD_SYSTEM_DEFAULT_MODULES"), Some("LMOD_SYSTEM_DEFAULT_MODULES")),
        r("sysName", "System Name", or_empty("LMOD_SYSTEM_NAME"), Some("LMOD_SYSTEM_NAME")),
        r("syshost", "SYSHOST (cluster name)", or_empty("LMOD_SYSHOST"), Some("LMOD_SYSHOST")),
        r("tcl_version", "TCL Version", s(&inp.tcl_version), None),
        c("terse_decorate", "Terse Decorations", "LMOD_TERSE_DECORATIONS"),
        r("tm_ancient", "User cache valid time(sec)", g("LMOD_ANCIENT_TIME"), Some("LMOD_ANCIENT_TIME")),
        r("tm_short", "Write cache after (sec)", g("LMOD_SHORT_TIME"), Some("LMOD_SHORT_TIME")),
        r("tm_threshold", "Threshold (sec)", g("LMOD_THRESHOLD"), Some("LMOD_THRESHOLD")),
        // Lua labels both rows LMOD_TMOD_PATH_RULE; kept as is.
        r("tmod_find1st", "Tmod find first rule", g("LMOD_TMOD_FIND_FIRST"), Some("LMOD_TMOD_PATH_RULE")),
        c("tmod_rule", "Tmod prepend PATH Rule", "LMOD_TMOD_PATH_RULE"),
        c("tracing", "Tracing", "LMOD_TRACING"),
        r("uname", "uname -a", s(&inp.uname), None),
        r("usrCacheDir", "User Cache Directory", s(&inp.usr_cache_dir), None),
        c("redirect", "Redirect to stdout", "LMOD_REDIRECT"),
        r("z01_admin", "Admin file", s(&admin), None),
    ];
    rows.sort_by(|a, b| a.key.cmp(b.key));
    assign(&mut cosmic, "LMOD_USING_FAST_TCL_INTERP", s(&inp.using_fast_tcl));
    (rows, cosmic)
}

/// `cosmic:reportChangesFromDefault()`.
fn report_changes(cosmic: &[CosmicEntry]) -> Vec<Vec<String>> {
    let build_string = |v: &Val| match v {
        Val::List(_) | Val::Map(_) => s(&serialize_tbl(None, v, false).replace('\n', "")),
        _ => v.clone(),
    };
    let mut sorted: Vec<&CosmicEntry> = cosmic.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut a = vec![sv(&["Name", "Where Set", "Default", "Value"]), sv(&["----", "---------", "-------", "-----"])];
    for e in sorted {
        let (value, default) = (build_string(&e.value), build_string(&e.default));
        if value != default {
            let value = if value == s("") { s("<empty>") } else { value };
            a.push(vec![e.name.clone(), e.kind.clone(), tostring(&default), tostring(&value)]);
        }
    }
    if a.len() < 3 { Vec::new() } else { a }
}

/// Lua `tostring` for the value kinds used here.
fn tostring(v: &Val) -> String {
    match v {
        Val::Nil => "nil".into(),
        Val::Bool(b) => b.to_string(),
        Val::Num(x) => fmt_num(*x),
        Val::Str(x) => x.clone(),
        Val::List(_) | Val::Map(_) => "table".into(),
    }
}

/// Lua 5.1 number to string: `%.14g`.
fn fmt_num(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() { "nan".into() } else if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if x == 0.0 {
        return "0".into();
    }
    let e = format!("{x:.13e}");
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let trim = |m: &str| if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.').to_string() } else { m.to_string() };
    if exp < -4 || exp >= 14 {
        format!("{}e{}{:02}", trim(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        trim(&format!("{:.*}", (13 - exp) as usize, x))
    }
}

/// Minimal `BeautifulTbl:new{tbl=a}:build_tbl()`: left justified, gap 2, no wrap.
fn beautiful_tbl(rows: &[Vec<String>]) -> String {
    let mut width: Vec<usize> = Vec::new();
    for r in rows.iter().filter(|r| r.len() > 1) {
        for (i, v) in r.iter().enumerate() {
            if i >= width.len() {
                width.push(0);
            }
            width[i] = width[i].max(v.len());
        }
    }
    let lua_space = |c: char| " \t\n\x0b\x0c\r".contains(c);
    let lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let mut cells: Vec<String> = if r.len() == 1 {
                r.clone()
            } else {
                r.iter().enumerate().map(|(i, v)| format!("{v}{}", " ".repeat(width[i] - v.len() + 2))).collect()
            };
            let last = cells.pop().unwrap_or_default();
            cells.push(last.trim_end_matches(lua_space).to_string());
            cells.concat()
        })
        .collect();
    lines.join("\n")
}

/// `serializeTbl{value=v, name=name, indent=indent}` (normal, not tight).
fn serialize_tbl(name: Option<&str>, v: &Val, indent: bool) -> String {
    let mut a = Vec::new();
    tbl_helper(if indent { 0 } else { -1 }, name, v, &mut a, 0);
    // s:gsub(", *}", "}")
    let s = a.concat();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let by = s.as_bytes();
    while i < by.len() {
        if by[i] == b',' {
            let mut j = i + 1;
            while j < by.len() && by[j] == b' ' {
                j += 1;
            }
            if j < by.len() && by[j] == b'}' {
                i = j;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `outputTblHelper` for string keyed maps and lists.
fn tbl_helper(mut indent_idx: i32, name: Option<&str>, t: &Val, a: &mut Vec<String>, level: u32) {
    let entries: Vec<(Option<&str>, &Val)> = match t {
        Val::Map(m) => {
            let mut e: Vec<(Option<&str>, &Val)> =
                m.iter().filter(|(k, _)| !k.starts_with("__")).map(|(k, v)| (Some(k.as_str()), v)).collect();
            e.sort_by(|x, y| x.0.cmp(&y.0));
            e
        }
        Val::List(l) => l.iter().map(|v| (None, v)).collect(),
        _ => Vec::new(),
    };
    let is_empty = match t {
        Val::Map(m) => m.is_empty(),
        Val::List(l) => l.is_empty(),
        _ => true,
    };
    let mut indent = " ".repeat(indent_idx.max(0) as usize);
    a.push(match name {
        Some(n) => format!("{} = {{", wrap_name(&indent, n)),
        None => format!("{indent}{{"),
    });
    let close = if level == 0 { "}\n" } else { "},\n" };
    if is_empty {
        a.push(close.into());
        return;
    }
    a.last_mut().unwrap().push('\n');
    let orig_indent = indent.clone();
    if indent_idx >= 0 {
        indent_idx += 2;
        indent = " ".repeat(indent_idx as usize);
    }
    let is_array = entries.iter().all(|(k, v)| k.is_none() && !matches!(v, Val::List(_) | Val::Map(_)));
    if is_array {
        // shortcut: no wrapping of long arrays at TermWidth, add it if propT ever holds long arrays.
        a.push(indent.clone());
        for (i, (_, v)) in entries.iter().enumerate() {
            a.push(nsformat(v));
            a.push(if i + 1 < entries.len() { ", ".into() } else { ",\n".into() });
        }
    } else {
        for (k, v) in entries {
            if matches!(v, Val::List(_) | Val::Map(_)) {
                tbl_helper(indent_idx, k, v, a, level + 1);
            } else {
                a.push(match k {
                    Some(k) => format!("{} = ", wrap_name(&indent, k)),
                    None => indent.clone(),
                });
                a.push(nsformat(v));
                a.push(",\n".into());
            }
        }
    }
    a.push(format!("{orig_indent}{close}"));
}

fn wrap_name(indent: &str, name: &str) -> String {
    const KW: [&str; 23] = [
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not",
        "or", "repeat", "return", "then", "true", "until", "while", "", " ",
    ];
    let odd = name.chars().any(|c| !(c.is_ascii_alphanumeric() || c == '_'));
    if odd || KW.contains(&name) || name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{indent}[\"{name}\"]")
    } else {
        format!("{indent}{name}")
    }
}

/// `l_nsformat`.
fn nsformat(v: &Val) -> String {
    let Val::Str(x) = v else { return tostring(v) };
    let brackets = x.contains('[') || x.contains(']');
    if brackets || x.contains('\n') || x.contains('"') {
        for i in if brackets { 1 } else { 0 }..9 {
            let eq = "=".repeat(i);
            let (l, r) = (format!("[{eq}["), format!("]{eq}]"));
            if !x.contains(&l) && !x.contains(&r) {
                return format!("{l}{x}{r}");
            }
        }
        format!("[[{x}]]") // Lua raises an error here.
    } else {
        format!("\"{}\"", x.replace('\\', "\\\\"))
    }
}

/// `json.encode` from tools/json.lua, with sorted object keys.
fn json(v: &Val) -> String {
    match v {
        Val::Nil => "null".into(),
        Val::Str(x) => {
            let mut o = String::from("\"");
            for c in x.chars() {
                match c {
                    '"' => o += "\\\"",
                    '\\' => o += "\\\\",
                    '/' => o += "\\/",
                    '\u{8}' => o += "\\b",
                    '\u{c}' => o += "\\f",
                    '\n' => o += "\\n",
                    '\r' => o += "\\r",
                    '\t' => o += "\\t",
                    _ => o.push(c),
                }
            }
            o + "\""
        }
        Val::List(l) => format!("[{}]", l.iter().map(json).collect::<Vec<_>>().join(",")),
        Val::Map(m) if m.is_empty() => "[]".into(),
        Val::Map(m) => {
            let mut m: Vec<&(String, Val)> = m.iter().collect();
            m.sort_by(|a, b| a.0.cmp(&b.0));
            let parts: Vec<String> = m.iter().map(|(k, v)| format!("{}:{}", json(&s(k)), json(v))).collect();
            format!("{{{}}}", parts.join(","))
        }
        _ => tostring(v),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_format_matches_lua51() {
        for (x, want) in [(86400.0, "86400"), (3600.5, "3600.5"), (0.1 + 0.2, "0.3"), (1e14, "1e+14"), (-2.0, "-2"), (1e-5, "1e-05")] {
            assert_eq!(fmt_num(x), want);
        }
    }

    #[test]
    fn serialize_list_like_cosmic() {
        let v = Val::List(vec![s("%.version[-._].*"), s("a\\b")]);
        assert_eq!(serialize_tbl(None, &v, false).replace('\n', ""), "{[=[%.version[-._].*]=], \"a\\\\b\",}");
    }
}
