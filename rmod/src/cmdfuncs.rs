//! Port of src/cmdfuncs.lua.
//!
//! One function per user command of `lmodCmdA` in src/lmod.in.lua.
//! `args` are the user args after the command name (`optionTbl.pargs`).

use crate::cache::{Cache, CacheOpts, CacheTbls};
use crate::cmd::lmod::{usage, version};
use crate::frame_stk::FrameStk;
use crate::hub::{
    column_tbl, cwidth, entries, hook_ltbl, lfind, lmod_error, lmod_message, lmod_warning, msg_hook, names, ok,
    set_prt_hdr, sv, unload_internal, unload_usr_internal, Hub, PrtHdr,
};
use crate::lval::{array, LKey, LTbl, LVal};
use crate::main_control::{self as mc, mcp, set_mcp, MRef, MCP};
use crate::mname::{MName, MNameArg};
use crate::modfuncs::ArgT;
use crate::mrc::MRC;
use crate::mt::{MtFromFileArgs, MT};
use crate::my_globals::MODULE_PATH;
use crate::options::master_tbl;
use crate::shells::base_shell::{self, shell};
use crate::spider::Spider;
use crate::tools::banner::Banner;
use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
use crate::tools::column_table::CtTbl;
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::{barefilename, is_dir, is_file, mkdir_recursive, os_date, path_join};
use crate::tools::i18n::{i18n, msg_args};
use crate::tools::lua_pattern::gsub;
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use crate::tools::string_utils::{case_independent, split, trim};
use crate::tools::term_width::term_width;
use crate::utils;
use crate::var::Var;
use crate::version;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write;
use std::rc::Rc;

fn i18n0(key: &str) -> String {
    i18n(key, &LTbl::new()).unwrap_or_default()
}
fn mref(s_type: &str, name: &str) -> MRef {
    Rc::new(RefCell::new(MName::new(s_type, name, None, None, None)))
}
fn echo(s: &str) {
    shell().echo(&[s]);
}
fn err_write(s: &str) {
    let _ = std::io::stderr().write_all(s.as_bytes());
}
fn cache_build() -> Option<CacheTbls> {
    let cache = Cache::singleton(CacheOpts { build_cache: true, ..Default::default() });
    Cache::build(&cache, false)
}

/// `LmodErrorExit(msg)` of modfuncs.lua: report msg, store it in
/// `__LMOD_LAST_ERROR`, print the shell failure code and exit 1.
pub fn lmod_error_exit(msg: Option<&str>) -> ! {
    let sh = shell();
    if let Some(msg) = msg {
        let b64 = crate::tools::base64::encode64(msg);
        if !utils::quiet() {
            err_write(msg);
        }
        let n = utils::last_error_var_name();
        let mut v = Var::new(n, None, false, None);
        v.set(Some(&b64));
        let mut var_t = base_shell::VarT::new();
        var_t.insert(n.to_string(), Rc::new(RefCell::new(v)));
        sh.expand(&var_t);
    }
    sh.report_failure();
    utils::os_exit(1)
}

/// l_Access(mode, ...): Help and Whatis go through MC_Access.
fn l_access(mode: &str, args: &[String]) {
    dbg::start(&["l_Access(", &args.join(", "), ")"]);
    set_mcp(mc::build("access", Some(mode)));
    crate::mc::access::set_access_mode(mode, true);
    if args.is_empty() {
        let help_msg = master_tbl().borrow().cmd_help_msg.clone();
        shell().echo(&[&help_msg, "\n", &usage(), "\n", &version()]);
        dbg::fini("l_Access");
        return;
    }
    Hub::singleton().borrow().access(args);
    crate::mc::access::set_access_mode(mode, false);
    dbg::fini("l_Access");
}

