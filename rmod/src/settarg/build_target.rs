//! Port of settarg/BuildTarget.lua.

use std::collections::BTreeMap;
use crate::tools::bytes::var;

use crate::lval::{LKey, LTbl};
use crate::settarg::base_shell::SettargShell;
use crate::settarg::cmd_line_options::option_tbl;
use crate::settarg::get_uname::get_uname;
use crate::settarg::process_module_table::process_module_table;
use crate::settarg::stt::STT;
use crate::settarg::targ_value::{display_opt, TargValue};
use crate::settarg::utils::{find_file_in_tree, get_chunked, ipairs_str, lstr};
use crate::tools::file_ops::path_join;
use crate::tools::string_utils::split;

/// TARG_* name -> value; None is Lua false.
pub type TargTbl = BTreeMap<String, Option<TargValue>>;

/// settarg_rc.lua shipped with settarg; used when none sits next to the executable.
const DEFAULT_RC: &str = include_str!("../../../settarg/settarg_rc.lua");

/// BuildTarget module (functions only, no state).
pub struct BuildTarget;

impl BuildTarget {
    /// BuildTarget.default_MACH()
    pub fn default_mach() -> String {
        get_uname().mach_name
    }
    /// BuildTarget.default_OS()
    pub fn default_os() -> String {
        get_uname().os_name
    }
    /// BuildTarget.default_HOST(): the HostnameTbl parts of the host name.
    pub fn default_host() -> String {
        let host = get_uname().host_name;
        let host_a: Vec<&str> = host.split('.').collect();
        if host_a.len() == 1 {
            return host_a[0].to_string();
        }
        let o = option_tbl();
        let a: Vec<&str> = ipairs_str(&o.borrow().host_tbl)
            .iter()
            .filter_map(|v| v.parse::<f64>().ok())
            .filter(|&e| e >= 1.0 && e <= host_a.len() as f64)
            .map(|e| host_a[e as usize - 1])
            .collect();
        if a.is_empty() {
            host_a[0].to_string()
        } else {
            a.join(".")
        }
    }
    /// BuildTarget.default_BUILD_SCENARIO(); None is Lua nil.
    pub fn default_build_scenario() -> Option<String> {
        let stt = STT::stt();
        let state = stt.borrow().build_scenario_state.clone();
        if state.as_deref() != Some("unknown") {
            return state;
        }
        let u = get_uname();
        let o = option_tbl();
        let o = o.borrow();
        let get = |k: &str| o.build_scenario_tbl.get(&LKey::from(k)).and_then(lstr);
        let mut hostname = u.host_name.as_str();
        let v = loop {
            if let Some(v) = get(hostname) {
                break Some(v);
            }
            match hostname.find('.') {
                Some(i) => hostname = &hostname[i + 1..],
                None => break None,
            }
        };
        let v = v.or_else(|| get(&u.mach_name)).or_else(|| get(&u.mach_family_name)).or_else(|| get("default"));
        let v = v.unwrap_or_else(|| "empty".into());
        stt.borrow_mut().set_build_scenario_state(&v);
        Some(v)
    }
    /// BuildTarget.buildTbl(targetTbl): targetTbl kind -> position (-1 = done).
    pub fn build_tbl(target_tbl: &mut BTreeMap<String, i64>) -> TargTbl {
        let u = get_uname();
        let mut tbl = TargTbl::new();
        let val = |s: String| Some(TargValue::Value(s));
        for k in target_tbl.keys().cloned().collect::<Vec<_>>() {
            let up = k.to_uppercase();
            let key = format!("TARG_{up}");
            let v = var(&key).ok().or_else(|| match up.as_str() {
                "MACH" => Some(Self::default_mach()),
                "OS" => Some(Self::default_os()),
                "HOST" => Some(Self::default_host()),
                "BUILD_SCENARIO" => Self::default_build_scenario(),
                _ => None,
            });
            if let Some(v) = v {
                tbl.insert(key, val(v));
            }
        }
        tbl.insert("TARG_MACH".into(), val(u.mach_name.clone()));
        tbl.insert("TARG_MACH_DESCRIPT".into(), val(u.mach_descript.clone()));
        tbl.insert("TARG_OS_FAMILY".into(), val(u.os_name.split('-').next().unwrap().to_string()));
        tbl.insert("TARG_OS".into(), val(u.os_name.clone()));
        tbl.insert("TARG_HOST".into(), val(Self::default_host()));
        for k in ["mach", "mach_descript", "os", "os_family", "host"] {
            target_tbl.insert(k.into(), -1);
        }
        STT::stt().borrow().clear_env(&mut tbl, target_tbl);
        for v in ["build_scenario", "mach", "extra"] {
            if let Some(x) = target_tbl.get_mut(v) {
                *x = -1;
            }
        }
        tbl
    }

