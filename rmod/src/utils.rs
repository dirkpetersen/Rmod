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

use crate::lval::{LKey, LTbl, LVal};
use crate::main_control::MRef;
use crate::modfuncs::ArgT;
use crate::tools::file_ops::{access_r, access_rx, barefilename, find_in_path, is_dir, is_file, path_join};
use crate::tools::lua_pattern::find;
use crate::tools::string_utils::{escape, split, trim};
use crate::tools::{cosmic, dbg};
use crate::var::setenv_posix;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

thread_local! {
    /// s_indentString of ShowCmdStr & co (s_indentLevel*2 blanks).
    static S_INDENT_LEVEL: Cell<i64> = const { Cell::new(0) };
    /// s_haveWarnings
    static S_HAVE_WARNINGS: Cell<bool> = const { Cell::new(false) };
    /// s_status
    static S_STATUS: Cell<bool> = const { Cell::new(false) };
    /// s_checkSyntaxMode
    static S_CHECK_SYNTAX_MODE: Cell<bool> = const { Cell::new(false) };
    /// global adminA (filled once by readAdmin)
    static ADMIN_A: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// s_envT / s_clrEnvT of save_set_env
    static S_ENV_T: RefCell<BTreeMap<String, Option<String>>> = const { RefCell::new(BTreeMap::new()) };
    static S_CLR_ENV_T: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn indent_string() -> String {
    " ".repeat((S_INDENT_LEVEL.with(|c| c.get()) * 2).max(0) as usize)
}

/// `buildMsg(width, argA)`: join args, wrapping to the terminal width.
pub fn build_msg(width: usize, arg_a: &[&str]) -> String {
    if arg_a.len() == 1 && arg_a[0].len() <= width {
        return arg_a[0].to_string();
    }
    let mut a: Vec<String> = Vec::new();
    let mut len = 0usize;
    for blk in arg_a {
        let mut block = blk.to_string();
        let mut done = false;
        while !done {
            let mut has_nl = false;
            let line = match block.find('\n') {
                Some(ja) => {
                    has_nl = true;
                    let l = block[..ja].to_string();
                    block = block[ja + 1..].to_string();
                    l
                }
                None => {
                    done = true;
                    block.clone()
                }
            };
            if !a.is_empty() && line.starts_with('"') && a.last().map(String::as_str) == Some(" ") {
                a.pop();
            }
            let mut rest = line.as_str();
            let blanks = line.len() - line.trim_start_matches(' ').len();
            if blanks > 0 {
                a.push(line[..blanks].to_string());
                len += blanks;
                rest = &line[blanks..];
            }
            for word in split(rest, " +") {
                let wlen = word.len();
                if wlen + len >= width {
                    // Lua: a[#a] = "\n" (replaces the last piece; on an empty a it sets a[0], which concat ignores)
                    if let Some(l) = a.last_mut() {
                        *l = "\n".into();
                    }
                    len = 0;
                }
                if wlen > 0 {
                    a.push(word);
                    a.push(" ".into());
                }
                len += wlen + 1;
            }
            if has_nl {
                if a.last().map(String::as_str) == Some(" ") {
                    *a.last_mut().unwrap() = "\n".into();
                } else {
                    a.push("\n".into());
                }
                len = 0;
            }
            if a.last().map(String::as_str) == Some(" ") {
                a.pop();
            }
            let last = a.last().map(|s| s.chars().last().unwrap_or(' ')).unwrap_or(' ');
            if last != '"' && last != '\n' {
                a.push(" ".into());
            }
        }
    }
    a.concat()
}

/// `build_fullName(sn, version)`
pub fn build_full_name(sn: &str, version: Option<&str>) -> String {
    match version {
        Some(v) => format!("{sn}/{v}"),
        None => sn.to_string(),
    }
}

/// `build_MT_envT(vstr)`: base64 MT split into `_ModuleTableNNN_` vars and `_ModuleTable_Sz_`.
pub fn build_mt_env_t(vstr: &str) -> BTreeMap<String, String> {
    let vv = crate::tools::base64::encode64(vstr);
    let blk_sz = 512;
    let nblks = if vv.is_empty() { 0 } else { (vv.len() - 1) / blk_sz + 1 };
    let mut t = BTreeMap::new();
    for i in 0..nblks {
        let is = i * blk_sz;
        t.insert(format!("_ModuleTable{:03}_", i + 1), vv[is..(is + blk_sz).min(vv.len())].to_string());
    }
    t.insert("_ModuleTable_Sz_".into(), nblks.to_string());
    t
}

fn lmod_error(kv: &[(&str, LVal)]) {
    crate::main_control::mcp().error(&crate::tools::i18n::msg_args(kv));
}

/// `findLuaProg()`: LmodError when no lua found.
pub fn find_lua_prog() -> String {
    let (luaprog, found) = find_in_path(Some("lua"), None);
    if !found {
        lmod_error(&[("msg", "e_Failed_2_Find".into()), ("name", "lua".into())]);
    }
    luaprog
}

/// `colorizePropA(style, mt, modT, mrc, propT, legendT, forbiddenT)`.
/// modT has fullName, sn, fn (and mpath); `orig_user_name` is modT.origUserName.
/// legendT gets prop key -> description.
#[allow(clippy::too_many_arguments)]
pub fn colorize_prop_a(
    style: &str,
    mt: &crate::mt::MT,
    mod_t: &crate::mrc::ModT,
    orig_user_name: Option<&str>,
    mrc: &crate::mrc::MRC,
    prop_t: Option<&LTbl>,
    legend_t: &mut BTreeMap<String, String>,
    forbidden_t: Option<&crate::mrc::ForbiddenT>,
) -> Vec<String> {
    use crate::colorize::colorize;
    dbg::start(&["colorizePropA(style, mt, modT, mrc, propT, legendT)"]);
    let rc = crate::read_lmodrc::ReadLmodRC::singleton();
    let prop_display_t = rc.borrow().prop_t().clone();
    let i18n = |k: &str| crate::tools::i18n::i18n(k, &LTbl::new()).unwrap_or_default();
    let mut p_a: Vec<String> = Vec::new();
    let result_t = mrc.is_visible(mod_t);
    let kind = result_t.module_kind_t.kind.as_str();
    let is_virtual_load = orig_user_name.is_some() && kind == "hidden" && !crate::mrc::MRC::show_hidden();
    let mut module_name = if is_virtual_load {
        let n = orig_user_name.unwrap_or_default().to_string();
        if style != "terse" {
            let args = crate::lua::sandbox::with_lua(|lua| {
                [lua.create_string(&n).map(omnilua::Value::String), lua.create_string(&mod_t.sn).map(omnilua::Value::String)]
                    .into_iter()
                    .collect::<omnilua::Result<Vec<_>>>()
            })
            .unwrap_or_default();
            crate::hook::apply("colorize_fullName", &args).first().and_then(crate::lua::bridge::to_string_opt).unwrap_or(n)
        } else {
            n
        }
    } else {
        let entry = crate::mt::ListEntry {
            sn: mod_t.sn.clone(),
            full_name: mod_t.full_name.clone(),
            fn_: mod_t.fn_.clone().unwrap_or_default(),
            orig_user_name: orig_user_name.map(String::from),
            ..Default::default()
        };
        mt.name_w_possible_alias(&entry, "full")
    };
    if !is_virtual_load && kind != "normal" {
        let (h, msg) = if kind == "soft" { ("s", "Hidden_softM") } else { ("H", "HiddenM") };
        module_name = colorize(Some("hidden"), &mod_t.full_name);
        p_a.push(h.into());
        legend_t.insert(h.into(), i18n(msg));
        if result_t.module_kind_t.hidden_loaded {
            p_a.push("HL".into());
            legend_t.insert("HL".into(), i18n("HiddenLoadM"));
        }
    }
    let state = forbidden_t.map(|f| f.forbidden_state.as_str());
    if state == Some("forbid") {
        module_name = colorize(Some("forbid"), &mod_t.full_name);
        p_a.push("F".into());
        legend_t.insert("F".into(), i18n("ForbiddenM"));
    }
    if state == Some("nearly") {
        module_name = colorize(Some("nearly"), &mod_t.full_name);
        p_a.push("NF".into());
        legend_t.insert("NF".into(), i18n("NearlyForbiddenM"));
    }
    let mut result_a = vec![module_name];
    let empty = LTbl::new();
    let prop_t = prop_t.unwrap_or(&empty);
    for (kk, vv) in &prop_display_t {
        let mut result = String::new();
        let mut color: Option<String> = None;
        let key = match kk {
            LKey::Str(s) => LKey::Str(s.clone()),
            k => k.clone(),
        };
        if let Some(LVal::Tbl(t)) = prop_t.get(&key) {
            let prop_a: Vec<String> = t.keys().map(lkey_str).collect(); // BTreeMap keys: already sorted
            let n = prop_a.join(":");
            let entry = vv.as_tbl().and_then(|v| v.get(&"displayT".into())).and_then(LVal::as_tbl).and_then(|d| d.get(&n.as_str().into())).and_then(LVal::as_tbl);
            if let Some(e) = entry {
                let get = |k: &str| e.get(&k.into()).map(LVal::to_lua_string);
                result = get(style).unwrap_or_default();
                if result.len() >= 2 && result.starts_with('(') && result.ends_with(')') {
                    result = result[1..result.len() - 1].to_string();
                }
                color = get("color");
                let k = colorize(color.as_deref(), &result);
                legend_t.insert(k, get("doc").unwrap_or_default());
                if e.get(&"full_color".into()).is_some_and(LVal::truthy) {
                    result_a[0] = colorize(color.as_deref(), &result_a[0]);
                }
            }
        }
        let s = colorize(color.as_deref(), &result);
        if !result.is_empty() {
            p_a.push(s);
        }
    }
    if !p_a.is_empty() {
        result_a.push(p_a.join(","));
    }
    dbg::fini("colorizePropA");
    result_a
}

fn lkey_str(k: &LKey) -> String {
    match k {
        LKey::Str(s) => s.clone(),
        LKey::Int(i) => i.to_string(),
        LKey::Bool(b) => b.to_string(),
    }
}

/// `expert()`: LMOD_EXPERT is set (cached).
pub fn expert() -> bool {
    thread_local!(static E: Cell<Option<bool>> = const { Cell::new(None) });
    E.with(|e| {
        // Lua caches only a set value (`__expert == false` re-reads).
        if e.get() != Some(true) {
            e.set(Some(std::env::var_os("LMOD_EXPERT").is_some()));
        }
        e.get().unwrap()
    })
}

/// `extractFullName(mpath, file)`: strip mpath and `.lua`.
pub fn extract_full_name(mpath: &str, file: &str) -> String {
    let s = gsub(file, &format!("^{}/+", escape(mpath)), "");
    gsub(&s, "%.lua$", "")
}

/// `extractVersion(fullName, sn)`: None when fullName == sn.
pub fn extract_version(full_name: &str, sn: &str) -> Option<String> {
    let v = gsub(full_name, &format!("^{}/?", escape(sn)), "");
    (!v.is_empty()).then_some(v)
}

/// `stripHidePrefixFromFullName(fullName)`: drop one leading '.' per segment.
pub fn strip_hide_prefix_from_full_name(full_name: &str) -> String {
    full_name.split('/').filter(|s| !s.is_empty()).map(|s| s.strip_prefix('.').unwrap_or(s)).collect::<Vec<_>>().join("/")
}

/// `versionPrefixMatch(reqVersion, loadedVersion)`: "1" matches "1.0", not "10".
pub fn version_prefix_match(req_version: Option<&str>, loaded_version: Option<&str>) -> bool {
    let (Some(req), Some(loaded)) = (req_version, loaded_version) else { return false };
    if loaded == req {
        return true;
    }
    if !loaded.as_bytes().starts_with(req.as_bytes()) {
        return false;
    }
    loaded.as_bytes().get(req.len()) == Some(&b'.')
}

/// `findAdminFn()` -> (adminFn, "yes"/"no" readable).
pub fn find_admin_fn() -> (String, String) {
    let admin_fn = cosmic::value("LMOD_ADMIN_FILE").unwrap_or_default();
    let readable = if access_r(&admin_fn) { "yes" } else { "no" };
    (admin_fn, readable.to_string())
}

/// `readAdmin()`: the global `adminA`, read once: (module pattern, message) pairs.
pub fn read_admin() -> Vec<(String, String)> {
    if let Some(a) = ADMIN_A.with(|a| (!a.borrow().is_empty()).then(|| a.borrow().clone())) {
        return a;
    }
    let mut admin_a = vec![("%%_foo_%%".to_string(), "bar".to_string())];
    if let Ok(whole) = std::fs::read_to_string(find_admin_fn().0) {
        let whole = whole + "\n";
        let mut state_value = false;
        let mut key_a: Vec<String> = Vec::new();
        let mut a: Vec<String> = Vec::new();
        for line in split(&whole, "\n") {
            let v = gsub(&line, "^%s+$", "");
            if find(&v, "^%s*#", 1, false).is_some() {
                continue;
            } else if find(&v, "^%s*$", 1, false).is_some() {
                if state_value {
                    let value = a.concat();
                    admin_a.extend(key_a.iter().map(|k| (k.clone(), value.clone())));
                    a.clear();
                    key_a.clear();
                    state_value = false;
                }
            } else if state_value {
                a.push(v + "\n");
            } else if let Some(i) = v.find(':') {
                for key in split(&trim(&v[..i]), "|") {
                    key_a.push(trim(&key));
                }
                let s = &v[i + 1..];
                if !s.is_empty() {
                    a.push(s.to_string());
                }
                state_value = true;
            }
        }
    }
    ADMIN_A.with(|a| *a.borrow_mut() = admin_a.clone());
    admin_a
}

/// `getMT()`: decoded `_ModuleTable*_` env vars, None when absent.
pub fn get_mt() -> Option<String> {
    let mt_sz: usize = std::env::var("_ModuleTable_Sz_").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(usize::MAX);
    let mut a = Vec::new();
    for i in 1..=mt_sz {
        match std::env::var(format!("_ModuleTable{i:03}_")) {
            Ok(v) => a.push(v),
            Err(_) => break,
        }
    }
    (!a.is_empty()).then(|| crate::tools::base64::decode64(&a.concat()))
}

/// `getModuleRCT(remove_MRC_home)` -> [(file, "s"|"u")] in weight order.
pub fn get_module_rc_t(remove_mrc_home: bool) -> Vec<(String, String)> {
    dbg::start(&["getModuleRCT(remove_MRC_home: ", &remove_mrc_home.to_string(), ")"]);
    const IGNORE: [&str; 4] = ["^.*~", "^#.*", "^%.#.*", "^%..*%.swp"];
    let home = std::env::var("HOME").unwrap_or_default();
    let mut out = Vec::new();
    if let Some(mrc_system) = cosmic::value("LMOD_MODULERC") {
        let mut a = Vec::new();
        for n in split(&mrc_system, ":") {
            if is_dir(&n) && access_rx(&n) {
                let names = [".".to_string(), "..".to_string()]
                    .into_iter()
                    .chain(std::fs::read_dir(&n).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()));
                for f in names {
                    if IGNORE.iter().any(|p| find(&f, p, 1, false).is_some()) {
                        continue;
                    }
                    let full = path_join(&[&n, &f]);
                    if is_file(&full) && access_r(&full) {
                        a.push(full);
                    }
                }
            } else if is_file(&n) && access_r(&n) {
                a.push(n);
            }
        }
        out.extend(a.into_iter().rev().map(|f| (f, "s".to_string())));
    }
    if !remove_mrc_home {
        let (home_lua, home_rc) = (path_join(&[&home, ".modulerc.lua"]), path_join(&[&home, ".modulerc"]));
        if is_file(&home_lua) && access_r(&home_lua) {
            out.push((home_lua, "u".into()));
        } else if is_file(&home_rc) && access_r(&home_rc) {
            out.push((home_rc, "u".into()));
        }
    }
    dbg::fini("getModuleRCT");
    out
}