/// Modification time of a file in seconds (lfs.attributes(f).modification).
fn mtime(path: &str) -> Option<u64> {
    std::fs::metadata(path).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// l_findNamedCollections(a, pathA)
fn l_find_named_collections(a: &mut Vec<String>, path_a: &[String]) {
    let system_name = cosmic::value("LMOD_SYSTEM_NAME");
    let mut t: BTreeMap<String, u64> = BTreeMap::new();
    for path in path_a {
        if !is_dir(path) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(path) else { continue };
        let mut files: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        files.sort();
        for file in files {
            if file.starts_with('.') || file.ends_with('~') || file.starts_with("__") {
                continue;
            }
            let f = path_join(&[path, &file]);
            let Ok(attr) = std::fs::metadata(&f) else { continue };
            if attr.is_dir() {
                l_find_named_collections(a, &[f]);
            } else {
                let idx = file.find('.');
                let accept = match (&idx, &system_name) {
                    (None, None) => true,
                    (Some(i), Some(sname)) => &file[i + 1..] == sname,
                    _ => false,
                };
                if accept {
                    t.insert(file.clone(), mtime(&f).unwrap_or(0));
                }
            }
        }
    }
    if !t.is_empty() {
        a.extend(t.into_keys());
        a.sort();
    }
}

/// Avail(...): `module avail`.
pub fn avail(args: &[String]) {
    let a = Hub::singleton().borrow().avail(args);
    if !a.is_empty() {
        echo(&a.concat());
    }
}

/// Category(...): `module category`.
pub fn category(args: &[String]) {
    dbg::start(&["Category(", &args.join(", "), ")"]);
    MRC::set_display_mode("spider");
    let db_t = cache_build().map(|t| t.db_t.borrow().clone()).unwrap_or_default();

    let mut category_t: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for (sn, v) in &db_t {
        let LKey::Str(sn) = sn else { continue };
        let Some(v) = v.as_tbl() else { continue };
        for info in v.values() {
            let cat = info.as_tbl().and_then(|t| t.get(&"Category".into())).map(|c| c.to_lua_string()).unwrap_or_default();
            for entry in split(&cat, ",") {
                let entry = trim(&entry);
                if entry.is_empty() {
                    continue;
                }
                *category_t.entry(entry).or_default().entry(sn.clone()).or_insert(0) += 1;
            }
        }
    }

    let cw = cwidth();
    let banner = Banner::singleton();
    let mut a: Vec<String> = Vec::new();

    if args.is_empty() {
        a.push("\n".into());
        a.push("To get a list of every module in a category execute:\n   $ module category Foo\n      ".into());
        a.push("\n".into());
        a.push(banner.borrow().banner_str("List of Categories"));
        a.push("\n".into());
        let b: Vec<String> = category_t.keys().cloned().collect();
        let ba = array(b.iter().map(|s| LVal::Str(s.clone())));
        let b = match hook_ltbl("category", &["simple".into(), LVal::Tbl(ba)]) {
            Some(r) => r.values().map(|v| v.to_lua_string()).collect(),
            None => b,
        };
        a.push(column_tbl(CtTbl::D1(b), 2, cw.saturating_sub(5), true));
        a.push("\n".into());
    } else {
        let search_a: Vec<String> = args.iter().map(|s| case_independent(s)).collect();
        let cat_ltbl: LTbl = category_t
            .iter()
            .map(|(k, v)| {
                let inner: LTbl = v.iter().map(|(sn, c)| (LKey::from(sn.as_str()), LVal::Int(*c))).collect();
                (LKey::from(k.as_str()), LVal::Tbl(inner))
            })
            .collect();
        let mut matched: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
        if let Some(r) = hook_ltbl("category", &["complex".into(), LVal::Tbl(cat_ltbl)]) {
            for (k, v) in r {
                let (LKey::Str(k), Some(v)) = (k, v.as_tbl()) else { continue };
                let inner = v
                    .iter()
                    .filter_map(|(sn, c)| match (sn, c) {
                        (LKey::Str(sn), LVal::Int(c)) => Some((sn.clone(), *c)),
                        (LKey::Str(sn), LVal::Num(c)) => Some((sn.clone(), *c as i64)),
                        _ => None,
                    })
                    .collect();
                matched.insert(k, inner);
            }
        }
        if matched.is_empty() {
            for (cat, v) in &category_t {
                if search_a.iter().any(|s| lfind(cat, s)) {
                    matched.insert(cat.clone(), v.clone());
                }
            }
        }
        a.push("\n".into());
        a.push("To learn more about a package and how to load it execute:\n   $ module spider Bar\n      ".into());
        if matched.is_empty() {
            a.push("\n".into());
            a.push("No matching category found.".into());
            a.push("\n".into());
        }
        for (cat, v) in &matched {
            let b: Vec<Vec<String>> = v.iter().map(|(sn, c)| vec![sn.clone(), format!("({c})  ")]).collect();
            a.push("\n".into());
            a.push(banner.borrow().banner_str(cat));
            a.push("\n".into());
            a.push(column_tbl(CtTbl::D2(b), 1, cw, true));
            a.push("\n".into());
        }
    }
    if !a.is_empty() {
        echo(&a.concat());
    }
    dbg::fini("Category");
}

/// Overview(...): `module overview`.
pub fn overview(args: &[String]) {
    let a = Hub::singleton().borrow().overview(args);
    if !a.is_empty() {
        echo(&a.concat());
    }
}

/// Help(...): `module help`. lmod.in.lua also calls it with no args.
pub fn help(args: &[String]) {
    set_prt_hdr(PrtHdr::Help);
    l_access("help", args);
}

/// IsAvail(...): `module is-avail`.
pub fn is_avail(args: &[String]) {
    MRC::set_display_mode("avail");
    for a in args {
        if MName::new("load", a, None, None, None).valid().is_none() {
            utils::set_status_flag();
            break;
        }
    }
}

/// IsLoaded(...): `module is-loaded`.
pub fn is_loaded(args: &[String]) {
    MRC::set_display_mode("avail");
    for a in args {
        if !MName::new("mt", a, None, None, None).isloaded() {
            utils::set_status_flag();
            break;
        }
    }
}

/// Keyword(...): `module keyword`.
pub fn keyword(args: &[String]) {
    dbg::start(&["Keyword(", &args.join(","), ")"]);
    MRC::set_display_mode("spider");
    let border = Banner::singleton().borrow_mut().border(0);
    let tbls = cache_build();
    let db_t = tbls.as_ref().map(|t| t.db_t.borrow().clone()).unwrap_or_default();
    let provided_by_t = tbls.as_ref().map(|t| t.provided_by_t.borrow().clone()).unwrap_or_default();
    let spider = Spider::new();
    let (kywd_t, kywd_exts_t) = spider.search_spider_db(args, &db_t, &provided_by_t);

    if master_tbl().borrow().terse {
        echo(&spider.level0_terse(&kywd_t, &provided_by_t));
        dbg::fini("Keyword");
        return;
    }
    let mut a = vec![i18n(
        "keyword_msg",
        &msg_args(&[("border", border.into()), ("module_list", args.join("\", \"").into())]),
    )
    .unwrap_or_default()];
    spider.level0_helper(&kywd_t, &kywd_exts_t, &mut a);
    echo(&a.concat());
    dbg::fini("Keyword");
}

/// LastError(): `module last-error`.
pub fn last_error(_args: &[String]) {
    if let Ok(b64) = std::env::var(utils::last_error_var_name()) {
        err_write(&crate::tools::base64::decode64(&b64));
    }
}

/// `listHook`: hand the active list to a site hook. shortcut: the hook
/// result is mapped back by `sn` onto the original entries; a hook that
/// edits entry fields is not supported (none in rt/), port fully if needed.
fn list_hook(active_a: Vec<crate::mt::ListEntry>) -> Vec<crate::mt::ListEntry> {
    let t = array(active_a.iter().map(|e| {
        let mut t = LTbl::new();
        t.insert("sn".into(), e.sn.clone().into());
        t.insert("fullName".into(), e.full_name.clone().into());
        t.insert("userName".into(), e.user_name.clone().into());
        if let Some(o) = &e.orig_user_name {
            t.insert("origUserName".into(), o.clone().into());
        }
        LVal::Tbl(t)
    }));
    let Some(r) = hook_ltbl("listHook", &[LVal::Tbl(t)]) else { return active_a };
    r.values()
        .filter_map(|v| v.as_tbl()?.get(&"sn".into())?.as_str().map(str::to_string))
        .filter_map(|sn| active_a.iter().find(|e| e.sn == sn).cloned())
        .collect()
}

/// List(...): `module list`.
pub fn list(args: &[String]) {
    dbg::start(&["List(...)"]);
    let (brief, regexp, terse) = {
        let o = master_tbl();
        let o = o.borrow();
        (o.brief, o.regexp, o.terse)
    };
    let mt = FrameStk::singleton().borrow().mt();
    let kind = if brief { "fullName_Meta" } else { "fullName" };
    let active_a = entries(mt.borrow().list(kind, "active"));
    let inactive_a = entries(mt.borrow().list(kind, "inactive"));
    let total = active_a.len() + inactive_a.len();
    let cw = cwidth();
    MRC::set_display_mode("list");

    let active_a = list_hook(active_a);

    if total < 1 {
        echo(&i18n0("noModsLoaded"));
        dbg::fini("List");
        return;
    }

    let msg = i18n0("currLoadedMods");
    let mut msg2 = ":".to_string();
    let wanted: Vec<String> = if args.is_empty() {
        vec![".*".into()]
    } else {
        msg2 = i18n("matching", &msg_args(&[("wanted", args.join(" or ").into())])).unwrap_or_default();
        if regexp {
            args.to_vec()
        } else {
            args.iter().map(|s| case_independent(s)).collect()
        }
    };

    if terse {
        for entry in &active_a {
            let mut s = entry.full_name.clone();
            if let Some(o) = &entry.orig_user_name {
                s = format!("{s}\n{o}");
            }
            for p in &wanted {
                if lfind(&s, p) {
                    let kind = entry.module_kind_t.as_ref().map(|k| k.kind.clone());
                    let forb = entry.forbidden_t.as_ref().map(|f| f.forbidden_state.clone());
                    echo(&format!("{}\n", utils::decorate_module(&s, kind.as_deref(), forb.as_deref())));
                }
            }
        }
        dbg::fini("List");
        return;
    }

    let mut b: Vec<String> = vec!["\n".into(), msg, msg2.clone(), "\n".into()];
    let mut kk = 0usize;
    let mut legend_t: std::collections::BTreeMap<String, String> = Default::default();
    let show_hidden = MRC::show_hidden();
    let mut have_hidden_l = false;
    let mut a: Vec<Vec<String>> = Vec::new();

    for entry in &active_a {
        let orig = entry.orig_user_name.clone().unwrap_or_default();
        let mkt = entry.module_kind_t.clone().unwrap_or_default();
        // A hidden module loaded by an alias name (module_virtual or
        // module_alias + hide_version) stays visible even with hidden_loaded.
        let is_virtual = !orig.is_empty() && mkt.kind == "hidden";
        let mut show_me = true;
        if mkt.hidden_loaded && !is_virtual {
            show_me = show_hidden;
            have_hidden_l = !show_hidden;
        }
        for p in &wanted {
            if show_me && (lfind(&entry.full_name, p) || lfind(&orig, p)) {
                kk += 1;
                a.push(mt.borrow().list_w_property(kk, &entry.sn, "short", &mut legend_t));
            }
        }
    }

    if kk == 0 {
        b.push(i18n0("noneFound"));
    } else if !a.is_empty() {
        b.push(column_tbl(CtTbl::D2(a), 0, cw, true));
        b.push("\n".into());
    }

    if !legend_t.is_empty() {
        b.push(i18n0("Where"));
        let rows: Vec<Vec<String>> =
            legend_t.iter().map(|(k, v)| vec![format!("   {}:", k), v.clone()]).collect();
        let bt = BeautifulTbl::new(BeautifulTblArgs { tbl: rows, column: term_width() - 1, ..Default::default() });
        b.push(bt.build_tbl());
        b.push("\n".into());
    }
    if have_hidden_l {
        b.push(i18n0("m_Hidden_loaded"));
    }

    let mut a: Vec<Vec<String>> = Vec::new();
    let mut kk = 0;
    for entry in &inactive_a {
        for p in &wanted {
            if lfind(&entry.full_name, p) {
                kk += 1;
                a.push(vec![format!("  {kk})"), entry.user_name.clone()]);
            }
        }
    }
    if !a.is_empty() {
        b.push(i18n0("Inactive"));
        b.push(msg2);
        b.push("\n".into());
        b.push(column_tbl(CtTbl::D2(a), 0, cw, false));
        b.push("\n".into());
    }

    let b = msg_hook("list", b);
    echo(&b.concat());
    dbg::fini("List");
}

fn k_str(k: &LKey) -> String {
    match k {
        LKey::Str(s) => s.clone(),
        LKey::Int(i) => i.to_string(),
        LKey::Bool(b) => b.to_string(),
    }
}

/// l_usrLoad(argA, check_must_load)
fn l_usr_load(args: &[String], check_must_load: bool) -> Vec<bool> {
    dbg::start(&["l_usrLoad(argA, check_must_load: ", &check_must_load.to_string(), ")"]);
    MRC::set_display_mode("all");
    let mut u_a = Vec::new();
    let mut l_a = Vec::new();
    for v in args {
        if v == "-" {
            lmod_message("e_Illegal_option", &[("v", v.clone().into())]);
            utils::os_exit(1);
        }
        if let Some(rest) = v.strip_prefix('-') {
            u_a.push(mref("mt", rest));
        } else {
            l_a.push(mref("load", v.strip_prefix('+').unwrap_or(v)));
        }
    }
    if !u_a.is_empty() {
        unload_usr_internal(&u_a, false);
    }

    let mut b = Vec::new();
    if !l_a.is_empty() {
        let var_t = FrameStk::singleton().borrow().var_t();
        let undef = match var_t.borrow().get(MODULE_PATH) {
            None => true,
            Some(v) => match v.expand().0 {
                crate::var::VarValue::Str(s) => s.is_empty(),
                crate::var::VarValue::False => true,
                _ => false,
            },
        };
        if undef {
            lmod_warning("w_Undef_MPATH", &[]);
        }
        mc::mcp_stack_push(mcp());
        set_mcp(MCP());
        dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
        mc::set_original_user_request(&*mcp(), &l_a);
        b = mcp().load_usr(&l_a);
        if utils::have_warnings() && check_must_load {
            mc::must_load(&*mcp());
        }
        set_mcp(mc::mcp_stack_pop());
    }
    dbg::fini("l_usrLoad");
    b
}

/// Load_Try(...): `module try-load`.
pub fn load_try(args: &[String]) {
    dbg::start(&["Load_Try(", &args.join(", "), ")"]);
    l_usr_load(args, false);
    dbg::fini("Load_Try");
}

/// Load_Usr(...): `module load`.
pub fn load_usr(args: &[String]) {
    dbg::start(&["Load_Usr(", &args.join(", "), ")"]);
    l_usr_load(args, true);
    dbg::fini("Load_Usr");
}

/// Purge_Usr(): `module purge`.
pub fn purge_usr(_args: &[String]) {
    dbg::start(&["Purge_Usr()"]);
    purge(false);
    dbg::fini("Purge_Usr");
}

/// purgeFlg(): true while a purge is running (also used by Hub:unload).
/// MainControl.lua defines it last, so its version is the one Lmod uses.
pub fn purge_flg() -> bool {
    mc::purge_flg()
}

/// Purge(force): unload all loaded modules.
fn purge(force: bool) {
    dbg::start(&["Purge(force = ", &force.to_string(), ")"]);
    mcp().purge(force);
    dbg::fini("Purge");
}

/// Refresh(): `module refresh`.
pub fn refresh(_args: &[String]) {
    dbg::start(&["Refresh()"]);
    Hub::singleton().borrow().refresh();
    dbg::fini("Refresh");
}

/// Reset(msg): `module reset`.
pub fn reset(_args: &[String]) {
    l_reset(true);
}

/// Reset(msg) body: `print_msg` is `msg ~= false`.
fn l_reset(print_msg: bool) {
    dbg::start(&["Reset()"]);
    let default = cosmic::value("LMOD_SYSTEM_DEFAULT_MODULES").unwrap_or_default();
    if default.is_empty() {
        lmod_error_exit(Some(&i18n0("w_SYS_DFLT_EMPTY")));
    }
    purge(true);
    let fstk = FrameStk::singleton();
    let mt = fstk.borrow().mt();
    let old_mpath_a = mt.borrow().module_path_a().to_vec();
    fstk.borrow_mut().reset_mpath2system();
    let new_mpath_a = mt.borrow().module_path_a().to_vec();

    // oldMpathT: path -> last index in the old list, minus the new paths.
    let mut old_t: BTreeMap<&String, usize> = BTreeMap::new();
    for (i, p) in old_mpath_a.iter().enumerate() {
        old_t.insert(p, i + 1);
    }
    let mut b: Vec<(&String, usize)> = old_t.into_iter().filter(|(p, _)| !new_mpath_a.contains(p)).collect();
    b.sort_by_key(|x| x.1);
    let path_a = if b.is_empty() { "None".to_string() } else { b.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" ") };

    dbg::print(&["default: \"", &default, "\"\n"]);
    let default = gsub(&gsub(&trim(&default), " *, *", ":"), " +", ":");

    if print_msg && !utils::quiet() {
        err_write(&i18n("m_Reset_SysDflt", &msg_args(&[("pathA", path_a.into())])).unwrap_or_default());
    }
    if default != "__NO_SYSTEM_DEFAULT_MODULES__" {
        let a = split(&default, ":");
        if !a.is_empty() {
            load_usr(&a);
        }
        dbg::fini("Reset");
    }
}