    /// BuildTarget.exec(shell): fills option_tbl().env_vars_tbl. Exits 1 on a bad config file.
    pub fn exec(_shell: &dyn SettargShell) {
        l_read_dot_files();
        let otbl = option_tbl();
        let stt = STT::stt();
        let mut env_vars: BTreeMap<String, Option<String>> = BTreeMap::new();
        otbl.borrow_mut().target_list.push("extra".into());
        let target_list = otbl.borrow().target_list.clone();
        let mut target_tbl: BTreeMap<String, i64> = BTreeMap::new();
        for (i, v) in target_list.iter().enumerate() {
            target_tbl.insert(v.clone(), i as i64 + 1);
        }
        let mut tbl = Self::build_tbl(&mut target_tbl);
        let pargs = otbl.borrow().pargs.join(" ");
        l_string2_tbl(&pargs, &mut tbl);
        process_module_table(get_chunked("_ModuleTable").as_deref(), &mut target_tbl, &mut tbl);

        tbl.insert("TARG_BUILD_SCENARIO".into(), stt.borrow().get_build_scenario().map(TargValue::Value));
        let (purge, rem) = (otbl.borrow().purge_flag, otbl.borrow().rem_options.clone());
        if purge {
            stt.borrow_mut().purge_extra_t();
        } else {
            stt.borrow_mut().remove_from_extra(&rem);
        }
        tbl.insert("TARG_EXTRA".into(), Some(TargValue::Value(stt.borrow().get_extra())));

        let o = otbl.borrow().clone();
        let mut entry_a: Vec<Option<TargValue>> = Vec::new();
        let mut a: Vec<String> = Vec::new();
        for v in &target_list {
            let k = format!("TARG_{}", v.to_uppercase());
            let kk = format!("{k}_FAMILY");
            match tbl.get(&k) {
                None => {
                    env_vars.insert(kk, None);
                }
                Some(entry) => {
                    entry_a.push(entry.clone());
                    a.push(display_opt(entry, true));
                    if o.family_tbl.contains(v) {
                        match entry {
                            Some(TargValue::Module { sn, .. }) => env_vars.insert(kk, Some(sn.clone())),
                            _ => env_vars.remove(&kk),
                        };
                    }
                }
            }
        }
        for (k, v) in &tbl {
            env_vars.insert(k.clone(), Some(display_opt(v, false)));
        }

        // target = concat(a,"_"):gsub("_+","_"):gsub("_$","")
        let mut target = String::new();
        for c in a.join("_").chars() {
            if !(c == '_' && target.ends_with('_')) {
                target.push(c);
            }
        }
        if target.ends_with('_') {
            target.pop();
        }
        env_vars.insert("TARG_SUMMARY".into(), Some(target.clone()));

        let mut targ: String = ipairs_str(&o.settarg_dir_tmpl)
            .into_iter()
            .map(|n| match n.strip_prefix('$') {
                None => n,
                Some("TARG_SUMMARY") => target.clone(),
                Some(name) => var(name).unwrap_or_default(),
            })
            .collect();
        if targ.starts_with('/') {
            targ.insert(0, '.');
        }
        env_vars.insert("TARG".into(), Some(targ));

        // Remove TARG_MACH when it is the same as the host.
        let mach = display_opt(&tbl["TARG_MACH"], false);
        if mach == get_uname().mach_name {
            if let Some(i) = entry_a.iter().position(|e| display_opt(e, false) == mach) {
                entry_a.remove(i);
            }
        }
        let aa: Vec<String> = entry_a
            .iter()
            .filter_map(|e| {
                let (name, version) = match e.as_ref()? {
                    TargValue::Value(v) => (v.clone(), None),
                    TargValue::Module { sn, version } => (sn.clone(), version.clone()),
                };
                let tname = o.title_tbl.get(&LKey::from(name.as_str())).and_then(lstr).unwrap_or(name);
                Some(match version.filter(|v| !v.is_empty()) {
                    Some(v) => format!("{tname}/{v}"),
                    None => tname,
                })
            })
            .collect();
        let s = aa.join(" ").trim_matches(crate::tools::column_table::is_space).to_string();
        let paren = if s.is_empty() { String::new() } else { format!("({s})") };
        env_vars.insert("TARG_TITLE_BAR".into(), Some(s));
        env_vars.insert("TARG_TITLE_BAR_PAREN".into(), Some(paren));

        if o.destroy_flag {
            for v in env_vars.values_mut() {
                *v = Some(String::new());
            }
            env_vars.insert("TARG_TITLE_BAR_PAREN".into(), Some(" ".into()));
        }
        if env_vars["TARG_TITLE_BAR_PAREN"].as_deref() == Some("") {
            env_vars.insert("TARG_TITLE_BAR_PAREN".into(), Some(" ".into()));
        }
        for v in stt.borrow().get_targ_a() {
            env_vars.entry(v.clone()).or_insert(None);
        }

        stt.borrow_mut().register_vars(&env_vars);
        let old_stt = get_chunked("_SettargTable").unwrap_or_default();
        let new_stt = stt.borrow().serialize_tbl(false);
        if old_stt != new_stt {
            env_vars.insert("_SettargTable_".into(), Some(new_stt));
        }
        otbl.borrow_mut().env_vars_tbl = env_vars;
    }
}