/// `isMarked(wV)`: the char after the last '/' is >= '^'.
pub fn is_marked(w_v: &str) -> bool {
    let j = w_v.rfind('/').map(|i| i + 1).unwrap_or(0);
    w_v.as_bytes().get(j).is_some_and(|c| *c >= b'^')
}

/// `length(s)`: string length without ANSI color codes.
pub fn length(s: &str) -> usize {
    gsub(s, "\x1b[^m]+m", "").len()
}

/// `paired2pathT(path)`: "a:1:b:2" -> {a=1, b=2}.
pub fn paired2path_t(path: Option<&str>) -> BTreeMap<String, i64> {
    let mut t = BTreeMap::new();
    let Some(path) = path else { return t };
    let mut left: Option<String> = None;
    for v in split(path, "[;:]") {
        match left.take() {
            None => left = Some(v),
            Some(l) => {
                match v.trim().parse::<f64>() {
                    Ok(n) => t.insert(l, n as i64),
                    Err(_) => t.remove(&l),
                };
            }
        }
    }
    t
}

/// `regular_cmp(x, y)`: x.pV < y.pV.
pub fn regular_cmp(x_pv: &str, y_pv: &str) -> bool {
    x_pv < y_pv
}

/// `case_independent_cmp(x, y)` on pV.
pub fn case_independent_cmp(x_pv: &str, y_pv: &str) -> bool {
    let (xl, yl) = (x_pv.to_lowercase(), y_pv.to_lowercase());
    if xl == yl {
        x_pv < y_pv
    } else {
        xl < yl
    }
}