/// l_collectionDir(mode)
fn l_collection_dir(write: bool) -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut a = vec![path_join(&[&home, ".config/lmod"])];
    if !write {
        a.push(path_join(&[&home, ".lmod.d"]));
    }
    a
}

/// l_find_a_collection(collectionName): the newest file of that name.
fn l_find_a_collection(name: &str) -> Option<String> {
    let mut result = None;
    let mut time_stamp = 0;
    for p in l_collection_dir(false) {
        let path = path_join(&[&p, name]);
        if is_file(&path) {
            if let Some(m) = mtime(&path).filter(|m| *m > time_stamp) {
                time_stamp = m;
                result = Some(path);
            }
        }
    }
    result
}

/// CollectionLst(collection): `module describe`.
pub fn collection_lst(args: &[String]) {
    let collection = args.first().cloned().unwrap_or_else(|| "default".into());
    dbg::start(&["CollectionLst(", &collection, ")"]);
    let mt = FrameStk::singleton().borrow().mt();
    let cw = cwidth();
    let path = l_find_a_collection(&collection);
    let (a, use_path_a) = mt.borrow().report_contents(path.as_deref());
    if master_tbl().borrow().terse {
        for p in use_path_a.iter().rev() {
            echo(&format!("module use {p}\n"));
        }
        for m in &a {
            echo(&format!("{m}\n"));
        }
    } else {
        if a.is_empty() {
            lmod_warning("w_No_Coll", &[("collection", collection.into())]);
            dbg::fini("CollectionLst");
            return;
        }
        echo(&i18n("coll_contains", &msg_args(&[("collection", collection.into())])).unwrap_or_default());
        if !use_path_a.is_empty() {
            if let Some(m) = i18n("coll_use_paths", &LTbl::new()) {
                echo(&m);
            }
            for p in use_path_a.iter().rev() {
                echo(&format!("   module use {p}\n"));
            }
            if let Some(m) = i18n("coll_modules", &LTbl::new()) {
                echo(&m);
            }
        }
        let b: Vec<Vec<String>> = a.iter().enumerate().map(|(i, m)| vec![format!("   {})", i + 1), m.clone()]).collect();
        shell().echo(&[&column_tbl(CtTbl::D2(b), 0, cw, false), "\n"]);
    }
    dbg::fini("CollectionLst");
}

