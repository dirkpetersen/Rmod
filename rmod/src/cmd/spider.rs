//! Port of src/spider.in.lua.

use crate::cache::{Cache, CacheOpts, CacheTbls};
use crate::hook;
use crate::hub::Hub;
use crate::lua::bridge::to_lval;
use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::main_control;
use crate::mrc::MRC;
use crate::options::master_tbl;
use crate::shells::base_shell;
use crate::spider::Spider;
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::{extname, path_regularize};
use crate::tools::i18n::msg_args;
use crate::tools::json;
use crate::tools::lua_pattern::{find, gsub};
use crate::tools::optiks::{Action, OptType, Optiks, OptiksArgs, OptiksOption};
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use crate::tools::string_utils::split;
use crate::utils::{initialize_lmod, is_marked};
use std::io::Write;

fn out(s: &str) {
    let _ = std::io::stdout().write_all(&crate::tools::bytes::encode(s));
}
fn err(s: &str) {
    let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(s));
}
fn kstr(k: &LKey) -> String {
    match k {
        LKey::Str(s) => s.clone(),
        LKey::Int(i) => i.to_string(),
        LKey::Bool(b) => b.to_string(),
    }
}
fn sget<'a>(t: &'a LTbl, k: &str) -> Option<&'a str> {
    t.get(&k.into()).and_then(LVal::as_str)
}
/// serializeTbl{name = name, value = v, indent = true}
fn ser(name: &str, v: LVal) -> String {
    serialize_tbl(&Opts { name: Some(name.into()), indent: Some(String::new()), ..Default::default() }, &v)
}
/// `{ timestampFn }`
fn ts_val(timestamp_fn: Option<&str>) -> LVal {
    timestamp_fn.map_or(LVal::Bool(false), LVal::from)
}

pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    options(&args);
    let (pargs, version, debug, dbglvl, output_style, timestamp_fn) = {
        let m = master_tbl();
        let m = m.borrow();
        (m.pargs.clone(), m.version, m.debug, m.dbglvl.clone(), m.output_style.clone(), m.timestamp_fn.clone())
    };
    base_shell::set_shell(base_shell::build("bash"));
    let _hub = Hub::singleton_safe(false);

    if version {
        err(&crate::cmd::lmod::version());
        return 0;
    }

    let mut mpath_a = Vec::new();
    for v in &pargs {
        for path in split(v, ":") {
            let my_path = path_regularize(&path, false);
            if !my_path.starts_with('/') {
                err(&format!("Each path in MODULEPATH must be absolute: {path}\n"));
                return 1;
            }
            mpath_a.push(my_path);
        }
    }
    crate::tools::bytes::set_var("MODULEPATH", mpath_a.join(":"));

    if debug > 0 || dbglvl.is_some() {
        let lvl = dbglvl.and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(1);
        dbg::activate_debug(debug.max(lvl), None);
    }

    dbg::start(&["Spider main()"]);
    main_control::set_MCP(main_control::build("spider", None));
    main_control::set_MCPQ(main_control::build("quiet", None));
    main_control::set_mcp(main_control::build("spider", None));

    // initialize lmod with SitePackage and /etc/lmod/lmod_config.lua
    initialize_lmod();
    // Lua sets `colorize = plain` here; no report below calls colorize.

    let _mrc = MRC::singleton();
    MRC::set_display_mode("spider");

    // MRC uses $LMOD_MODULERC and ignores ~/.modulerc when building the cache.
    let cache = Cache::singleton(CacheOpts { dont_write: true, quiet: true, build_cache: true, build_fresh: true, no_mrc: true });
    let Some(tbls) = Cache::build(&cache, false) else { return 0 };

    if let Some(func) = report_for(&output_style) {
        func(&tbls, timestamp_fn.as_deref());
    }
    dbg::fini("");
    0
}

fn opt(name: &[&str], dest: &str, action: Action, default: Option<LVal>, help: Option<&str>) -> OptiksOption {
    OptiksOption {
        name: name.iter().map(|s| s.to_string()).collect(),
        dest: dest.into(),
        action,
        default,
        help: help.map(String::from),
        type_: OptType::String,
        system: false,
    }
}