fn l_sanizatize_tbl(replace_a: &[(String, String)], in_t: &LTbl, out_t: &mut LTbl) {
    for (k, v) in in_t {
        let mut key = k.clone();
        if let LKey::Str(s) = &key {
            let mut s = s.clone();
            for (s1, s2) in replace_a {
                s = gsub(&s, s1, s2);
            }
            key = LKey::Str(s);
        }
        if matches!(&key, LKey::Str(s) if s.starts_with("__")) {
            out_t.remove(&key);
        } else if let LVal::Tbl(t) = v {
            let mut o = LTbl::new();
            l_sanizatize_tbl(replace_a, t, &mut o);
            out_t.insert(key, LVal::Tbl(o));
        } else if let LVal::Str(s) = v {
            let mut s = s.clone();
            for (s1, s2) in replace_a {
                s = gsub(&s, s1, s2);
            }
            out_t.insert(key, LVal::Str(s));
        } else {
            out_t.insert(key, v.clone());
        }
    }
}

/// `sanizatizeTbl(rplmntA, inT, outT)`: replace strings in keys and values,
/// drop keys starting with "__".
pub fn sanizatize_tbl(rplmnt_a: &[(String, String)], in_t: &LTbl, out_t: &mut LTbl) {
    let replace_a: Vec<(String, String)> = rplmnt_a.iter().map(|(a, b)| (escape(a), b.clone())).collect();
    l_sanizatize_tbl(&replace_a, in_t, out_t);
}