/// `"." .. LMOD_SYSTEM_NAME` or "".
fn sname() -> String {
    cosmic::value("LMOD_SYSTEM_NAME").map_or_else(String::new, |s| format!(".{s}"))
}

/// GetDefault(collection): `module getdefault`.
pub fn get_default(args: &[String]) {
    let collection = args.first().cloned().unwrap_or_else(|| "default".into());
    dbg::start(&["GetDefault(", &collection, ")"]);
    let path = l_find_a_collection(&format!("{collection}{}", sname()));
    if path.is_none() {
        lmod_error("e_Unknown_Coll", &[("collection", collection.clone().into())]);
    }
    let mt = FrameStk::singleton().borrow().mt();
    MT::get_mt_from_file(&mt, &MtFromFileArgs { fn_: path.unwrap_or_default(), msg: None, name: collection });
    dbg::fini("GetDefault");
}

/// Restore(collection): `module restore`.
pub fn restore(args: &[String]) {
    let mut collection = args.first().cloned();
    dbg::start(&["Restore(", collection.as_deref().unwrap_or("nil"), ")"]);
    let system_name = cosmic::value("LMOD_SYSTEM_NAME");
    let (mut my_name, sname, msg_tail) = match &system_name {
        None => ("(empty)".to_string(), String::new(), String::new()),
        Some(s) => ("default".to_string(), format!(".{s}"), format!(", for system: \"{s}\"")),
    };
    let mut path = None;
    match collection.as_deref() {
        None => {
            path = l_find_a_collection(&format!("default{sname}"));
            if path.is_none() {
                collection = Some("system".into());
                my_name = "system".into();
            } else {
                my_name = "default".into();
            }
        }
        Some("system") => {}
        Some(c) => {
            my_name = c.to_string();
            path = l_find_a_collection(&format!("{c}{sname}"));
            if path.is_none() {
                lmod_error("e_Unknown_Coll", &[("collection", c.into())]);
            }
        }
    }

    if barefilename(&my_name).contains('.') {
        lmod_error("e_No_Period_Allowed", &[("collection", sv(collection.clone()))]);
    }

    let is_system = collection.as_deref() == Some("system");
    let mut msg = if is_system {
        Some(format!("system default{msg_tail}"))
    } else {
        let c = collection.get_or_insert_with(|| "default".into());
        Some(format!("user's {c}{msg_tail}"))
    };
    {
        let o = master_tbl();
        let o = o.borrow();
        if o.quiet || o.initial {
            msg = None;
        }
    }

    if is_system {
        l_reset(msg.is_some());
    } else {
        MRC::set_display_mode("all");
        let mt = FrameStk::singleton().borrow().mt();
        let results = MT::get_mt_from_file(
            &mt,
            &MtFromFileArgs { fn_: path.clone().unwrap_or_default(), msg: msg.clone(), name: my_name.clone() },
        );
        if !results && collection.as_deref() == Some("default") {
            l_reset(msg.is_some());
        }
    }

    let mut t = LTbl::new();
    t.insert("collection".into(), sv(collection));
    t.insert("name".into(), my_name.into());
    if let Some(p) = path {
        t.insert("fn".into(), p.into());
    }
    hook_ltbl("restore", &[LVal::Tbl(t)]);
    dbg::fini("Restore");
}