/// options(): parse args into masterTbl (outputStyle, timestampFn, ...).
fn options(args: &[String]) {
    let mut p = Optiks::new(OptiksArgs {
        usage: Some("Usage: spider [options] moduledir ...".into()),
        version: Some("1.0".into()),
        error: Some(err),
        prt: Some(err),
        ..Default::default()
    });
    p.add_option(opt(&["-v", "--version"], "version", Action::StoreTrue, None, Some("Version info")));
    p.add_option(opt(&["-D"], "debug", Action::Count, None, Some("Program tracing written to stderr")));
    p.add_option(opt(&["-T", "--trace"], "trace", Action::StoreTrue, None, Some("Tracing")));
    p.add_option(opt(&["--regression_testing"], "rt", Action::StoreTrue, Some(false.into()), Some("Regression testing")));
    p.add_option(opt(&["--debug"], "dbglvl", Action::Store, None, Some("Program tracing written to stderr")));
    p.add_option(opt(
        &["-o", "--output"],
        "outputStyle",
        Action::Store,
        Some("list".into()),
        Some("Output Style: list, spiderT, dbT, reverseMapT, jsonReverseMapT, spider-json, softwarePage, jsonSoftwarePage, xmlSoftwarePage, xalt_rmapT"),
    ));
    p.add_option(opt(&["--timestampFn"], "timestampFn", Action::Store, Some(false.into()), Some("Absolute path to the timestamp file")));
    p.add_option(opt(&["-n", "--no_recursion"], "no_recursion", Action::StoreTrue, Some(false.into()), None));
    p.add_option(opt(&["--preload"], "preload", Action::StoreTrue, Some(false.into()), Some("Use preloaded modules to build reverseMapT")));
    let (opt_tbl, pargs) = p.parse(args);

    // Lua tests optionTbl.trace before it copies optTbl, so -T has no effect here.
    if master_tbl().borrow().trace {
        cosmic::assign("LMOD_TRACING", Some("yes".into()));
    }
    let m = master_tbl();
    let mut m = m.borrow_mut();
    for (k, v) in &opt_tbl {
        m.set(&kstr(k), v);
    }
    m.pargs = pargs;
}

/// One `-o` output style: l_rptList, l_rptSpiderT, l_rptDbT, ... (interpT).
type Report = fn(tbls: &CacheTbls, timestamp_fn: Option<&str>);

/// interpT: outputStyle name -> report function.
fn report_for(output_style: &str) -> Option<Report> {
    Some(match output_style {
        "list" => l_rpt_list,
        "moduleT" | "spiderT" => l_rpt_spider_t,
        "softwarePage" | "jsonSoftwarePage" => l_rpt_software_page_json,
        "xmlSoftwarePage" => l_rpt_software_page_xml,
        "softwarePageLua" => l_rpt_software_page_lua,
        "reverseMapT" | "reverseMap" => l_rpt_reverse_map_t,
        "jsonReverseMapT" | "jsonReverseMap" => l_rpt_reverse_map_t_json,
        "xalt_rmapT" | "xalt_rmap" => l_rpt_xalt_rmap_t_json,
        "spider-json" => l_rpt_db_t_json,
        "dbT" => l_rpt_db_t,
        _ => return None,
    })
}

fn l_rpt_list(tbls: &CacheTbls, _ts: Option<&str>) {
    for k in Spider::new().list_modules(&tbls.db_t.borrow()) {
        out(&format!("{k}\n"));
    }
}

fn l_rpt_spider_t(tbls: &CacheTbls, ts: Option<&str>) {
    let mut s = ser("timestampFn", LVal::Tbl(array([ts_val(ts)])));
    s += &MRC::singleton().borrow().export();
    s += &ser("spiderT", LVal::Tbl(tbls.spider_t.borrow().clone()));
    s += &ser("mpathMapT", LVal::Tbl(tbls.mpath_map_t.borrow().clone()));
    let broken_t = tbls.broken_t.borrow();
    if !broken_t.is_empty() {
        s += &ser("brokenT", LVal::Tbl(broken_t.clone()));
    }
    out(&s);
    out("\n");
}

fn l_rpt_db_t(tbls: &CacheTbls, ts: Option<&str>) {
    let mut s = ser("timestampFn", LVal::Tbl(array([ts_val(ts)])));
    s += &ser("dbT", LVal::Tbl(tbls.db_t.borrow().clone()));
    s += &ser("provideByT", LVal::Tbl(tbls.provided_by_t.borrow().clone()));
    out(&s);
    out("\n");
}

fn l_rpt_db_t_json(tbls: &CacheTbls, _ts: Option<&str>) {
    out(&format!("{}\n", json::encode(&LVal::Tbl(tbls.db_t.borrow().clone()))));
}

fn l_rpt_software_page_json(tbls: &CacheTbls, _ts: Option<&str>) {
    out(&format!("{}\n", json::encode(&LVal::Tbl(software_page(&tbls.db_t.borrow())))));
}

