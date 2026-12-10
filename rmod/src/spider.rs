//! Port of src/Spider.lua.
//!
//! spiderT, dbT, mpathMapT, providedByT, brokenT, kywdT are `LTbl`: they are
//! written as Lua cache files (serializeTbl) and read back.
//! Lua `pairs()` loops become sorted (`BTreeMap`) loops.

use crate::colorize::colorize;
use crate::hook;
use crate::load_module_file::{load_module_file, LoadArgs};
use crate::lua::bridge::{ltbl_to_table, to_string_opt};
use crate::lua::sandbox::{self, with_lua};
use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::main_control;
use crate::mname::{EntryT, MName};
use crate::modfuncs::ArgT;
use crate::module_a::ModuleA;
use crate::mrc::{ModT, VisibleResult, MRC};
use crate::mt::MT;
use crate::my_globals::LMOD_CACHE_VERSION;
use crate::options::{master_tbl, ModuleStackEntry};
use crate::parse_version::parse_version;
use crate::read_lmodrc::ReadLmodRC;
use crate::tools::banner::Banner;
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::{is_dir, path_regularize};
use crate::tools::i18n::{i18n, msg_args};
use crate::tools::lua_pattern::{find, gsub};
use crate::tools::string_utils::{case_independent, fill_words, split};
use crate::tools::term_width::term_width;
use crate::utils::{decorate_module, extract_version, reset_env, tracing_msg};
use omnilua::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Spider object: only state is the exact-match name (`__name`).
#[derive(Debug, Clone, Default)]
pub struct Spider {
    name: Option<String>,
}

// ---- small LTbl helpers ----

fn tget<'a>(t: &'a LTbl, k: &str) -> Option<&'a LTbl> {
    t.get(&k.into()).and_then(LVal::as_tbl)
}
fn sget<'a>(t: &'a LTbl, k: &str) -> Option<&'a str> {
    t.get(&k.into()).and_then(LVal::as_str)
}
fn truthy(t: &LTbl, k: &str) -> bool {
    t.get(&k.into()).is_some_and(LVal::truthy)
}
/// `next(t) ~= nil` for an optional table.
fn nonempty(t: Option<&LTbl>) -> bool {
    t.is_some_and(|t| !t.is_empty())
}
fn kstr(k: &LKey) -> String {
    match k {
        LKey::Str(s) => s.clone(),
        LKey::Int(i) => i.to_string(),
        LKey::Bool(b) => b.to_string(),
    }
}
/// Array part of a table as strings.
fn arr_s(t: &LTbl) -> Vec<String> {
    (1..=tbl_len(t) as i64).filter_map(|i| t.get(&LKey::Int(i)).map(LVal::to_lua_string)).collect()
}
/// Array part of a table as tables.
fn tbl_a(t: &LTbl) -> Vec<LTbl> {
    (1..=tbl_len(t) as i64).filter_map(|i| t.get(&LKey::Int(i)).and_then(LVal::as_tbl).cloned()).collect()
}
fn ifind(s: &str, pat: &str) -> bool {
    find(s, pat, 1, false).is_some()
}
fn msg(key: &str, kv: &[(&str, LVal)]) -> String {
    i18n(key, &msg_args(kv)).unwrap_or_default()
}
fn tw4() -> usize {
    term_width().saturating_sub(4)
}
fn border0() -> String {
    Banner::singleton().borrow_mut().border(0)
}
fn mod_t(full_name: &str, sn: &str, fn_: &str, mpath: Option<&str>) -> ModT {
    ModT {
        full_name: full_name.into(),
        sn: sn.into(),
        fn_: Some(fn_.into()),
        mpath: mpath.map(String::from),
        ..Default::default()
    }
}
fn is_visible(m: &ModT) -> VisibleResult {
    let mrc = MRC::singleton();
    let r = mrc.borrow().is_visible(m);
    r
}
fn v_is_visible(v: &LTbl, sn: &str, fn_: &str) -> VisibleResult {
    is_visible(&mod_t(sget(v, "fullName").unwrap_or(""), sn, fn_, sget(v, "mpath")))
}
/// `LmodSystemError{...}` = MainControl:error(...).
fn lmod_system_error(key: &str, kv: &[(&str, LVal)]) {
    let mut t = msg_args(kv);
    t.insert("msg".into(), key.into());
    main_control::error(&*main_control::mcp(), &t);
}
/// `LmodError{...}` = mcp:error(...).
fn lmod_error(key: &str, kv: &[(&str, LVal)]) {
    let mut t = msg_args(kv);
    t.insert("msg".into(), key.into());
    main_control::mcp().error(&t);
}
fn lua_tbl(t: &LTbl) -> Value {
    with_lua(|lua| Value::Table(ltbl_to_table(lua, t).expect("Lua table")))
}
/// First hook result as a string; nil and false give None.
fn hook_str(r: &[Value]) -> Option<String> {
    match r.first() {
        None | Some(Value::Nil) | Some(Value::Boolean(false)) => None,
        Some(v) => to_string_opt(v),
    }
}

// ---- moduleStack processing (globals processLPATH, ...) ----

/// l_process(kind, value)
fn l_process(kind: &str, value: &str) {
    let mt = master_tbl();
    let mut m = mt.borrow_mut();
    let Some(entry) = m.module_stack.last_mut() else { return };
    let mut a = tget(&entry.module_t, kind).cloned().unwrap_or_default();
    for my_path in split(value, ":") {
        a.insert(path_regularize(&my_path, false).into(), LVal::Int(1));
    }
    entry.module_t.insert(kind.into(), LVal::Tbl(a));
}

/// Global `processLPATH(value)`: record lib dir in the current moduleT.
pub fn process_lpath(value: &str) {
    l_process("lpathA", value)
}

/// Global `processPATH(value)`: record bin dir in the current moduleT.
pub fn process_path(value: &str) {
    l_process("pathA", value)
}

/// Global `processDIR(value)`: record dir in the current moduleT.
pub fn process_dir(value: &str) {
    l_process("dirA", value)
}

/// l_processNewModulePATH(path)
fn l_process_new_module_path(path: &str) {
    dbg::start(&["l_processNewModulePATH(path)"]);
    let mt = master_tbl();
    let mut m = mt.borrow_mut();
    let mpath_new = path_regularize(path, false);
    m.dir_stk.push(mpath_new.clone());
    let (mpath_old, full_name) = match m.module_stack.last() {
        Some(e) => (e.mpath.clone(), e.full_name.clone()),
        None => (String::new(), String::new()),
    };
    if mpath_new != mpath_old {
        let key: LKey = mpath_new.clone().into();
        let mut t = m.mpath_map_t.get(&key).and_then(LVal::as_tbl).cloned().unwrap_or_default();
        t.insert(full_name.into(), mpath_old.into());
        m.mpath_map_t.insert(key, LVal::Tbl(t));
        if let Some(e) = m.module_stack.last_mut() {
            e.module_t.insert("changeMPATH".into(), true.into());
        }
    }
    dbg::fini("l_processNewModulePATH");
}

/// Global `Spider_dynamic_mpath()`: mark current moduleT as changeMPATH.
pub fn spider_dynamic_mpath() {
    let mt = master_tbl();
    let mut m = mt.borrow_mut();
    if let Some(e) = m.module_stack.last_mut() {
        e.module_t.insert("changeMPATH".into(), true.into());
    }
}