/// `setenv_lmod_version()`: LMOD_VERSION*, ModuleTool, ModuleToolVersion.
pub fn setenv_lmod_version() {
    let version_str = crate::version::tag();
    setenv_posix("LMOD_VERSION", Some(version_str));
    let num_a = split(version_str, "%.");
    for (i, n) in ["LMOD_VERSION_MAJOR", "LMOD_VERSION_MINOR", "LMOD_VERSION_SUBMINOR"].iter().enumerate() {
        setenv_posix(n, Some(num_a.get(i).map(String::as_str).unwrap_or("0")));
    }
    setenv_posix("ModuleTool", Some("Lmod"));
    setenv_posix("ModuleToolVersion", Some(version_str));
}

/// `ShowCmdA(name, mA)`: `name(mA[1]:show(),...)\n`.
pub fn show_cmd_a(name: &str, m_a: &[MRef]) -> String {
    let a: Vec<String> = m_a.iter().map(|m| m.borrow_mut().show()).collect();
    format!("{name}({})\n", a.join(","))
}

/// `s_indent(i)`: change show indent level by i.
pub fn s_indent(i: i64) {
    S_INDENT_LEVEL.with(|c| c.set(c.get() + i));
}

/// `ShowCmdStr(name, argT)`: positional args quoted (booleans bare).
pub fn show_cmd_str(name: &str, arg_t: &ArgT) -> String {
    dbg::start(&["ShowCmdStr(", name, ", ...)"]);
    let a: Vec<String> = arg_t
        .pos
        .iter()
        .flatten()
        .map(|v| match v {
            LVal::Bool(b) => b.to_string(),
            v => format!("\"{}\"", v.to_lua_string()),
        })
        .collect();
    dbg::fini("ShowCmdStr");
    format!("{}{name}({})\n", indent_string(), a.join(","))
}