fn l_rpt_software_page_lua(tbls: &CacheTbls, _ts: Option<&str>) {
    out(&format!("{}\n", ser("spA", LVal::Tbl(software_page(&tbls.db_t.borrow())))));
}

fn l_rpt_software_page_xml(tbls: &CacheTbls, _ts: Option<&str>) {
    out(&format!("{}\n", xml_software_page(&tbls.db_t.borrow())));
}

fn l_rpt_reverse_map_t(tbls: &CacheTbls, ts: Option<&str>) {
    let reverse_map_t = l_build_reverse_map_t(&tbls.db_t.borrow());
    let lib_a = l_build_lib_map_a(&reverse_map_t);
    let mut s = ser("timestampFn", LVal::Tbl(array([ts_val(ts)])));
    s += &ser("reverseMapT", LVal::Tbl(reverse_map_t));
    s += &ser("xlibmap", LVal::Tbl(array(lib_a.into_iter().map(LVal::from))));
    out(&s);
    out("\n");
}

fn l_rpt_reverse_map_t_json(tbls: &CacheTbls, ts: Option<&str>) {
    let reverse_map_t = l_build_reverse_map_t(&tbls.db_t.borrow());
    let lib_a = l_build_lib_map_a(&reverse_map_t);
    let mut t = LTbl::new();
    t.insert("timestampFn".into(), ts_val(ts));
    t.insert("reverseMapT".into(), LVal::Tbl(reverse_map_t));
    t.insert("xlibmap".into(), LVal::Tbl(array(lib_a.into_iter().map(LVal::from))));
    out(&format!("{}\n", json::encode(&LVal::Tbl(t))));
}

fn l_rpt_xalt_rmap_t_json(tbls: &CacheTbls, _ts: Option<&str>) {
    let reverse_map_t = l_build_reverse_map_t(&tbls.db_t.borrow());
    let lib_a = l_build_lib_map_a(&reverse_map_t);
    let mut t = LTbl::new();
    t.insert("reverseMapT".into(), LVal::Tbl(l_build_xalt_rmap_t(&reverse_map_t)));
    t.insert("xlibmap".into(), LVal::Tbl(array(lib_a.into_iter().map(LVal::from))));
    out(&format!("{}\n", json::encode(&LVal::Tbl(t))));
}

/// Array part of a Lua table value as strings.
fn str_list(v: &LVal) -> Vec<String> {
    let Some(t) = v.as_tbl() else { return Vec::new() };
    (1..=tbl_len(t) as i64).filter_map(|i| t.get(&LKey::Int(i)).map(LVal::to_lua_string)).collect()
}

/// l_keepThisPath(path, dirA, keepA, ignoreA)
fn l_keep_this_path(path: &str, dir_a: Option<&LTbl>, keep_a: &[String], ignore_a: &[String]) -> bool {
    let starts = |k: &str| find(path, k, 1, true).is_some_and(|(i, _, _)| i == 1);
    if let Some(dir_a) = dir_a {
        if !dir_a.keys().any(|k| starts(&kstr(k))) {
            return false;
        }
    }
    if keep_a.iter().any(|k| starts(k)) {
        return true;
    }
    !ignore_a.iter().any(|k| starts(k))
}

/// l_add2map(entry, tbl, dirA, moduleFn, kind, rmapT)
fn l_add2map(entry: &LTbl, tbl: &LTbl, dir_a: Option<&LTbl>, module_fn: &str, kind: &str, rmap_t: &mut LTbl) {
    let r = hook::apply("reverseMapPathFilter", &[]);
    let lists: Vec<Option<LVal>> = (0..2).map(|i| r.get(i).and_then(to_lval).filter(|v| v.as_tbl().is_some())).collect();
    for (v, name) in lists.iter().zip(["keepA", "ignoreA"]) {
        if v.is_none() {
            let mut t = msg_args(&[("name", name.into())]);
            t.insert("msg".into(), "e_No_table".into());
            main_control::mcp().error(&t);
        }
    }
    let keep_a = lists[0].as_ref().map(str_list).unwrap_or_default();
    let ignore_a = lists[1].as_ref().map(str_list).unwrap_or_default();

    for path in tbl.keys().map(kstr) {
        let is_dir = std::fs::metadata(crate::tools::bytes::path(&path)).is_ok_and(|m| m.is_dir());
        if !(l_keep_this_path(&path, dir_a, &keep_a, &ignore_a) && is_dir) {
            continue;
        }
        let mut t = rmap_t.get(&path.clone().into()).and_then(LVal::as_tbl).cloned().unwrap_or_else(|| {
            let mut t = LTbl::new();
            t.insert("pkg".into(), sget(entry, "fullName").unwrap_or("").into());
            t.insert("kind".into(), kind.into());
            t.insert("moduleFn".into(), module_fn.into());
            t.insert("flavorT".into(), LVal::Tbl(LTbl::new()));
            t
        });
        let mut flavor_t = t.get(&"flavorT".into()).and_then(LVal::as_tbl).cloned().unwrap_or_default();
        match entry.get(&"parentAA".into()).and_then(LVal::as_tbl) {
            None => {
                flavor_t.insert("default".into(), true.into());
            }
            Some(parent_aa) => {
                for i in 1..=tbl_len(parent_aa) as i64 {
                    let mut a = vec!["default".to_string()];
                    a.extend(parent_aa.get(&LKey::Int(i)).map(str_list).unwrap_or_default());
                    flavor_t.insert(a.join(":").into(), true.into());
                }
            }
        }
        t.insert("flavorT".into(), LVal::Tbl(flavor_t));
        if let Some(p2) = std::fs::canonicalize(crate::tools::bytes::path(&path)).ok().map(|p| crate::tools::bytes::decode_os(p.as_os_str())) {
            if p2 != path {
                rmap_t.insert(p2.into(), LVal::Tbl(t.clone()));
            }
        }
        rmap_t.insert(path.into(), LVal::Tbl(t));
    }
}