/// l_readDotFiles: run settarg_rc.lua and the user .settarg.lua files, merge into option_tbl().
fn l_read_dot_files() {
    let exec_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned())).unwrap_or_else(|| ".".into());
    let rc = var("LMOD_SETTARG_RC").ok().filter(|f| std::path::Path::new(f).is_file());
    let default_rc = path_join(&[&exec_dir, "settarg_rc.lua"]);
    let settarg_rc = rc.unwrap_or_else(|| default_rc.clone());
    let home = var("HOME").unwrap_or_default();
    let mut fns = vec![settarg_rc, path_join(&[&home, ".settarg.lua"]), path_join(&[&home, ".config/settarg/settarg.lua"])];
    if let Some(p) = find_file_in_tree(".settarg.lua") {
        if p != fns[1] {
            fns.push(p);
        }
    }

    let lua = crate::lua::host::new_lua();
    let g = lua.globals();
    let seed = "BuildScenarioTbl={} TitleTbl={} ModuleTbl={} TargetList={} NoFamilyList={} HostnameTbl={} TargPathLoc='first'";
    lua.load(seed).exec().expect("settarg seed");
    let global = |name: &str| -> LTbl {
        g.get::<_, omnilua::Value>(name).ok().and_then(|v| crate::lua::bridge::to_lval(&v)).and_then(|v| v.as_tbl().cloned()).unwrap_or_default()
    };
    let otbl = option_tbl();
    let mut o = otbl.borrow_mut();
    let mut module_mstr = LTbl::new();
    for f in &fns {
        let whole = match std::fs::read(crate::tools::bytes::path(f)) {
            Ok(b) => b,
            Err(_) if *f == default_rc => DEFAULT_RC.as_bytes().to_vec(),
            Err(_) => continue,
        };
        o.sttg_conf_fn_a.push(f.clone());
        if let Err(e) = lua.load(&whole).set_name(format!("@{f}")).exec() {
            eprint!("Error: Unable to load: {f}\n  {e}\n");
            std::process::exit(1);
        }
        o.targ_path_loc = g.get::<_, omnilua::Value>("TargPathLoc").ok().and_then(|v| crate::lua::bridge::to_lval(&v)).and_then(|v| lstr(&v));
        o.settarg_dir_tmpl.extend(global("SettargDirTemplate"));
        o.build_scenario_tbl.extend(global("BuildScenarioTbl"));
        o.host_tbl.extend(global("HostnameTbl"));
        o.title_tbl.extend(global("TitleTbl"));
        for (k, v) in global("ModuleTbl") {
            let kind = match &k {
                LKey::Str(s) => s.clone(),
                LKey::Int(n) => n.to_string(),
                LKey::Bool(b) => b.to_string(),
            };
            for s in v.as_tbl().map(ipairs_str).unwrap_or_default() {
                o.string_kind_tbl.entry(s).or_default().insert(kind.clone());
            }
            module_mstr.insert(k, v);
        }
        for k in module_mstr.keys() {
            if let LKey::Str(s) = k {
                o.family_tbl.insert(s.clone());
            }
        }
        for v in ipairs_str(&global("NoFamilyList")) {
            o.family_tbl.remove(&v);
        }
    }
    o.module_tbl = module_mstr;
    o.target_list = ipairs_str(&global("TargetList"));
    if let Ok(v) = var("LMOD_SETTARG_TARG_PATH_LOCATION") {
        o.targ_path_loc = Some(v);
    }
}

/// l_string2Tbl: sort command line words into TARG_* kinds or TARG_EXTRA.
fn l_string2_tbl(s: &str, tbl: &mut TargTbl) {
    let o = option_tbl();
    let o = o.borrow();
    let stt = STT::stt();
    for v in split(s, "%s+") {
        match o.string_kind_tbl.get(&v) {
            None => {
                if !v.is_empty() {
                    stt.borrow_mut().add2_extra_t(&v);
                }
            }
            Some(kinds) => {
                for kind in kinds {
                    let k = format!("TARG_{}", kind.to_uppercase());
                    if k == "TARG_BUILD_SCENARIO" {
                        stt.borrow_mut().set_build_scenario_state(&v);
                    }
                    tbl.insert(k, Some(TargValue::Value(v.clone())));
                }
            }
        }
    }
}