/// Save(...): `module save`.
pub fn save(args: &[String]) {
    let fstk = FrameStk::singleton();
    let mt = fstk.borrow().mt();
    let a = args.first().cloned().unwrap_or_else(|| "default".into());
    dbg::start(&["Save(", &args.join(", "), ")"]);

    let (sname, msg_tail) = match cosmic::value("LMOD_SYSTEM_NAME") {
        None => (String::new(), String::new()),
        Some(s) => (format!(".{s}"), i18n("m_For_System", &msg_args(&[("sname", s.clone().into())])).unwrap_or_default()),
    };

    if barefilename(&a).contains('.') {
        lmod_warning("w_No_dot_Coll", &[("name", a.into())]);
        dbg::fini("Save");
        return;
    }
    if a == "system" {
        lmod_warning("w_System_Reserved", &[]);
        dbg::fini("Save");
        return;
    }
    let active_a = names(mt.borrow().list("short", "active"));
    if active_a.is_empty() && !master_tbl().borrow().force {
        lmod_warning("w_Save_Empty_Coll", &[("name", a.into())]);
        dbg::fini("Save");
        return;
    }

    mt.borrow_mut().set_hash_sum();
    let var_t = fstk.borrow().var_t();
    if let Some(v) = var_t.borrow().get(MODULE_PATH) {
        let rc: LTbl = v.ref_count_t().into_iter().map(|(k, n)| (LKey::Str(k), LVal::Int(n))).collect();
        mt.borrow_mut().set_mpath_ref_count_t(rc);
    }

    let date = os_date();
    for path in l_collection_dir(true) {
        if std::fs::metadata(&path).is_err() {
            mkdir_recursive(&path);
        }
        let fn_ = path_join(&[&path, &format!("{a}{sname}")]);
        if is_file(&fn_) {
            let _ = std::fs::rename(&fn_, format!("{fn_}~"));
        }
        let body = format!(
            "-- -*- lua -*-\n-- created: {date} --\n-- Lmod {}\n{}",
            version::name(),
            mt.borrow().serialize_tbl(true)
        );
        let _ = std::fs::write(&fn_, body);
    }
    mt.borrow_mut().hide_mpath_ref_count_t();
    mt.borrow_mut().hide_hash();
    if !utils::quiet() {
        lmod_message("m_Save_Coll", &[("a", a.into()), ("msgTail", msg_tail.into())]);
    }
    dbg::fini("Save");
}