/// `ShowCmdTbl(name, argT)`: name .. serializeTbl{tight} of argT.
pub fn show_cmd_tbl(name: &str, arg_t: &ArgT) -> String {
    use crate::tools::serialize_tbl::{serialize_tbl, Opts};
    dbg::start(&["ShowCmdTbl(", name, ", argT)"]);
    let mut ignore: std::collections::BTreeSet<String> = ["n", "kind"].iter().map(|s| s.to_string()).collect();
    if let Some(LVal::Tbl(m)) = arg_t.get("modeA") {
        if m.len() == 1 && m.get(&LKey::Int(1)) == Some(&LVal::Str("normal".into())) {
            ignore.insert("modeA".into());
        }
    }
    let o = Opts { ignore_keys: ignore.into_iter().collect(), dsply_num_string: true, tight: true, ..Default::default() };
    let s = name.to_string() + &serialize_tbl(&o, &LVal::Tbl(arg_t.to_ltbl()));
    dbg::fini("ShowCmdTbl");
    format!("{}{s}\n", indent_string())
}

/// `ShowHelpStr(...)`: `help([[...]],[[...]])`.
pub fn show_help_str(arg_a: &[&str]) -> String {
    dbg::start(&["ShowHelpStr(...)"]);
    let ind = indent_string();
    let mut a = vec![format!("{ind}help([[")];
    for arg in arg_a {
        for line in split(arg, "\n") {
            a.push(line);
            a.push(format!("\n{ind}"));
        }
        *a.last_mut().unwrap() = format!("]],[[\n{ind}");
    }
    *a.last_mut().unwrap() = "]])\n".into();
    dbg::fini("ShowHelpStr");
    a.concat()
}

/// `decorateModule(name, resultT, forbiddenT)`: kind is
/// resultT.moduleKindT.kind, forbidden_state is forbiddenT.forbiddenState.
pub fn decorate_module(name: &str, kind: Option<&str>, forbidden_state: Option<&str>) -> String {
    let deco = |k: &str| -> &'static str {
        if cosmic::value("LMOD_TERSE_DECORATIONS").as_deref() != Some("yes") {
            return "";
        }
        match k {
            "hidden" | "soft" => " <H>",
            "forbid" => " <F>",
            "nearly" => " <NF>",
            _ => "",
        }
    };
    format!("{name}{}{}", deco(kind.unwrap_or("normal")), deco(forbidden_state.unwrap_or("normal")))
}