/// Global `Spider_append_path(kind, t)`: kind is "prepend" or "append".
pub fn spider_append_path(kind: &str, t: &ArgT) {
    let name = t.str(1).unwrap_or_default();
    let value = t.str(2).unwrap_or_default();
    let start = || dbg::start(&[kind, "(\"", &name, "\" = \"", &value, "\")"]);
    match name.as_str() {
        "MODULEPATH" => {
            start();
            l_process_new_module_path(&value);
            dbg::fini(kind);
        }
        "PATH" => {
            start();
            if value != "." {
                process_path(&value);
            }
            dbg::fini(kind);
        }
        "LD_LIBRARY_PATH" | "CRAY_LD_LIBRARY_PATH" => {
            start();
            process_lpath(&value);
            dbg::fini(kind);
        }
        "PKG_CONFIG_PATH" => {
            if let Some((i, _, _)) = find(&value, "/lib/pkgconfig$", 1, false) {
                start();
                process_lpath(&value[..i + 3]);
                dbg::fini(kind);
            }
        }
        _ => {}
    }
}

// ---- findAllModules ----

/// l_loadMe(entryT, ...): evaluate one modulefile in spider mode. The
/// fileT entry `vv` is moved into moduleStack while the file runs.
fn l_load_me(entry_t: EntryT, full_name: &str, vv: &mut LTbl, mt: &mut MT, m_list: &str, mpath: &str, msg: &str) {
    let tracing = cosmic::value("LMOD_TRACING").unwrap_or_default();
    let fn_ = entry_t.fn_.clone();
    let sn = entry_t.sn.clone();
    {
        let m = master_tbl();
        let mut m = m.borrow_mut();
        let top = ModuleStackEntry {
            mpath: mpath.into(),
            sn: sn.clone(),
            full_name: full_name.into(),
            fn_: fn_.clone(),
            module_t: std::mem::take(vv),
        };
        match m.module_stack.last_mut() {
            Some(e) => *e = top,
            None => m.module_stack.push(top),
        }
    }
    let mut mname = MName::new_from_entry("entryT", entry_t);
    mt.add(&mut mname, "pending", None);
    if tracing == "yes" {
        tracing_msg(&[msg, full_name, " (fn: ", &fn_, ")"]);
    }
    load_module_file(&LoadArgs {
        file: fn_.clone(),
        shell: "bash".into(),
        m_list: Some(m_list.into()),
        help: true,
        report_err: false,
        forbidden_t: LTbl::new(),
    });
    let mut t = LTbl::new();
    t.insert("fn".into(), fn_.into());
    t.insert("modFullName".into(), full_name.into());
    t.insert("sn".into(), sn.clone().into());
    hook::apply("load_spider", &[lua_tbl(&t)]);
    // Lua shares moduleT with the stack entry, so the hook's add_property lands in vv too.
    *vv = master_tbl().borrow_mut().module_stack.last_mut().map(|e| std::mem::take(&mut e.module_t)).unwrap_or_default();
    mt.set_status(&sn, "active");
    reset_env();
}

/// l_findModules / l_findChangeMPATH_modules: `only_changed` selects the second.
fn l_find_modules(mpath: &str, mt: &mut MT, m_list: &str, sn: &str, v: &mut LTbl, only_changed: bool) {
    if let Some(LVal::Tbl(file_t)) = v.get_mut(&"fileT".into()) {
        for (k, vv) in file_t.iter_mut() {
            let Some(vv) = vv.as_tbl_mut() else { continue };
            if only_changed && vv.get(&"changeMPATH".into()) != Some(&LVal::Bool(true)) {
                continue;
            }
            let full_name = kstr(k);
            let version = extract_version(&full_name, sn);
            match &version {
                Some(ver) => vv.insert("Version".into(), ver.clone().into()),
                // extractVersion() returns false, not nil
                None => vv.insert("Version".into(), LVal::Bool(false)),
            };
            let entry_t = EntryT {
                sn: sn.into(),
                fn_: sget(vv, "fn").unwrap_or("").into(),
                version,
                user_name: full_name.clone(),
                wv: None,
            };
            let msg = if only_changed { "Spider Loading again: " } else { "Spider Loading:       " };
            l_load_me(entry_t, &full_name, vv, mt, m_list, mpath, msg);
        }
    }
    if let Some(LVal::Tbl(dir_t)) = v.get_mut(&"dirT".into()) {
        for vv in dir_t.values_mut() {
            if let Some(vv) = vv.as_tbl_mut() {
                l_find_modules(mpath, mt, m_list, sn, vv, only_changed);
            }
        }
    }
}

fn os_exit_value(nothing: bool) -> Value {
    with_lua(|lua| {
        if nothing {
            Value::Function(lua.create_function(|_, _: omnilua::Variadic<Value>| Ok(())).expect("l_nothing"))
        } else {
            let os: omnilua::Table = lua.globals().get("os").expect("os");
            os.get("exit").expect("os.exit")
        }
    })
}

fn set_sandbox_os_exit(v: Value) {
    with_lua(|lua| sandbox::sandbox_set_os_exit(lua, v)).expect("sandbox_set_os_exit");
}

/// `Use_Preload` mList: LOADEDMODULES plus each module's sn.
fn preload_m_list() -> String {
    let m_list = crate::tools::bytes::var("LOADEDMODULES").unwrap_or_default();
    let mut a = Vec::new();
    for m in split(&m_list, ":") {
        if let Some((i, _, _)) = find(&m, "/[^/]*$", 1, false) {
            a.push(m[..i - 1].to_string());
        }
        a.push(m);
    }
    a.join(":")
}

impl Spider {
    /// Spider:new()
    pub fn new() -> Spider {
        Spider::default()
    }

    /// Spider:searchSpiderDB(strA, dbT, providedByT) -> (kywdT, kywdExtsT).
    pub fn search_spider_db(&self, str_a: &[String], db_t: &LTbl, provided_by_t: &LTbl) -> (LTbl, LTbl) {
        dbg::start(&["Spider:searchSpiderDB({", &str_a.join(","), "},spider, dbT)"]);
        let regexp = master_tbl().borrow().regexp;
        let pat_a: Vec<String> = if regexp { str_a.to_vec() } else { str_a.iter().map(|s| case_independent(s)).collect() };

        let mut kywd_t = LTbl::new();
        for (snk, vvv) in db_t {
            let sn = kstr(snk);
            let Some(vvv) = vvv.as_tbl() else { continue };
            let mut t = LTbl::new();
            for (fnk, vv) in vvv {
                let Some(vvt) = vv.as_tbl() else { continue };
                let whatis_s = tget(vvt, "whatis").map(|w| arr_s(w).join("\n")).unwrap_or_default().to_ascii_lowercase();
                let help = sget(vvt, "help").unwrap_or("");
                let mut found = false;
                for s in &pat_a {
                    if ifind(&sn, s) || ifind(&whatis_s, s) || ifind(help, s) {
                        found = true;
                        break;
                    }
                    if let Some(prop_t) = tget(vvt, "propT") {
                        for v in prop_t.values().filter_map(LVal::as_tbl) {
                            if v.keys().any(|k| ifind(&kstr(k), s)) {
                                found = true;
                            }
                        }
                    }
                }
                if found {
                    t.insert(fnk.clone(), vv.clone());
                }
            }
            if !t.is_empty() {
                kywd_t.insert(snk.clone(), LVal::Tbl(t));
            }
        }

        let mut kywd_exts_t = LTbl::new();
        for (snk, vv) in provided_by_t {
            let sn = kstr(snk);
            if pat_a.iter().any(|s| ifind(&sn, s)) {
                kywd_exts_t.insert(snk.clone(), vv.clone());
            }
        }
        dbg::fini("Spider:searchSpiderDB");
        (kywd_t, kywd_exts_t)
    }