/// SaveList(...): `module savelist`.
pub fn save_list(_args: &[String]) {
    let cw = cwidth();
    let system_name = cosmic::value("LMOD_SYSTEM_NAME");
    let mut b = Vec::new();
    l_find_named_collections(&mut b, &l_collection_dir(false));
    if master_tbl().borrow().terse {
        for name in &b {
            echo(&format!("{name}\n"));
        }
        return;
    }
    let a: Vec<String> = b.iter().enumerate().map(|(k, name)| format!("{:3}) {name}", k + 1)).collect();
    let msg_hdr = system_name
        .map(|s| i18n("lmodSystemName", &msg_args(&[("name", s.into())])).unwrap_or_default())
        .unwrap_or_default();
    if !a.is_empty() {
        let s = [
            i18n("namedCollList", &msg_args(&[("msgHdr", msg_hdr.into())])).unwrap_or_default(),
            column_tbl(CtTbl::D1(a), 0, cw, false),
            "\n".into(),
        ];
        echo(&s.concat());
    } else {
        err_write(&i18n0("m_No_Named_Coll"));
    }
}

/// SearchCmd(...): `module search`.
pub fn search_cmd(args: &[String]) {
    lmod_message("m_No_Search_Cmd", &[("s", args.join(" ").into())]);
}