/// `UUIDString(epoch)`: "YYYY_MM_DD_hh_mm_ss-<uuid>".
pub fn uuid_string(epoch: f64) -> String {
    use crate::tools::capture::capture;
    // shortcut: local time via date(1) instead of os.date("*t"); no time crate.
    let uuid_date = capture(&format!("date -d @{} +%Y_%m_%d_%H_%M_%S", epoch.floor() as i64), None).0.trim_end().to_string();
    let uuid_str = if find_in_path(Some("uuidgen"), None).1 {
        let s = capture("uuidgen", None).0;
        s[..s.len().saturating_sub(1)].to_string()
    } else {
        match std::fs::read_to_string("/proc/sys/kernel/random/uuid") {
            Ok(s) => s[..s.len().saturating_sub(1)].to_string(),
            Err(_) => {
                lmod_error(&[("msg", "e_No_UUID".into())]);
                String::new()
            }
        }
    };
    format!("{uuid_date}-{uuid_str}")
}

/// `activateWarning()`
pub fn activate_warning() {
    S_HAVE_WARNINGS.with(|c| c.set(true));
}

/// `deactivateWarning()`
pub fn deactivate_warning() {
    S_HAVE_WARNINGS.with(|c| c.set(false));
}

/// `haveWarnings()`
pub fn have_warnings() -> bool {
    S_HAVE_WARNINGS.with(|c| c.get())
}

/// `setStatusFlag()`
pub fn set_status_flag() {
    dbg::print(&["setting status flag\n"]);
    S_STATUS.with(|c| c.set(true));
}

/// `getStatusFlag()`
pub fn get_status_flag() -> bool {
    S_STATUS.with(|c| c.get())
}

/// Global `runTCLprog(TCLprog, tcl_args)` -> (output, success); tclsh shell-out.
pub fn run_tcl_prog(tcl_prog: &str, tcl_args: &str) -> (String, bool) {
    let cmd = [cosmic::value("LMOD_TCLSH").unwrap_or_else(|| "tclsh".into()), tcl_prog.to_string(), tcl_args.to_string()].join(" ");
    crate::tools::capture::capture(&cmd, None)
}

/// `usingFastTCLInterp()`: always "no" (no built-in tcl2lua in Rmod).
pub fn using_fast_tcl_interp() -> &'static str {
    "no"
}

/// Global `accept_fn(fn)`: false for non-.lua files when LMOD_ALLOW_TCL_MFILES=no.
pub fn accept_fn(fname: &str) -> bool {
    cosmic::value("LMOD_ALLOW_TCL_MFILES").as_deref() != Some("no") || fname.ends_with(".lua")
}

/// Global `epoch()`: seconds since 1970 with microseconds.
pub fn epoch() -> f64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    d.as_secs() as f64 + d.subsec_micros() as f64 * 1.0e-6
}

/// `setSyntaxMode(state)`
pub fn set_syntax_mode(state: bool) {
    S_CHECK_SYNTAX_MODE.with(|c| c.set(state));
}

/// `checkSyntaxMode()`
pub fn check_syntax_mode() -> bool {
    S_CHECK_SYNTAX_MODE.with(|c| c.get())
}

/// Global `QuarantineT`: env var names from LMOD_QUARANTINE_VARS.
pub fn is_quarantined(name: &str) -> bool {
    let v = std::env::var("LMOD_QUARANTINE_VARS").ok();
    v.is_some() && path2path_a(v.as_deref(), ":", false).iter().any(|q| q == name)
}

/// `save_set_env(name, value)`: setenv, remember the old value for reset_env.
pub fn save_set_env(name: &str, value: &str) {
    let old_v = std::env::var(name).ok();
    let known = S_ENV_T.with(|e| e.borrow().get(name).is_some_and(|v| v.is_some()));
    if old_v.is_none() && !known {
        S_CLR_ENV_T.with(|c| c.borrow_mut().push(name.to_string()));
    } else {
        S_ENV_T.with(|e| e.borrow_mut().insert(name.to_string(), old_v));
    }
    setenv_posix(name, Some(value));
}

/// `reset_env()`: undo all save_set_env calls.
pub fn reset_env() {
    for (k, v) in S_ENV_T.with(|e| std::mem::take(&mut *e.borrow_mut())) {
        setenv_posix(&k, v.as_deref());
    }
    for k in S_CLR_ENV_T.with(|c| std::mem::take(&mut *c.borrow_mut())) {
        setenv_posix(&k, None);
    }
}

/// `mergeEnvVars(...)`: join with ':', squeeze and trim colons.
pub fn merge_env_vars(arg_a: &[&str]) -> String {
    let env = arg_a.join(":");
    gsub(&gsub(&gsub(&env, "^:+", ""), ":+$", ""), "::+", ":")
}