/// l_buildReverseMapT(dbT): path -> module reverse map.
fn l_build_reverse_map_t(db_t: &LTbl) -> LTbl {
    dbg::start(&["l_buildReverseMapT(dbT)"]);
    let mut reverse_map_t = LTbl::new();
    for vvv in db_t.values().filter_map(LVal::as_tbl) {
        for (fk, entry) in vvv {
            let Some(entry) = entry.as_tbl() else { continue };
            let fn_ = kstr(fk);
            let dir_a = entry.get(&"dirA".into()).and_then(LVal::as_tbl);
            for (key, kind) in [("pathA", "bin"), ("lpathA", "lib"), ("dirA", "dir")] {
                if let Some(t) = entry.get(&key.into()).and_then(LVal::as_tbl) {
                    l_add2map(entry, t, dir_a, &fn_, kind, &mut reverse_map_t);
                }
            }
        }
    }
    for vv in reverse_map_t.values_mut().filter_map(LVal::as_tbl_mut) {
        let flavor: Vec<LVal> = vv.remove(&"flavorT".into()).and_then(|f| f.as_tbl().map(|f| f.keys().map(|k| kstr(k).into()).collect())).unwrap_or_default();
        vv.insert("flavor".into(), LVal::Tbl(array(flavor)));
    }
    dbg::fini("l_buildReverseMapT");
    reverse_map_t
}

/// l_buildXALTrmapT(reverseMapT): path -> "pkg(flavor)".
fn l_build_xalt_rmap_t(reverse_map_t: &LTbl) -> LTbl {
    let mut rmap_t = LTbl::new();
    for (path, entry) in reverse_map_t {
        let Some(entry) = entry.as_tbl() else { continue };
        let mut value = sget(entry, "pkg").unwrap_or("").to_string();
        let flavor = entry.get(&"flavor".into()).map(str_list).and_then(|f| f.into_iter().next()).unwrap_or_default();
        let flavor = gsub(&flavor, "default:?", "");
        if !flavor.is_empty() {
            value = format!("{value}({flavor})");
        }
        rmap_t.insert(path.clone(), value.into());
    }
    rmap_t
}