    /// Spider:findAllModules(mpathA, spiderT, brokenT, mpathMapT).
    /// Cache.lua calls it under pcall: Err holds the error message.
    pub fn find_all_modules(
        &mut self,
        mpath_a: &[String],
        spider_t: &mut LTbl,
        broken_t: &mut LTbl,
        mpath_map_t: &mut LTbl,
    ) -> Result<(), String> {
        dbg::start(&["Spider:findAllModules(", &mpath_a.join(", "), ")"]);
        spider_t.insert("version".into(), LVal::Int(LMOD_CACHE_VERSION));

        let tracing = cosmic::value("LMOD_TRACING").unwrap_or_default();
        let dynamic_cache = cosmic::value("LMOD_DYNAMIC_SPIDER_CACHE").as_deref() != Some("no");
        let mut mt = MT::singleton(false).borrow().clone();
        let maxdepth_t = mt.max_depth_t().clone();
        let preload = {
            let m = master_tbl();
            let mut m = m.borrow_mut();
            m.module_stack = vec![ModuleStackEntry::default()];
            m.dir_stk = Vec::new();
            m.mpath_map_t = LTbl::new();
            m.preload
        };

        main_control::mcp_stack_push(main_control::mcp());
        main_control::set_mcp(main_control::build("spider", None));

        set_sandbox_os_exit(os_exit_value(true));
        let quiet_stdio = tracing == "no" && !dbg::active();
        if quiet_stdio {
            sandbox::turn_off_stdio();
        }
        let m_list = if preload { preload_m_list() } else { String::new() };

        for mpath in mpath_a {
            if is_dir(mpath) {
                master_tbl().borrow_mut().dir_stk.push(path_regularize(mpath, false));
            }
        }

        let mut seen_t = BTreeSet::new();
        loop {
            let Some(mpath) = master_tbl().borrow_mut().dir_stk.pop() else { break };
            // skip mpath if it is not a readable directory or already walked.
            let readable = std::fs::metadata(crate::tools::bytes::path(&mpath)).is_ok_and(|m| m.is_dir()) && std::fs::read_dir(crate::tools::bytes::path(&mpath)).is_ok();
            if !readable || seen_t.contains(&mpath) {
                continue;
            }
            let key: LKey = mpath.clone().into();
            if !spider_t.contains_key(&key) {
                if tracing == "yes" {
                    tracing_msg(&["Full spider search on ", &mpath]);
                }
                let entry = ModuleA::new(&[mpath.clone()], &maxdepth_t, &LTbl::new(), None, None)
                    .module_a()
                    .first()
                    .cloned()
                    .unwrap_or_default();
                let mut t = entry.t;
                let sns: Vec<LKey> = t.keys().cloned().collect();
                for snk in sns {
                    if let Some(LVal::Tbl(v)) = t.get_mut(&snk) {
                        l_find_modules(&mpath, &mut mt, &m_list, &kstr(&snk), v, false);
                    }
                }
                spider_t.insert(key.clone(), LVal::Tbl(t));
                match entry.broken_a {
                    Some(b) => broken_t.insert(key, LVal::Tbl(b)),
                    None => broken_t.remove(&key),
                };
            } else if dynamic_cache {
                if tracing == "yes" {
                    tracing_msg(&["dynamic spider search on ", &mpath]);
                }
                if let Some(LVal::Tbl(t)) = spider_t.get_mut(&key) {
                    let sns: Vec<LKey> = t.keys().cloned().collect();
                    for snk in sns {
                        if let Some(LVal::Tbl(v)) = t.get_mut(&snk) {
                            l_find_modules(&mpath, &mut mt, &m_list, &kstr(&snk), v, true);
                        }
                    }
                }
            }
            seen_t.insert(mpath);
        }

        set_sandbox_os_exit(os_exit_value(false));
        if quiet_stdio {
            sandbox::turn_on_stdio();
        }
        let t = std::mem::take(&mut master_tbl().borrow_mut().mpath_map_t);
        for (k, v) in t {
            mpath_map_t.insert(k, v);
        }
        main_control::set_mcp(main_control::mcp_stack_pop());
        dbg::fini("Spider:findAllModules");
        Ok(())
    }

    /// Spider:buildDbT(mpathMapT, spiderT, dbT): fills dbT.
    pub fn build_db_t(&self, mpath_map_t: &LTbl, spider_t: &LTbl, db_t: &mut LTbl) {
        dbg::start(&["Spider:buildDbT(mpathMapT,spiderT, dbT)"]);
        let mpath_parent_t = l_build_mpath_parent_t(mpath_map_t);
        let mpath_a: Vec<String> = spider_t.keys().map(kstr).filter(|k| k != "version").collect();
        let keep_t = l_build_keep_t(&mpath_a, &mpath_parent_t, spider_t);
        let mut parent_t = l_build_parent_t(&keep_t, mpath_map_t);

        if spider_t.is_empty() {
            dbg::fini("Spider:buildDbT");
            return;
        }
        for (mk, vv) in spider_t {
            let mpath = kstr(mk);
            if mpath == "version" || !keep_t.contains(&mpath) {
                continue;
            }
            let Some(vv) = vv.as_tbl() else { continue };
            for (snk, v) in vv {
                let Some(v) = v.as_tbl() else { continue };
                let mut t = db_t.remove(snk).and_then(|x| if let LVal::Tbl(t) = x { Some(t) } else { None }).unwrap_or_default();
                l_build_db_t_helper(&mpath, &kstr(snk), v, &mut t, &mut parent_t, &mpath_a);
                db_t.insert(snk.clone(), LVal::Tbl(t));
            }
        }
        dbg::fini("Spider:buildDbT");
    }