/// The text of a Lua file as `loadfile` sees it: a first line starting with '#' is skipped
/// (its newline is kept so line numbers stay right).
pub fn read_lua_file(fname: &str) -> std::io::Result<Vec<u8>> {
    let mut code = std::fs::read(fname)?;
    if code.first() == Some(&b'#') {
        let end = code.iter().position(|c| *c == b'\n').unwrap_or(code.len());
        code.drain(..end);
    }
    Ok(code)
}

/// Run a Lua file in the VM globals (`assert(loadfile(fn))()`); an error ends rmod.
pub fn run_lua_file(lua: &omnilua::Lua, fname: &str) {
    let r = read_lua_file(fname).map_err(|e| e.to_string()).and_then(|code| lua.load(code).set_name(format!("@{fname}")).exec().map_err(|e| e.to_string()));
    if let Err(e) = r {
        eprintln!("{e}");
        os_exit(1);
    }
}

fn require(lua: &omnilua::Lua, name: &str) {
    if let Err(e) = lua.load(format!("require({name:?})")).exec() {
        eprintln!("{e}");
        os_exit(1);
    }
}

/// `initialize_lmod()`: version env vars, StandardPackage, site packages,
/// lmod_config.lua, i18n, cosmic-driven globals, colorize.
/// (runTCLprog, accept_fn, allow_dups and prepend_order read cosmic on each call.)
pub fn initialize_lmod() {
    use crate::lua::sandbox::with_lua;
    setenv_lmod_version();
    cosmic::with(|c| c.set_key("StdPkg"));
    with_lua(|lua| require(lua, "StandardPackage"));
    if let Some(prepend) = cosmic::value("LMOD_SITEPACKAGE_PREPEND") {
        for (icnt, f) in split(&prepend, ":").iter().enumerate() {
            if is_file(f) {
                cosmic::with(|c| c.set_key(&format!("S{}", icnt + 1)));
                with_lua(|lua| run_lua_file(lua, f));
            }
        }
    }
    let config_dir = cosmic::value("LMOD_CONFIG_DIR").unwrap_or_default();
    let f = path_join(&[&config_dir, "lmod_config.lua"]);
    if is_file(&f) {
        with_lua(|lua| run_lua_file(lua, &f));
        cosmic::assign("LMOD_CONFIG_LOCATION", Some(f));
    }
    cosmic::with(|c| c.set_key("lmod_cfg"));
    crate::tools::i18n::build_i18n_messages();

    // Lmod's package.path starts with its own src/ (where the default SitePackage.lua lives).
    let lmod_path = merge_env_vars(&[&cosmic::value("LMOD_PACKAGE_PATH").unwrap_or_default(), &config_dir]);
    with_lua(|lua| -> omnilua::Result<()> {
        let package: omnilua::Table = lua.globals().get("package")?;
        let mut ppath = format!("{}/?.lua;{}", crate::my_globals::cmd_dir(), package.get::<_, String>("path")?);
        if !lmod_path.is_empty() {
            for my_path in split(&lmod_path, ":") {
                let p = gsub(&(my_path + "/"), "//+", "/");
                ppath = format!("{p}?.lua;{p}?/init.lua;{ppath}");
            }
        }
        package.set("path", ppath)
    })
    .expect("set package.path");
    let loc_site_pkg = locate_pkg("SitePackage");
    cosmic::assign("LMOD_SITEPACKAGE_LOCATION", loc_site_pkg);
    cosmic::with(|c| c.set_key("SitePkg"));
    with_lua(|lua| require(lua, "SitePackage"));
    cosmic::with(|c| c.set_key("Other"));
    crate::colorize::colorize_init();
    if cosmic::value("LMOD_TMOD_PATH_RULE").as_deref() == Some("yes") {
        cosmic::assign("LMOD_DUPLICATE_PATHS", Some("no".into()));
    }
    let ignore_cache = cosmic::value("LMOD_IGNORE_CACHE").as_deref() == Some("yes");
    let cached_loads = cosmic::value("LMOD_CACHED_LOADS");
    cosmic::assign("LMOD_CACHED_LOADS", if ignore_cache { Some("no".into()) } else { cached_loads });
}

/// `dynamic_shell(shellNm)` -> (shell name, success).
pub fn dynamic_shell(shell_nm: &str) -> (String, bool) {
    use crate::shells::base_shell::is_valid;
    use crate::tools::capture::capture;
    if shell_nm != "shell" {
        if is_valid(shell_nm).is_some() {
            return (shell_nm.to_string(), true);
        }
        return (dynamic_shell_ppid(), false);
    }
    fn dynamic_shell_ppid() -> String {
        let ppid = std::os::unix::process::parent_id();
        let fname = format!("/proc/{ppid}/exe");
        if is_file(&fname) {
            let n = match std::fs::read_link(&fname) {
                Ok(p) => p.to_string_lossy().into_owned(),
                Err(_) => gsub(&capture(&format!("readlink {fname}"), None).0, "%s+$", ""),
            };
            let n = barefilename(&n);
            if is_valid(&n).is_some() {
                return n;
            }
        }
        let n = capture(&format!("ps -p {ppid} -ocomm="), None).0;
        let n = barefilename(&gsub(&gsub(&n, "^%-", ""), "%s+$", ""));
        if is_valid(&n).is_some() {
            n
        } else {
            "bash".into() // If "n" is not a valid shell assume bash.
        }
    }
    (dynamic_shell_ppid(), true)
}