/// l_buildLibMapA(reverseMapT): library file names in the "lib" dirs.
fn l_build_lib_map_a(reverse_map_t: &LTbl) -> Vec<String> {
    let mut lib_t = std::collections::BTreeSet::new();
    for (path, v) in reverse_map_t {
        if v.as_tbl().and_then(|v| sget(v, "kind")) != Some("lib") {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(crate::tools::bytes::path(kstr(path))) else { continue };
        for f in rd.flatten() {
            let file = crate::tools::bytes::decode_os(f.file_name());
            if matches!(extname(&file).as_str(), ".a" | ".so" | ".dylib") {
                lib_t.insert(file);
            }
        }
    }
    lib_t.into_iter().collect()
}

/// softwarePage(dbT): spA for the json/lua software page.
fn software_page(db_t: &LTbl) -> LTbl {
    array(db_t.iter().filter_map(|(name, vv)| Some(LVal::Tbl(convert_entry(&kstr(name), vv.as_tbl()?)))))
}

/// convertEntry(name, vv, spA): one package with its versions in wV order.
fn convert_entry(name: &str, vv: &LTbl) -> LTbl {
    const TOP_KEY_T: [(&str, &str); 5] =
        [("Category", "categories"), ("Description", "description"), ("Keyword", "keywords"), ("Name", "displayName"), ("URL", "url")];
    const KEY_T: [(&str, &str); 10] = [
        ("Version", "versionName"),
        ("Description", "description"),
        ("fullName", "full"),
        ("help", "help"),
        ("parentAA", "parent"),
        ("wV", "wV"),
        ("hidden", "hidden"),
        ("family", "family"),
        ("propT", "properties"),
        ("provides", "provides"),
    ];
    let mut entry = LTbl::new();
    entry.insert("package".into(), name.into());
    let mut wv = " ".to_string(); // the lowest possible value for a pV

    let mut a: Vec<(&LKey, &LTbl)> = vv.iter().filter_map(|(k, v)| Some((k, v.as_tbl()?))).collect();
    a.sort_by(|x, y| sget(x.1, "wV").cmp(&sget(y.1, "wV")));

    let mut version_a = Vec::new();
    for (mf_path, v) in a {
        let mut vt = LTbl::new();
        vt.insert("path".into(), kstr(mf_path).into());
        let v_wv = sget(v, "wV").unwrap_or("");
        if v_wv > wv.as_str() {
            wv = v_wv.into();
            for (top_key, new_key) in TOP_KEY_T {
                match v.get(&top_key.into()) {
                    Some(x) => entry.insert(new_key.into(), x.clone()),
                    None => entry.remove(&new_key.into()),
                };
            }
            match v.get(&"Version".into()) {
                Some(x) => entry.insert("defaultVersionName".into(), x.clone()),
                None => entry.remove(&"defaultVersionName".into()),
            };
        }
        for (key, new_key) in KEY_T {
            if let Some(x) = v.get(&key.into()).filter(|x| x.truthy()) {
                vt.insert(new_key.into(), x.clone());
            }
        }
        vt.insert("canonicalVersionString".into(), "".into());
        if v.get(&"Version".into()).is_some_and(LVal::truthy) {
            match v.get(&"pV".into()) {
                Some(pv) => vt.insert("canonicalVersionString".into(), pv.clone()),
                None => vt.remove(&"canonicalVersionString".into()),
            };
        }
        if let Some(w) = sget(v, "wV") {
            vt.insert("markedDefault".into(), is_marked(w).into());
        }
        if !vt.get(&"hidden".into()).is_some_and(LVal::truthy) {
            version_a.push(LVal::Tbl(vt));
        }
    }
    entry.insert("versions".into(), LVal::Tbl(array(version_a)));
    entry
}

/// xmlSoftwarePage(dbT)
// shortcut: Lmod needs the LuaXML module, which it does not ship, so this
// style fails in Lua too; Rmod reports that and exits. Port it if a site asks.
fn xml_software_page(_db_t: &LTbl) -> String {
    err("module 'LuaXML' not found\n");
    crate::utils::os_exit(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_this_path() {
        let keep = vec!["/usr/keep".to_string()];
        let ignore = vec!["/usr".to_string()];
        assert!(l_keep_this_path("/usr/keep/bin", None, &keep, &ignore));
        assert!(!l_keep_this_path("/usr/bin", None, &keep, &ignore));
        assert!(l_keep_this_path("/opt/x", None, &keep, &ignore));
        let mut dir_a = LTbl::new();
        dir_a.insert("/apps".into(), LVal::Int(1));
        assert!(!l_keep_this_path("/opt/x", Some(&dir_a), &keep, &ignore));
        assert!(l_keep_this_path("/apps/x/bin", Some(&dir_a), &keep, &ignore));
    }

    #[test]
    fn xalt_rmap() {
        let mut e = LTbl::new();
        e.insert("pkg".into(), "mpich/3.1".into());
        e.insert("flavor".into(), LVal::Tbl(array(["default:gcc/4.8".into(), "default".into()])));
        let mut e2 = LTbl::new();
        e2.insert("pkg".into(), "gcc/4.8".into());
        e2.insert("flavor".into(), LVal::Tbl(array(["default".into()])));
        let mut r = LTbl::new();
        r.insert("/a".into(), LVal::Tbl(e));
        r.insert("/b".into(), LVal::Tbl(e2));
        let x = l_build_xalt_rmap_t(&r);
        assert_eq!(x.get(&"/a".into()), Some(&LVal::from("mpich/3.1(gcc/4.8)")));
        assert_eq!(x.get(&"/b".into()), Some(&LVal::from("gcc/4.8")));
    }
}