/// Show(...): `module show`.
pub fn show(args: &[String]) {
    dbg::start(&["Show(", &args.join(", "), ")"]);
    set_mcp(mc::build("show", None));
    set_prt_hdr(PrtHdr::Show);
    crate::lua::sandbox::with_lua(|lua| {
        let f = lua.create_function(|_, v: omnilua::Value| {
            crate::mc::show::show_exit(&crate::lua::bridge::to_string_opt(&v).unwrap_or_default());
            Ok(())
        });
        if let Ok(f) = f {
            let _ = crate::lua::sandbox::sandbox_set_os_exit(lua, omnilua::Value::Function(f));
        }
    });
    Hub::singleton().borrow().access(args);
    dbg::fini("Show");
}

/// SpiderCmd(...): `module spider`.
pub fn spider_cmd(args: &[String]) {
    dbg::start(&["SpiderCmd(", &args.join(", "), ")"]);
    MRC::set_display_mode("spider");
    let tbls = cache_build();
    let db_t = tbls.as_ref().map(|t| t.db_t.borrow().clone()).unwrap_or_default();
    let provided_by_t = tbls.as_ref().map(|t| t.provided_by_t.borrow().clone()).unwrap_or_default();
    let mut spider = Spider::new();
    let s = if args.is_empty() {
        spider.level0(&db_t, &provided_by_t)
    } else {
        let n = args.len();
        args.iter().enumerate().map(|(i, a)| spider.spider_search(&db_t, &provided_by_t, a, i + 1 == n)).collect::<String>()
    };
    if master_tbl().borrow().terse {
        echo(&format!("{}\n", gsub(&s, "\n+$", "")));
    } else {
        echo(&msg_hook("spider", vec![s]).concat());
    }
    dbg::fini("SpiderCmd");
}

/// Swap(...): `module swap`.
pub fn swap(args: &[String]) {
    let mut a = args.first().cloned().unwrap_or_default();
    let mut b = args.get(1).cloned().unwrap_or_default();
    let mt = FrameStk::singleton().borrow().mt();
    dbg::start(&["Swap(", &args.join(", "), ")"]);
    if args.len() != 2 {
        b = a.clone();
        a = mt.borrow().find_possible_sn(&a).1;
    }
    let mname = mref("mt", &a);
    let sn = mname.borrow_mut().sn();
    if !sn.as_deref().is_some_and(|s| mt.borrow().have(s, "any")) {
        lmod_error("e_Swap_Failed", &[("name", a.clone().into())]);
    }
    unload_internal(&[mname]);
    let m_a = vec![mref("load", &b)];
    let status = mcp().load_usr(&m_a);
    if !ok(&status) {
        mc::must_load(&*mcp());
    }
    // Register user loads so that Karl will be happy.
    let sn = m_a[0].borrow_mut().sn().unwrap_or_default();
    let usr_n = if master_tbl().borrow().latest { mt.borrow().full_name(&sn).unwrap_or_default() } else { b };
    mt.borrow_mut().user_load(&sn, &usr_n);
    dbg::fini("Swap");
}