/// `locatePkg(pkg)`: realpath of `<pkg>.lua` on the Lua package.path.
pub fn locate_pkg(pkg: &str) -> Option<String> {
    let path: String = crate::lua::sandbox::with_lua(|lua| lua.load("return package.path").eval()).unwrap_or_default();
    split(&path, ";")
        .into_iter()
        .map(|p| p.replace('?', pkg))
        .find(|s| is_file(s))
        .and_then(|s| std::fs::canonicalize(s).ok())
        .map(|p| p.to_string_lossy().into_owned())
}

/// `wrap_kind(kind, name)`: "kind<name>".
pub fn wrap_kind(kind: &str, name: &str) -> String {
    format!("{kind}<{name}>")
}

/// `unwrap_kind(kind, name)`: inner name of "kind<name>".
pub fn unwrap_kind(kind: &str, name: &str) -> Option<String> {
    find(name, &format!("{kind}<([^<]*)>"), 1, false).and_then(|(_, _, caps)| caps.first().map(|c| c.as_str()))
}

/// `lastErrorVarName()`
pub fn last_error_var_name() -> &'static str {
    "__LMOD_LAST_ERROR"
}

use crate::tools::lua_pattern::gsub;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_helpers_match_lua() {
        assert_eq!(build_full_name("gcc", Some("9")), "gcc/9");
        assert_eq!(extract_full_name("/a/mf", "/a/mf//gcc/9.lua"), "gcc/9");
        assert_eq!(extract_version("gcc/9", "gcc"), Some("9".into()));
        assert_eq!(extract_version("gcc", "gcc"), None);
        assert_eq!(strip_hide_prefix_from_full_name(".a/.1.0"), "a/1.0");
        assert!(version_prefix_match(Some("1"), Some("1.0")) && !version_prefix_match(Some("1"), Some("10")));
        assert!(is_marked("gcc/^00001") && !is_marked("gcc/000001"));
        assert_eq!(length("\x1b[1;31mab\x1b[0m"), 2);
        assert_eq!(paired2path_t(Some("a:1;b:2")), BTreeMap::from([("a".into(), 1), ("b".into(), 2)]));
        assert_eq!(merge_env_vars(&["", "a::b", ":"]), "a:b");
        assert_eq!(unwrap_kind("sticky", "sticky<gcc/9>"), Some("gcc/9".into()));
        assert!(case_independent_cmp("a", "B") && case_independent_cmp("A", "a") && !case_independent_cmp("B", "a"));
        let t = build_mt_env_t("x");
        assert_eq!(t["_ModuleTable_Sz_"], "1");
        assert_eq!(crate::tools::base64::decode64(&t["_ModuleTable001_"]), "x");
    }

    #[test]
    fn show_strings_match_lua() {
        // From Lua: ShowHelpStr("a\nb","c") and ShowCmdStr("setenv", {"A","1",true,n=3}).
        assert_eq!(show_help_str(&["a\nb", "c"]), "help([[a\nb]],[[\nc]])\n");
        assert_eq!(show_help_str(&[]), "]])\n");
        let a = ArgT { cmd_name: "setenv".into(), pos: vec![Some("A".into()), Some("1".into()), Some(LVal::Bool(true))], ..Default::default() };
        assert_eq!(show_cmd_str("setenv", &a), "setenv(\"A\",\"1\",true)\n");
    }

    #[test]
    fn build_msg_matches_lua() {
        // From Lua: buildMsg(20, {n=2, "Hello there, this is a long line", "and\nmore"}).
        assert_eq!(build_msg(20, &["Hello there, this is a long line", "and\nmore"]), "Hello there, this\nis a long line and\nmore ");
        assert_eq!(build_msg(80, &["short"]), "short");
    }

    #[test]
    fn sanitize() {
        let mut t = LTbl::new();
        t.insert("/x/y/k".into(), LVal::Str("/x/y/v".into()));
        t.insert("__hidden".into(), LVal::Int(1));
        let mut o = LTbl::new();
        sanizatize_tbl(&[("/x/y".into(), "ROOT".into())], &t, &mut o);
        assert_eq!(o.get(&"ROOT/k".into()), Some(&LVal::Str("ROOT/v".into())));
        assert_eq!(o.len(), 1);
    }
}