    /// Spider:buildProvideByT(dbT, providedByT): fills providedByT.
    pub fn build_provide_by_t(&self, db_t: &LTbl, provided_by_t: &mut LTbl) {
        dbg::start(&["Spider:buildProvideByT(dbT, providedByT)"]);
        for (snk, vv) in db_t {
            let sn = kstr(snk);
            let Some(vv) = vv.as_tbl() else { continue };
            for (fk, v) in vv {
                let Some(v) = v.as_tbl() else { continue };
                let Some(provides) = tget(v, "provides") else { continue };
                let hidden = !is_visible(&mod_t(sget(v, "fullName").unwrap_or(""), &sn, &kstr(fk), sget(v, "mpath"))).is_visible;
                let v_full = sget(v, "fullName").unwrap_or("").to_string();
                for full_name in arr_s(provides) {
                    let p_sn = find(&full_name, "^([^/]*)", 1, false).map(|(_, _, c)| c[0].as_str()).unwrap_or_default();
                    let entry = |name: String| {
                        let mut e = LTbl::new();
                        e.insert("fullName".into(), name.into());
                        if let Some(pv) = v.get(&"pV".into()) {
                            e.insert("pV".into(), pv.clone());
                        }
                        e.insert("hidden".into(), hidden.into());
                        e.insert("my_name".into(), full_name.clone().into());
                        if let Some(mp) = v.get(&"mpath".into()) {
                            e.insert("mpath".into(), mp.clone());
                        }
                        LVal::Tbl(e)
                    };
                    let tt = provided_by_t.entry(p_sn.into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
                    let Some(tt) = tt.as_tbl_mut() else { continue };
                    let a = tt.entry(full_name.clone().into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
                    let Some(a) = a.as_tbl_mut() else { continue };
                    match tget(v, "parentAA") {
                        None => {
                            let n = tbl_len(a) as i64 + 1;
                            a.insert(LKey::Int(n), entry(v_full.clone()));
                        }
                        Some(parent_aa) => {
                            for p in tbl_a(parent_aa) {
                                let hier = arr_s(&p).join(" ");
                                let n = tbl_len(a) as i64 + 1;
                                a.insert(LKey::Int(n), entry(format!("{v_full} ({hier})")));
                            }
                        }
                    }
                }
            }
        }
        // sort by pV, then fullName, both descending.
        for vv in provided_by_t.values_mut().filter_map(LVal::as_tbl_mut) {
            for v in vv.values_mut().filter_map(LVal::as_tbl_mut) {
                let mut a = tbl_a(v);
                a.sort_by(|x, y| {
                    let k = |t: &LTbl| (sget(t, "pV").unwrap_or("").to_string(), sget(t, "fullName").unwrap_or("").to_string());
                    k(y).cmp(&k(x))
                });
                *v = array(a.into_iter().map(LVal::Tbl));
            }
        }
        dbg::fini("Spider:buildProvideByT");
    }

    /// Spider:Level0_terse(dbT, providedByT)
    pub fn level0_terse(&self, db_t: &LTbl, provided_by_t: &LTbl) -> String {
        dbg::start(&["Spider:Level0_terse()"]);
        MRC::set_display_mode("spider");
        let mut t: BTreeMap<String, String> = BTreeMap::new();
        for (snk, vv) in db_t {
            let sn = kstr(snk);
            for (fk, v) in vv.as_tbl().into_iter().flatten() {
                let Some(v) = v.as_tbl() else { continue };
                let fn_ = kstr(fk);
                let full = sget(v, "fullName").unwrap_or("");
                let m = mod_t(full, &sn, &fn_, sget(v, "mpath"));
                let result_t = is_visible(&m);
                if result_t.is_visible {
                    let forbidden_t = MRC::singleton().borrow().is_forbidden(&m);
                    let fstate = forbidden_t.as_ref().map(|f| f.forbidden_state.as_str());
                    let kind = Some(result_t.module_kind_t.kind.as_str());
                    if sn == full {
                        t.insert(sn.clone(), decorate_module(&sn, kind, fstate));
                    } else {
                        t.insert(sn.clone(), format!("{sn}/"));
                        let key = format!("{sn}/{}", sget(v, "pV").unwrap_or(""));
                        t.insert(key, decorate_module(full, kind, fstate));
                    }
                }
            }
        }
        for (snk, vv) in provided_by_t {
            let sn = kstr(snk);
            t.entry(sn.clone()).or_insert_with(|| format!("{sn}/"));
            for fk in vv.as_tbl().into_iter().flatten().map(|(k, _)| kstr(k)) {
                t.entry(fk.clone()).or_insert(fk);
            }
        }
        let mut a: Vec<String> = t.into_values().collect();
        a.push(String::new());
        dbg::fini("Spider:Level0_terse");
        a.join("\n")
    }

    /// Spider:Level0(dbT, providedByT)
    pub fn level0(&self, db_t: &LTbl, provided_by_t: &LTbl) -> String {
        if master_tbl().borrow().terse {
            return self.level0_terse(db_t, provided_by_t);
        }
        let border = border0();
        let mut a = vec!["\n".to_string(), border.clone(), msg("m_Spider_Title", &[]), border];
        self.level0_helper(db_t, provided_by_t, &mut a);
        a.concat()
    }

    /// Spider:Level0Helper(dbT, providedByT, a): appends output pieces to `a`.
    pub fn level0_helper(&self, db_t: &LTbl, provided_by_t: &LTbl, a: &mut Vec<String>) {
        struct Entry {
            description: Option<String>,
            version_a: BTreeMap<String, String>,
            name: String,
        }
        let show_hidden = MRC::show_hidden();
        let term_width = tw4();
        let mut t: BTreeMap<String, Entry> = BTreeMap::new();

        for (snk, vv) in db_t {
            let sn = kstr(snk);
            for (fk, v) in vv.as_tbl().into_iter().flatten() {
                let Some(v) = v.as_tbl() else { continue };
                let full = sget(v, "fullName").unwrap_or("");
                let m = mod_t(full, &sn, &kstr(fk), sget(v, "mpath"));
                let result_t = is_visible(&m);
                if !result_t.is_visible {
                    continue;
                }
                let forbidden_t = MRC::singleton().borrow().is_forbidden(&m);
                let e = t.entry(sn.clone()).or_insert_with(|| Entry {
                    description: sget(v, "Description").map(String::from),
                    version_a: BTreeMap::new(),
                    name: sn.clone(),
                });
                // l_computeColor(resultT, forbiddenT)
                let fstate = forbidden_t.map(|f| f.forbidden_state).unwrap_or_else(|| "normal".into());
                let color = if fstate != "normal" {
                    Some(fstate)
                } else if result_t.module_kind_t.kind != "normal" {
                    Some("hidden".to_string())
                } else {
                    None
                };
                e.version_a.insert(sget(v, "pV").unwrap_or("").into(), colorize(color.as_deref(), full));
            }
        }

        let mut have_provided_by = false;
        for (snk, vv) in provided_by_t {
            let sn = kstr(snk);
            for (fk, av) in vv.as_tbl().into_iter().flatten() {
                let full_name = kstr(fk);
                let visible = show_hidden
                    || av.as_tbl().is_some_and(|av| tbl_a(av).iter().any(|e| !truthy(e, "hidden")));
                if visible {
                    have_provided_by = true;
                    let pv = parse_version(&extract_version(&full_name, &sn).unwrap_or_default());
                    let e = t.entry(sn.clone()).or_insert_with(|| Entry { description: None, version_a: BTreeMap::new(), name: sn.clone() });
                    e.version_a.insert(pv, colorize(Some("blue"), &full_name) + " (E)");
                }
            }
        }

        let mut keys: Vec<&String> = t.keys().collect();
        if cosmic::value("LMOD_CASE_INDEPENDENT_SORTING").as_deref() == Some("yes") {
            keys.sort_by(|x, y| {
                let (xl, yl) = (x.to_ascii_lowercase(), y.to_ascii_lowercase());
                if xl == yl { x.cmp(y) } else { xl.cmp(&yl) }
            });
        }
        for k in keys {
            let v = &t[k];
            let mut len = 0;
            let s = format!("  {}:", v.name);
            len += s.len();
            a.push(s);
            for full in v.version_a.values() {
                let s = format!(" {full}");
                len += s.len() + 1;
                a.push(s);
                if len > term_width {
                    *a.last_mut().unwrap() = " ...".into();
                    a.push(",".into());
                    break;
                }
                a.push(",".into());
            }
            *a.last_mut().unwrap() = "\n".into(); // overwrite the last comma
            if let Some(d) = &v.description {
                a.push(fill_words(d, "    ", term_width));
                a.push("\n".into());
            }
            a.push("\n".into());
        }
        if have_provided_by {
            a.push(msg("m_ProvidedBy", &[]));
        }
        a.push(msg("m_Spider_Tail", &[("border", border0().into())]));
    }

    /// Spider:setExactMatch(name)
    pub fn set_exact_match(&mut self, name: &str) {
        self.name = Some(name.to_string());
    }

    /// Spider:getExactMatch()
    pub fn get_exact_match(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Spider:spiderSearch(dbT, providedByT, userSearchPat, helpFlg)
    pub fn spider_search(&mut self, db_t: &LTbl, provided_by_t: &LTbl, user_search_pat: &str, help_flg: bool) -> String {
        dbg::start(&["Spider:spiderSearch(dbT,providedByT,\"", user_search_pat, "\",", &help_flg.to_string(), ")"]);
        MRC::set_display_mode("spider");
        let show_hidden = MRC::show_hidden();
        let (regexp, terse) = {
            let m = master_tbl();
            let m = m.borrow();
            (m.regexp, m.terse)
        };
        let orig = user_search_pat.to_string();
        let pat = if regexp { orig.clone() } else { case_independent(&orig) };

        let t = tget(db_t, &orig);
        let tt = tget(provided_by_t, &orig);
        let mut match_t: BTreeMap<String, String> = BTreeMap::new();
        let mut look4poss = false;
        if t.is_some() || tt.is_some() {
            let mut found = true;
            if !show_hidden {
                found = t.is_some_and(|t| {
                    t.iter().any(|(fk, v)| v.as_tbl().is_some_and(|v| v_is_visible(v, &orig, &kstr(fk)).is_visible))
                });
                if !found {
                    found = tt.is_some_and(|tt| {
                        tt.values().filter_map(LVal::as_tbl).any(|av| tbl_a(av).iter().any(|e| !truthy(e, "hidden")))
                    });
                }
            }
            if found {
                match_t.insert(orig.clone(), orig.clone());
                look4poss = true;
            }
        } else {
            // Step 1: all visible sn and fullNames
            let mut full_a: Vec<(String, String)> = Vec::new();
            for (snk, vv) in db_t {
                let sn = kstr(snk);
                for (fk, v) in vv.as_tbl().into_iter().flatten() {
                    let Some(v) = v.as_tbl() else { continue };
                    if v_is_visible(v, &sn, &kstr(fk)).is_visible {
                        full_a.push((sn.clone(), sget(v, "fullName").unwrap_or("").into()));
                    }
                }
            }
            for (snk, vv) in provided_by_t {
                let sn = kstr(snk);
                for (fk, av) in vv.as_tbl().into_iter().flatten() {
                    if av.as_tbl().is_some_and(|av| tbl_a(av).iter().any(|e| show_hidden || !truthy(e, "hidden"))) {
                        full_a.push((sn.clone(), kstr(fk)));
                    }
                }
            }
            // Step 2: exact matches in aT, partial matches in bT.
            let mut a_t = BTreeMap::new();
            let mut b_t = BTreeMap::new();
            for (sn, full_name) in &full_a {
                if *sn == orig || *full_name == orig {
                    a_t.insert(sn.clone(), orig.clone());
                }
                if ifind(sn, &pat) || ifind(full_name, &pat) {
                    b_t.insert(sn.clone(), pat.clone());
                }
            }
            // Step 3: prefer exact matches.
            match_t = if a_t.is_empty() { b_t } else { a_t };
        }

        if match_t.is_empty() {
            if terse {
                dbg::fini("Spider:spiderSearch");
                return String::new();
            }
            lmod_system_error("e_Failed_2_Find", &[("name", orig.clone().into())]);
        }

        let mut possible_a = Vec::new();
        if look4poss {
            for snk in db_t.keys() {
                let sn = kstr(snk);
                if ifind(&sn, &pat) && sn != orig {
                    possible_a.push(sn);
                    self.set_exact_match(&orig);
                }
            }
        }

        let mut a = Vec::new();
        for (sn, key) in &match_t {
            if nonempty(tget(db_t, sn)) || nonempty(tget(provided_by_t, sn)) {
                a.push(self.level1(db_t, provided_by_t, &possible_a, sn, key, help_flg));
            }
        }
        if a.is_empty() {
            if terse {
                dbg::fini("Spider:spiderSearch");
                return String::new();
            }
            lmod_error("e_No_Matching_Mods", &[]);
        }
        dbg::fini("Spider:spiderSearch");
        a.concat()
    }

    /// Spider:_Level1(dbT, providedByT, possibleA, sn, key, helpFlg)
    fn level1(&self, db_t: &LTbl, provided_by_t: &LTbl, possible_a: &[String], sn: &str, key: &str, help_flg: bool) -> String {
        dbg::start(&["Spider:_Level1(dbT, providedByT, possibleA, sn: \"", sn, "\", key: \"", key, "\")"]);
        let terse = master_tbl().borrow().terse;
        let term_width = tw4();
        let show_hidden = MRC::show_hidden();
        let t = tget(db_t, sn);
        let tt = tget(provided_by_t, sn);
        if t.is_none() && tt.is_none() {
            lmod_system_error("e_dbT_sn_fail", &[("sn", sn.into())]);
        }

        // l_countEntries()
        let mut aa = Vec::new();
        let mut bb = Vec::new();
        let mut cc = Vec::new();
        let mut dd = Vec::new();
        let mut full_name: Option<String> = None;
        let mut fname2: Option<String> = None;
        let mut tail_msg: Option<String> = None;
        for (fk, v) in t.into_iter().flatten() {
            let Some(v) = v.as_tbl() else { continue };
            let fn_ = kstr(fk);
            if !v_is_visible(v, sn, &fn_).is_visible {
                continue;
            }
            let mut v = v.clone();
            v.insert("fn".into(), fn_.into());
            let vfull = sget(&v, "fullName").unwrap_or("").to_string();
            if vfull == key {
                aa.push(v.clone());
            }
            if ifind(&vfull, key) {
                bb.push(v);
                full_name = Some(vfull);
            }
        }
        let (m_count, mut entry_ma) = if !aa.is_empty() {
            full_name = sget(&aa[0], "fullName").map(String::from);
            (1, aa)
        } else {
            (bb.len(), bb)
        };
        entry_ma.sort_by(|x, y| sget(x, "fn").cmp(&sget(y, "fn")));

        if tt.is_some() {
            for vv in provided_by_t.values().filter_map(LVal::as_tbl) {
                for (k, av) in vv {
                    let k = kstr(k);
                    for v in av.as_tbl().map(tbl_a).unwrap_or_default() {
                        if !truthy(&v, "hidden") || show_hidden {
                            if k == key {
                                cc.push(v.clone());
                                fname2 = Some(colorize(Some("blue"), &k) + " (E)");
                            }
                            if ifind(&k, key) {
                                dd.push(v);
                                fname2 = Some(colorize(Some("blue"), &k) + " (E)");
                            }
                        }
                    }
                }
            }
        }
        if fname2.is_some() {
            tail_msg = Some(msg("m_ProvidedBy", &[]));
        }
        let full_name = full_name.or(fname2);
        let (p_count, entry_pa) = if !cc.is_empty() { (1, cc) } else { (dd.len(), dd) };
        let mut name_t = BTreeSet::new();
        for e in &entry_ma {
            name_t.insert(sget(e, "fullName").unwrap_or("").to_string());
        }
        for e in &entry_pa {
            name_t.insert(sget(e, "my_name").unwrap_or("").to_string());
        }
        let num_names = name_t.len();

        if (m_count == 1 && p_count == 0) || (m_count == 0 && p_count == 1) || num_names == 1 {
            let s = self.level2(sn, full_name.as_deref().unwrap_or(""), &entry_ma, &entry_pa, possible_a, tail_msg, Some(key));
            dbg::fini("Spider:_Level1");
            return s;
        }

        let mut key: Option<String> = None;
        let border = border0();
        let mut full_vt: BTreeMap<String, LTbl> = BTreeMap::new();
        let mut example_v: Option<String> = None;
        let mut description: Option<String> = None;
        let mut kk0 = String::new();

        for (fk, v) in t.into_iter().flatten() {
            let Some(v) = v.as_tbl() else { continue };
            if !v_is_visible(v, sn, &kstr(fk)).is_visible {
                continue;
            }
            let vfull = sget(v, "fullName").unwrap_or("");
            let kk = format!("{sn}/{}", parse_version(&extract_version(vfull, sn).unwrap_or_default()));
            if !full_vt.contains_key(&kk) {
                key = Some(sn.into());
                description = sget(v, "Description").map(String::from);
                let mut e = LTbl::new();
                e.insert("fullName".into(), vfull.into());
                for k in ["Category", "propT", "parentAA"] {
                    if let Some(x) = v.get(&k.into()) {
                        e.insert(k.into(), x.clone());
                    }
                }
                full_vt.insert(kk.clone(), e);
            }
            if kk > kk0 {
                kk0 = kk;
                example_v = Some(vfull.into());
            }
        }

        for (fk, av) in tt.into_iter().flatten() {
            let fname = kstr(fk);
            for e in av.as_tbl().map(tbl_a).unwrap_or_default() {
                if show_hidden || !truthy(&e, "hidden") {
                    let kk = format!("{sn}/{} (E)", parse_version(&extract_version(&fname, sn).unwrap_or_default()));
                    if !full_vt.contains_key(&kk) {
                        key = Some(sn.into());
                        description = None;
                        let mut e = LTbl::new();
                        e.insert("fullName".into(), (colorize(Some("blue"), &fname) + " (E)").into());
                        e.insert("providedBy".into(), true.into());
                        full_vt.insert(kk.clone(), e);
                    }
                    // Lua has `kk = kk0` here (not `kk0 = kk`); kept as is.
                    if kk > kk0 {
                        example_v = Some(fname.clone());
                    }
                }
            }
        }

        let Some(key) = key else {
            dbg::fini("Spider:_Level1");
            return String::new();
        };

        let mut a: Vec<String> = Vec::new();
        if terse {
            for v in full_vt.values() {
                if !truthy(v, "providedBy") {
                    a.push(format!("{}\n", sget(v, "fullName").unwrap_or("")));
                }
            }
            return a.concat();
        }

        a.push("\n".into());
        a.push(border.clone());
        a.push(format!("  {key}:\n"));
        a.push(border.clone());
        if let Some(d) = &description {
            a.push(msg("m_Description", &[("descript", fill_words(d, "      ", term_width).into())]));
        }
        a.push(msg("m_Versions", &[]));
        for v in full_vt.values() {
            let decoration = hook_str(&hook::apply("spider_decoration", &[lua_tbl(v)]));
            let decoration = decoration.map(|d| format!(" ({d})")).unwrap_or_default();
            a.push(format!("        {}{decoration}\n", sget(v, "fullName").unwrap_or("")));
        }

        if !possible_a.is_empty() {
            let b = possible_list(possible_a, term_width);
            a.push(msg("m_Other_possible", &[("b", b.join("  ").into())]));
        }
        if let Some(tm) = tail_msg {
            a.push("\n".into());
            a.push(tm);
        }
        if help_flg {
            a.push("\n".into());
            if let Some(name) = self.get_exact_match() {
                a.push(msg("m_Regex_Spider", &[("border", border.clone().into()), ("name", name.into())]));
            }
            let mut kv = vec![("border", LVal::from(border.clone())), ("key", key.clone().into())];
            if let Some(e) = example_v {
                kv.push(("exampleV", e.into()));
            }
            a.push(msg("m_Spdr_L1", &kv));
        }
        dbg::fini("Spider:_Level1");
        a.concat()
    }

    /// Spider:_Level2(sn, fullName, entryA, entryPA, possibleA, tailMsg, key)
    #[allow(clippy::too_many_arguments)]
    fn level2(
        &self,
        sn: &str,
        full_name: &str,
        entry_a: &[LTbl],
        entry_pa: &[LTbl],
        possible_a: &[String],
        tail_msg: Option<String>,
        key: Option<&str>,
    ) -> String {
        dbg::start(&["Spider:_Level2(\"", sn, "\", \"", full_name, "\", entryA, entryPA, possibleA, tailMsg, key: \"", key.unwrap_or("nil"), "\")"]);
        MRC::set_display_mode("spider");
        let show_hidden = MRC::show_hidden();
        let terse = master_tbl().borrow().terse;
        let empty = LTbl::new();
        let entry_t = entry_a.first().unwrap_or(&empty);
        let border = border0();
        let prop_display_t = ReadLmodRC::singleton().borrow().prop_t().clone();
        let term_width = tw4();
        let fnv = || vec![("fullName", LVal::from(full_name))];
        let avail_t = [
            msg("m_Direct_Load", &fnv()),
            msg("m_Depend_Mods", &fnv()),
            msg("m_Direct_Load", &fnv()) + &msg("m_Additional_Variants", &[]),
            msg("m_ProvByModules", &fnv()),
        ];

        // terse: a search for a module name with one match shows the name only.
        if terse && !full_name.is_empty() && (!entry_a.is_empty() || !entry_pa.is_empty()) && key != Some(full_name) {
            dbg::fini("Spider:_Level2");
            return format!("{full_name}\n");
        }

        let mut a: Vec<String> = vec!["\n".into(), border.clone(), format!("  {sn}: "), full_name.into(), "\n".into(), border.clone()];
        if let Some(d) = sget(entry_t, "Description") {
            a.push(msg("m_Description", &[("descript", fill_words(d, "      ", term_width).into())]));
        }
        if let Some(prop_t) = tget(entry_t, "propT") {
            a.push(msg("m_Properties", &[]));
            for (kk, vv) in &prop_display_t {
                let (Some(p), Some(vv)) = (prop_t.get(kk).and_then(LVal::as_tbl), vv.as_tbl()) else { continue };
                let display_t = tget(vv, "displayT");
                for kkk in p.keys() {
                    if let Some(doc) = display_t.and_then(|d| d.get(kkk)).and_then(LVal::as_tbl).and_then(|d| sget(d, "doc")) {
                        a.push(fill_words(doc, "      ", term_width));
                    }
                }
            }
            a.push("\n".into());
        }

        if !possible_a.is_empty() {
            let bb = possible_list(possible_a, term_width.saturating_sub(7));
            a.push(msg("m_Other_matches", &[("bb", bb.join(", ").into())]));
        }

        if !entry_a.is_empty() {
            a.push("Avail Title goes here.  This should never be seen\n".into());
            let title_idx = a.len() - 1;
            let mut have_core = 0;
            let mut have_hier = 0;
            let mut b: Vec<String> = Vec::new();
            let mut c: Vec<String> = Vec::new();
            for my_entry_t in entry_a {
                match tget(my_entry_t, "parentAA") {
                    None => have_core = 1,
                    Some(parent_aa) => {
                        b.push("      ".into());
                        have_hier = 2;
                        for parent_a in tbl_a(parent_aa) {
                            for p in arr_s(&parent_a) {
                                b.push(p);
                                b.push("  ".into());
                            }
                            *b.last_mut().unwrap() = "\n      ".into();
                        }
                        if !b.is_empty() {
                            *b.last_mut().unwrap() = "\n".into(); // remove the final space, add newline
                            c.push(b.concat());
                            b.clear();
                        }
                    }
                }
            }
            a[title_idx] = avail_t[have_core + have_hier - 1].clone();
            if !c.is_empty() {
                // remove any duplicates
                let s = c.concat();
                let d: BTreeSet<String> = split(&s, "\n").into_iter().collect();
                let mut x: Vec<String> = d.iter().map(|k| gsub(k, "^ *", "")).collect();
                let mut c: Vec<String> = d.into_iter().collect();
                c.push(" ".into());
                a.push(c.join("\n"));
                if terse {
                    x.sort();
                    return x.join("\n");
                }
            }
        }

        if !entry_pa.is_empty() {
            a.push(msg("m_ProvidedFrom", &[]));
            let mut c: Vec<String> = Vec::new();
            for v in entry_pa {
                if !truthy(v, "hidden") || show_hidden {
                    c.push(format!("\n       {}", sget(v, "fullName").unwrap_or("")));
                }
            }
            c.push("\n".into());
            a.push(c.concat());
            a.push("\n".into());
        }

        if let Some(provides) = tget(entry_t, "provides") {
            let c: Vec<String> = arr_s(provides).iter().map(|p| colorize(Some("blue"), p) + " (E)").collect();
            a.push(msg("m_ModProvides", &[]));
            a.push(format!("\n       {}", c.join(", ")));
            a.push("\n".into());
        }

        if let Some(help) = sget(entry_t, "help") {
            a.push("\n    Help:\n".into());
            for s in split(help, "\n") {
                a.push("      ".into());
                a.push(s);
                a.push("\n".into());
            }
        }

        if let Some(tm) = tail_msg {
            a.push("\n".into());
            a.push(tm);
        }
        a.push("\n".into());
        if let Some(name) = self.get_exact_match() {
            a.push(msg("m_Regex_Spider", &[("border", border.into()), ("name", name.into())]));
        }
        dbg::fini("Spider:_Level2");
        a.concat()
    }

    /// Spider:listModules(dbT): set of all module file names.
    pub fn list_modules(&self, db_t: &LTbl) -> BTreeSet<String> {
        db_t.values().filter_map(LVal::as_tbl).flat_map(|vv| vv.keys().map(kstr)).collect()
    }

    /// Spider:dictModules(T, tbl): name (without .lua) -> 0.
    pub fn dict_modules(&self, t: &LTbl, tbl: &mut BTreeMap<String, i64>) {
        for (my_key, vv) in t {
            tbl.insert(gsub(&kstr(my_key), "%.lua$", ""), 0);
            if let Some(children) = vv.as_tbl().and_then(|vv| tget(vv, "children")) {
                for v in children.values().filter_map(LVal::as_tbl) {
                    self.dict_modules(v, tbl);
                }
            }
        }
    }
}

/// possibleA shortened to the terminal width (Level1 and Level2 lists).
fn possible_list(possible_a: &[String], limit: usize) -> Vec<String> {
    let mut b = Vec::new();
    let mut sum = 17;
    let num = possible_a.len();
    for (i, p) in possible_a.iter().enumerate() {
        b.push(p.clone());
        sum += p.len() + 2;
        if sum > limit && i + 1 + 1 < num {
            b.push("...".into());
            break;
        }
    }
    b
}

// ---- dbT helpers (mpathMapT -> parentT) ----

/// l_build_mpathParentT(mpathMapT): mpath -> unique parent mpaths.
fn l_build_mpath_parent_t(mpath_map_t: &LTbl) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (mk, vv) in mpath_map_t {
        let a = out.entry(kstr(mk)).or_default();
        for v in vv.as_tbl().into_iter().flatten().map(|(_, v)| v.to_lua_string()) {
            if !a.contains(&v) {
                a.push(v);
            }
        }
    }
    out
}

/// l_search_mpathParentT(mpath, keepT, mpathParentT)
fn l_search_mpath_parent_t(mpath: &str, keep_t: &BTreeSet<String>, mpath_parent_t: &BTreeMap<String, Vec<String>>) -> bool {
    let Some(a) = mpath_parent_t.get(mpath) else { return false };
    a.iter().any(|m| keep_t.contains(m) || l_search_mpath_parent_t(m, keep_t, mpath_parent_t))
}

/// l_build_keepT(mpathA, mpathParentT, spiderT)
fn l_build_keep_t(mpath_a: &[String], mpath_parent_t: &BTreeMap<String, Vec<String>>, spider_t: &LTbl) -> BTreeSet<String> {
    let mut keep_t: BTreeSet<String> = mpath_a.iter().cloned().collect();
    for mpath in spider_t.keys().map(kstr) {
        if mpath != "version" && !keep_t.contains(&mpath) && l_search_mpath_parent_t(&mpath, &keep_t, mpath_parent_t) {
            keep_t.insert(mpath);
        }
    }
    keep_t
}

/// l_build_parentT(keepT, mpathMapT): mpath -> list of parent module chains.
fn l_build_parent_t(keep_t: &BTreeSet<String>, mpath_map_t: &LTbl) -> BTreeMap<String, Vec<Vec<String>>> {
    fn helper(mpath: &str, full_name_a: Vec<String>, full_name_t: BTreeSet<String>, keep_t: &BTreeSet<String>, mpath_map_t: &LTbl) -> Vec<Vec<String>> {
        let Some(m) = tget(mpath_map_t, mpath) else { return vec![full_name_a] };
        let mut result_a = Vec::new();
        for (fk, mpath2) in m {
            let full_name = kstr(fk);
            if full_name_t.contains(&full_name) {
                continue;
            }
            let mpath2 = mpath2.to_lua_string();
            let mut tmp_a = full_name_a.clone();
            let mut tmp_t = full_name_t.clone();
            if keep_t.contains(&mpath2) {
                tmp_a.push(full_name.clone());
                tmp_t.insert(full_name);
            }
            result_a.extend(helper(&mpath2, tmp_a, tmp_t, keep_t, mpath_map_t));
        }
        result_a
    }
    let mut parent_t = BTreeMap::new();
    for (mk, v) in mpath_map_t {
        let mut a: Vec<Vec<String>> = Vec::new();
        for (fk, mpath2) in v.as_tbl().into_iter().flatten() {
            let full_name = kstr(fk);
            let t: BTreeSet<String> = [full_name.clone()].into();
            a.extend(helper(&mpath2.to_lua_string(), vec![full_name], t, keep_t, mpath_map_t));
        }
        for x in a.iter_mut() {
            x.reverse();
        }
        parent_t.insert(kstr(mk), a);
    }
    parent_t
}

const DBT_KEY_A: [&str; 14] =
    ["Description", "Category", "URL", "Version", "whatis", "dirA", "family", "pathA", "lpathA", "propT", "help", "pV", "wV", "provides"];

/// l_buildDbT_helper(mpath, sn, v, T)
fn l_build_db_t_helper(mpath: &str, sn: &str, v: &LTbl, t_out: &mut LTbl, parent_t: &mut BTreeMap<String, Vec<Vec<String>>>, mpath_a: &[String]) {
    for (fk, vv) in tget(v, "fileT").into_iter().flatten() {
        let Some(vv) = vv.as_tbl() else { continue };
        let full_name = kstr(fk);
        let mut t = LTbl::new();
        for key in DBT_KEY_A {
            if let Some(x) = vv.get(&key.into()) {
                t.insert(key.into(), x.clone());
            }
        }
        if let Some(p) = parent_t.get_mut(mpath) {
            p.sort_by(|a, b| b.first().cmp(&a.first()));
            t.insert("parentAA".into(), LVal::Tbl(array(p.iter().map(|x| LVal::Tbl(array(x.iter().map(|s| s.clone().into())))))));
        }
        if let Some(x) = vv.get(&"mpath".into()) {
            t.insert("mpath".into(), x.clone());
        }
        t.insert("fullName".into(), full_name.clone().into());
        if let Some(x) = vv.get(&"depT".into()) {
            t.insert("depT".into(), x.clone());
        }
        let fn_ = sget(vv, "fn").unwrap_or("").to_string();
        let mut m = mod_t(&full_name, sn, &fn_, sget(vv, "mpath"));
        m.mpath_a = Some(mpath_a.to_vec());
        let result_t = is_visible(&m);
        t.insert("hidden".into(), (!result_t.is_visible).into());
        if !truthy(vv, "dot_version") && result_t.module_kind_t.kind != "hard" {
            t_out.insert(fn_.into(), LVal::Tbl(t));
        }
    }
    for vv in tget(v, "dirT").into_iter().flatten().filter_map(|(_, x)| x.as_tbl()) {
        l_build_db_t_helper(mpath, sn, vv, t_out, parent_t, mpath_a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_t(entries: &[(&str, &[(&str, &str)])]) -> LTbl {
        let mut t = LTbl::new();
        for (mpath, kv) in entries {
            let mut m = LTbl::new();
            for (k, v) in *kv {
                m.insert((*k).into(), (*v).into());
            }
            t.insert((*mpath).into(), LVal::Tbl(m));
        }
        t
    }

    /// Expected values from the Lua l_build_parentT/l_build_keepT (src/Spider.lua)
    /// on the example in its comment, with Core as the only mpath.
    #[test]
    fn parent_t_matches_lua() {
        let mpath_map_t = map_t(&[
            ("C/gcc", &[("gcc/5.9.3", "Core"), ("gcc/5.9.2", "Core")]),
            ("M/mpich", &[("mpich/17.1", "C/gcc"), ("mpich/17.2", "C/gcc")]),
        ]);
        let mut spider_t = LTbl::new();
        for k in ["Core", "C/gcc", "M/mpich", "Other"] {
            spider_t.insert(k.into(), LVal::Tbl(LTbl::new()));
        }
        spider_t.insert("version".into(), LVal::Int(5));
        let mpp = l_build_mpath_parent_t(&mpath_map_t);
        let keep_t = l_build_keep_t(&["Core".to_string()], &mpp, &spider_t);
        assert_eq!(keep_t.into_iter().collect::<Vec<_>>(), ["C/gcc", "Core", "M/mpich"]);
        let keep_t = l_build_keep_t(&["Core".to_string()], &mpp, &spider_t);
        let p = l_build_parent_t(&keep_t, &mpath_map_t);
        let v = |a: &[&[&str]]| a.iter().map(|x| x.iter().map(|s| s.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(p["C/gcc"], v(&[&["gcc/5.9.2"], &["gcc/5.9.3"]]));
        let mut m = p["M/mpich"].clone();
        m.sort();
        assert_eq!(
            m,
            v(&[&["gcc/5.9.2", "mpich/17.1"], &["gcc/5.9.2", "mpich/17.2"], &["gcc/5.9.3", "mpich/17.1"], &["gcc/5.9.3", "mpich/17.2"]])
        );
    }

    #[test]
    fn list_and_dict_modules() {
        let mut fns = LTbl::new();
        fns.insert("/a/gcc/1.lua".into(), LVal::Tbl(LTbl::new()));
        let mut db_t = LTbl::new();
        db_t.insert("gcc".into(), LVal::Tbl(fns));
        let s = Spider::new();
        assert_eq!(s.list_modules(&db_t).into_iter().collect::<Vec<_>>(), ["/a/gcc/1.lua"]);
        let mut child = LTbl::new();
        child.insert("b.lua".into(), LVal::Tbl(LTbl::new()));
        let mut children = LTbl::new();
        children.insert(LKey::Int(1), LVal::Tbl(child));
        let mut e = LTbl::new();
        e.insert("children".into(), LVal::Tbl(children));
        let mut t = LTbl::new();
        t.insert("a.lua".into(), LVal::Tbl(e));
        let mut out = BTreeMap::new();
        s.dict_modules(&t, &mut out);
        assert_eq!(out.into_keys().collect::<Vec<_>>(), ["a", "b"]);
    }

    /// Expected output from Lua Spider:searchSpiderDB on the same tables.
    #[test]
    fn search_spider_db_matches_lua() {
        use crate::tools::serialize_tbl::{serialize_tbl, Opts};
        let lua = "dbT = { gcc = { ['/a/gcc/9.lua'] = { fullName='gcc/9', whatis={'Description: GNU Compiler'}, help='compile' } },
          fftw = { ['/a/fftw/3.lua'] = { fullName='fftw/3', whatis={'Description: Fast Fourier'}, propT={arch={gpu=1}} } },
          zlib = { ['/a/zlib/1.lua'] = { fullName='zlib/1', help='Compression library' } } }
          pT = { numpy = { ['numpy/1.2'] = {{fullName='py/3'}} } }";
        let (db_t, p_t) = with_lua(|l| {
            l.load(lua).exec().unwrap();
            let g = |n: &str| crate::lua::bridge::table_to_ltbl(&l.globals().get::<_, omnilua::Table>(n).unwrap());
            (g("dbT"), g("pT"))
        });
        let ser = |n: &str, t: LTbl| serialize_tbl(&Opts { name: Some(n.into()), indent: Some(String::new()), ..Default::default() }, &LVal::Tbl(t));
        let run = |a: &[&str]| {
            let a: Vec<String> = a.iter().map(|s| s.to_string()).collect();
            let (k, e) = Spider::new().search_spider_db(&a, &db_t, &p_t);
            ser("k", k) + &ser("e", e)
        };
        assert_eq!(
            run(&["COMPIL"]),
            "k = {\n  gcc = {\n    [\"/a/gcc/9.lua\"] = {\n      fullName = \"gcc/9\",\n      help = \"compile\",\n      whatis = {\n        \"Description: GNU Compiler\",\n      },\n    },\n  },\n}\ne = {}\n"
        );
        assert_eq!(
            run(&["gpu", "num"]),
            "k = {\n  fftw = {\n    [\"/a/fftw/3.lua\"] = {\n      fullName = \"fftw/3\",\n      propT = {\n        arch = {\n          gpu = 1,\n        },\n      },\n      whatis = {\n        \"Description: Fast Fourier\",\n      },\n    },\n  },\n}\ne = {\n  numpy = {\n    [\"numpy/1.2\"] = {\n      {\n        fullName = \"py/3\",\n      },\n    },\n  },\n}\n"
        );
        assert!(run(&["library"]).starts_with("k = {\n  zlib = {"));
    }

    #[test]
    fn possible_list_cuts_like_lua() {
        let p: Vec<String> = ["aaaa", "bbbb", "cccc", "dddd"].iter().map(|s| s.to_string()).collect();
        // sum: 17+6=23, 29 > 25 and 2 < 3 -> cut after the second
        assert_eq!(possible_list(&p, 25), ["aaaa", "bbbb", "..."]);
        assert_eq!(possible_list(&p, 100), ["aaaa", "bbbb", "cccc", "dddd"]);
    }
}