/// TableList(): `module tablelist`.
pub fn table_list(_args: &[String]) {
    dbg::start(&["TableList()"]);
    let mt = FrameStk::singleton().borrow().mt();
    let mut t = LTbl::new();
    let active_a = names(mt.borrow().list("short", "active"));
    for v in &active_a {
        let mut m = MName::new("mt", v, None, None, None);
        let sn = m.sn().unwrap_or_default();
        let version = m.version().unwrap_or_default();
        t.insert(sn.into(), version.into());
    }
    let s = serialize_tbl(&Opts { name: Some("activeList".into()), indent: Some(String::new()), ..Default::default() }, &LVal::Tbl(t));
    err_write(&format!("{s}\n"));
    dbg::fini("TableList");
}

/// Disable(...): `module disable`.
pub fn disable(args: &[String]) {
    let path_a = l_collection_dir(false);
    let sname = sname();
    let default = ["default".to_string()];
    let args = if args.is_empty() { &default[..] } else { args };
    for name in args {
        echo(&i18n("m_Collection_disable", &msg_args(&[("name", name.clone().into())])).unwrap_or_default());
        for path in &path_a {
            let fn_ = path_join(&[path, &format!("{name}{sname}")]);
            let _ = std::fs::rename(&fn_, format!("{fn_}~"));
        }
    }
}

/// Update(): `module update` / `reload`.
pub fn update(_args: &[String]) {
    MRC::set_display_mode("all");
    Hub::singleton().borrow().reload_all(true);
}

/// The ArgT of `{ModulePath, v, delim=":", nodups=true, ...}`.
fn mpath_arg_t(cmd: &str, v: &str, extra: &[(&str, LVal)]) -> ArgT {
    let mut named = msg_args(extra);
    named.insert("delim".into(), ":".into());
    named.insert("nodups".into(), true.into());
    ArgT { cmd_name: cmd.into(), pos: vec![Some(MODULE_PATH.into()), Some(v.into())], named }
}

/// Use(...): `module use` (`use` is a Rust keyword).
pub fn use_(args: &[String]) {
    dbg::start(&["Use(", &args.join(", "), ")"]);
    let mt = FrameStk::singleton().borrow().mt();
    mc::mcp_stack_push(mcp());
    set_mcp(MCP());
    let mut append = false;
    let mut priority = 0.0;
    MRC::set_display_mode("all");
    dbg::print(&["using mcp: ", mcp().name(), "\n"]);

    let mut a = Vec::new();
    let mut it = args.iter();
    while let Some(v) = it.next() {
        match v.to_lowercase().as_str() {
            "-a" | "--append" => append = true,
            "--priority" => priority = it.next().and_then(|p| p.trim().parse::<f64>().ok()).unwrap_or(0.0),
            _ => a.push(v.clone()),
        }
    }
    for path in a {
        let mut v = path;
        if lfind(&v, "^-+") {
            lmod_warning("w_Possible_Bad_Dir", &[("dir", v.clone().into())]);
        }
        if !v.starts_with('/') {
            v = match std::fs::canonicalize(&v) {
                Ok(p) => p.to_string_lossy().into_owned(),
                Err(_) => {
                    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    path_join(&[&cwd, &v])
                }
            };
        }
        let prio = if priority.fract() == 0.0 { LVal::Int(priority as i64) } else { LVal::Num(priority) };
        let t = mpath_arg_t(if append { "append_path" } else { "prepend_path" }, &v, &[("priority", prio)]);
        if append {
            mcp().append_path(&t);
        } else {
            mcp().prepend_path(&t);
        }
    }
    if mt.borrow().change_mpath() {
        mt.borrow_mut().reset_mpath_change_flag();
        Hub::singleton().borrow().reload_all(false);
    }
    set_mcp(mc::mcp_stack_pop());
    dbg::fini("Use");
}

/// UnUse(...): `module unuse`.
pub fn un_use(args: &[String]) {
    dbg::start(&["UnUse(", &args.join(", "), ")"]);
    let mt = FrameStk::singleton().borrow().mt();
    MRC::set_display_mode("all");
    for v in args {
        MCP().remove_path(&mpath_arg_t("remove_path", v, &[("force", true.into())]));
    }
    if mt.borrow().change_mpath() {
        mt.borrow_mut().reset_mpath_change_flag();
        Hub::singleton().borrow().reload_all(false);
    }
    dbg::fini("UnUse");
}

/// UnLoad(...): `module unload`.
pub fn un_load(args: &[String]) {
    dbg::start(&["UnLoad(", &args.join(", "), ")"]);
    let m_a: Vec<MRef> = MName::build_a("mt", args.iter().map(|s| MNameArg::Name(s.clone())).collect())
        .into_iter()
        .map(|m| Rc::new(RefCell::new(m)))
        .collect();
    unload_usr_internal(&m_a, false);
    mc::must_load(&*mcp());
    dbg::fini("UnLoad");
}

/// Whatis(...): `module whatis`.
pub fn whatis(args: &[String]) {
    set_prt_hdr(PrtHdr::Empty);
    l_access("whatis", args);
}
