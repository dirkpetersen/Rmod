//! Port of src/MRC.lua.
//!
//! Module RC data: aliases, version maps, hidden and forbidden rules from
//! the LMOD_MODULERC files (global) and from .modulerc files (per mpath,
//! `__mpathT`). The per-mpath and rule tables are free-form and go through
//! the spider cache (export/import), so they stay `LTbl`.

use crate::lval::{array, LKey, LTbl, LVal};
use crate::module_a::FileA;
use crate::tools::dbg;
use crate::tools::i18n::msg_args;
use crate::tools::lua_pattern;
use crate::tools::string_utils::split;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// moduleKindT: { kind = "normal"|"hidden"|"soft"|"hard", hidden_loaded = bool }.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModuleKindT {
    pub kind: String,
    pub hidden_loaded: bool,
}

/// Result of MRC:isForbidden() (stored as forbiddenT in MT entries).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForbiddenT {
    pub forbidden_state: String, // forbiddenState: "normal"|"forbid"|"nearly"
    pub message: Option<String>,
    pub nearlymessage: Option<String>,
    pub after: Option<String>,
}

/// The modT argument of isVisible/isForbidden.
#[derive(Debug, Clone, Default)]
pub struct ModT {
    pub full_name: String,
    pub sn: String,
    pub fn_: Option<String>,
    pub mpath: Option<String>,
    pub mpath_a: Option<Vec<String>>,
    /// visibleT: kind -> true (e.g. soft, hidden).
    pub visible_t: BTreeMap<String, bool>,
}

/// Result of MRC:isVisible().
#[derive(Debug, Clone, Default)]
pub struct VisibleResult {
    pub is_visible: bool,
    pub count: bool,
    pub module_kind_t: ModuleKindT,
}

pub struct MRC {
    mpath_t: LTbl,                           // __mpathT: mpath -> tblName -> key -> value
    version2mod_t: BTreeMap<String, String>, // __version2modT
    alias2mod_t: BTreeMap<String, String>,   // __alias2modT
    virtual2mod_t: BTreeMap<String, String>, // __virtual2modT
    full_name_dflt_t: LTbl,                  // __fullNameDfltT: tree of {weight, tree}
    #[allow(dead_code)]
    default_t: BTreeMap<String, String>, // __defaultT (never filled in Lmod either)
    forbidden_t: LTbl,                   // __forbiddenT
    forbidden_rx_t: LTbl,                // __forbiddenRxT
    hidden_t: LTbl,                      // __hiddenT
    hidden_rx_t: LTbl,                   // __hiddenRxT
    mod2version_t: Option<BTreeMap<String, String>>,       // __mod2versionT
    full2aliases_t: Option<BTreeMap<String, Vec<String>>>, // __full2aliasesT
}

/// One file of getModuleRCT(): (path, weight "s" or "u").
pub type RcFile = (String, String);

thread_local! {
    static S_MRC: RefCell<Option<Rc<RefCell<MRC>>>> = const { RefCell::new(None) };
    static S_EPOCH: RefCell<Option<i64>> = const { RefCell::new(None) };
    static S_SHOW_HIDDEN_T: RefCell<Option<BTreeMap<String, bool>>> = const { RefCell::new(None) };
    static S_DISPLAY_MODE: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn k(s: &str) -> LKey {
    LKey::Str(s.to_string())
}

fn get<'a>(t: &'a LTbl, key: &str) -> Option<&'a LVal> {
    t.get(&k(key))
}

fn get_str<'a>(t: &'a LTbl, key: &str) -> Option<&'a str> {
    get(t, key).and_then(LVal::as_str)
}

fn get_tbl<'a>(t: &'a LTbl, key: &str) -> Option<&'a LTbl> {
    get(t, key).and_then(LVal::as_tbl)
}

fn hidden_kind() -> LTbl {
    LTbl::from([(k("kind"), LVal::from("hidden"))])
}

fn lmod_error(kv: &[(&str, LVal)]) {
    crate::main_control::mcp().error(&msg_args(kv));
}

/// `(.*)/(.*)` captures: everything up to the last '/', and the rest.
fn split_last_slash(s: &str) -> Option<(&str, &str)> {
    s.rfind('/').map(|i| (&s[..i], &s[i + 1..]))
}

/// l_resolve_mfile(name, mfile)
fn resolve_mfile(name: &str, mfile: &str) -> String {
    if mfile.starts_with('/') {
        format!("{name}{mfile}")
    } else if mfile.starts_with('.') {
        format!("{name}/{mfile}")
    } else {
        mfile.to_string()
    }
}

/// l_save_su_weights(self, fullName, weight)
fn save_su_weights(full_name_dflt_t: &mut LTbl, full_name: &str, weight: &str) {
    let a = split(full_name, "/");
    let mut t = full_name_dflt_t;
    for (i, s) in a.iter().enumerate() {
        let node = t.entry(k(s)).or_insert_with(|| LVal::Tbl(LTbl::new()));
        let LVal::Tbl(node) = node else { return };
        if i + 1 == a.len() {
            node.insert(k("weight"), weight.into());
            return;
        }
        let tree = node.entry(k("tree")).or_insert_with(|| LVal::Tbl(LTbl::new()));
        let LVal::Tbl(tree) = tree else { return };
        t = tree;
    }
}

/// Walk fullNameDfltT along the '/' parts of `name`, the Lua way: a missing
/// part is skipped. Returns the final table when the last part was found.
fn walk_dflt_t<'a>(mut t: &'a LTbl, name: &str) -> Option<&'a LTbl> {
    let parts = split(name, "/");
    let mut found = false;
    for (i, s) in parts.iter().enumerate() {
        if let Some(LVal::Tbl(node)) = get(t, s) {
            t = get_tbl(node, "tree").unwrap_or(node);
            found = i + 1 == parts.len();
        }
    }
    found.then_some(t)
}

/// Replace the weight char after the last '/' of wV (or the first char).
fn put_weight(w_v: &str, weight: &str) -> String {
    match w_v.rfind('/') {
        Some(i) => format!("{}{}{}", &w_v[..=i], weight, w_v.get(i + 2..).unwrap_or("")),
        None => format!("{}{}", weight, w_v.get(1..).unwrap_or("")),
    }
}

/// l_find_all_su_defaults(k, t, b, resultA)
fn find_all_su_defaults(key: &str, t: &LVal, mut b: Vec<String>, result_a: &mut Vec<(String, String)>) {
    b.push(key.to_string());
    let t = t.as_tbl();
    if let Some(tree) = t.and_then(|t| get_tbl(t, "tree")) {
        for (kk, v) in tree {
            if let LKey::Str(kk) = kk {
                find_all_su_defaults(kk, v, b.clone(), result_a);
            }
        }
    } else if let Some(w) = t.and_then(|t| get_str(t, "weight")) {
        result_a.push((b.join("/"), w.to_string()));
    } else {
        lmod_error(&[("msg", "e_SU_defaults".into())]);
    }
}

/// l_convertStr2TM: strptime(tStr, "%Y-%m-%dT%H:%M") like glibc; None on failure.
fn strptime(t_str: &str) -> Option<[i32; 5]> {
    let b = t_str.as_bytes();
    let mut i = 0;
    let num = |i: &mut usize, lo: i32, hi: i32, ndig: usize| -> Option<i32> {
        while *i < b.len() && b[*i].is_ascii_whitespace() {
            *i += 1;
        }
        let st = *i;
        while *i < b.len() && *i - st < ndig && b[*i].is_ascii_digit() {
            *i += 1;
        }
        let v: i32 = t_str.get(st..*i)?.parse().ok()?;
        (lo..=hi).contains(&v).then_some(v)
    };
    let lit = |i: &mut usize, c: u8| -> Option<()> {
        (b.get(*i) == Some(&c)).then(|| *i += 1)
    };
    let y = num(&mut i, 0, 9999, 4)?;
    lit(&mut i, b'-')?;
    let m = num(&mut i, 1, 12, 2)?;
    lit(&mut i, b'-')?;
    let d = num(&mut i, 1, 31, 2)?;
    lit(&mut i, b'T')?;
    let h = num(&mut i, 0, 23, 2)?;
    lit(&mut i, b':')?;
    let mi = num(&mut i, 0, 59, 2)?;
    Some([y, m, d, h, mi])
}

#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: std::ffi::c_long,
    tm_zone: *const std::ffi::c_char,
}

extern "C" {
    fn mktime(tm: *mut Tm) -> i64;
}

/// l_convertTimeStr_to_epoch(tStr): local time, DST decided by mktime.
fn convert_time_str_to_epoch(t_str: &str) -> i64 {
    dbg::print(&["tStr: ", t_str, "\n"]);
    let s = if t_str.contains('T') { t_str.to_string() } else { format!("{t_str}T00:00") };
    let Some([y, m, d, h, mi]) = strptime(&s) else {
        lmod_error(&[("msg", "e_Malformed_time".into()), ("tStr", t_str.into())]);
        return 0;
    };
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: mi,
        tm_hour: h,
        tm_mday: d,
        tm_mon: m - 1,
        tm_year: y - 1900,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: -1,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    // SAFETY: tm is a valid, initialized struct tm (Linux layout).
    unsafe { mktime(&mut tm) }
}

/// l_check_time_range(resultT, nearlyDays)
fn check_time_range(result_t: &LTbl, nearly_days: f64) -> &'static str {
    let epoch = S_EPOCH.with(|e| e.borrow().expect("MRC:singleton() sets s_Epoch"));
    let t_before = get_str(result_t, "before").map_or(i64::MAX, convert_time_str_to_epoch);
    let t_after = get_str(result_t, "after").map_or(i64::MIN, convert_time_str_to_epoch);
    let result = if epoch <= t_before && epoch >= t_after {
        "inRange"
    } else if epoch as f64 + nearly_days * 86400.0 >= t_after as f64 {
        "nearly"
    } else {
        "notActive"
    };
    if dbg::active() {
        dbg::print(&["result: ", result, ", T_before: ", &t_before.to_string(), ", s_Epoch: ", &epoch.to_string(), ", T_after: ", &t_after.to_string(), "\n"]);
    }
    result
}

/// l_intersection(myArray, myTable)
fn intersection(my_array: &[String], my_table: &LTbl) -> bool {
    my_array.iter().any(|g| get(my_table, g).is_some_and(LVal::truthy))
}

/// l_check_user_groups(resultT)
fn check_user_groups(result_t: &LTbl) -> bool {
    let user_t = get_tbl(result_t, "userT");
    let group_t = get_tbl(result_t, "groupT");
    let not_user_t = get_tbl(result_t, "notUserT");
    let not_group_t = get_tbl(result_t, "notGroupT");
    let has = |t: &LTbl| get(t, &crate::my_config::username()).is_some_and(LVal::truthy);
    let usr_flg = user_t.is_some_and(has);
    let grp_flg = group_t.is_some_and(|t| intersection(&crate::my_config::usergroups(), t));
    if usr_flg || grp_flg {
        return true;
    }
    if user_t.is_some() || group_t.is_some() {
        return false;
    }
    let n_usr_flg = not_user_t.is_some_and(has);
    let n_grp_flg = not_group_t.is_some_and(|t| intersection(&crate::my_config::usergroups(), t));
    !(n_usr_flg || n_grp_flg)
}

/// l_check_forbidden_modifiers(fullName, resultT)
fn check_forbidden_modifiers(result_t: &LTbl) -> &'static str {
    dbg::start(&["l_check_forbidden_modifiers(fullName, resultT)"]);
    let mut forbidden_state = "normal";
    if check_user_groups(result_t) {
        let nearly_days = crate::tools::cosmic::value_num("LMOD_NEARLY_FORBIDDEN_DAYS").unwrap_or(0.0);
        forbidden_state = match check_time_range(result_t, nearly_days) {
            "inRange" => "forbid",
            "nearly" => "nearly",
            _ => "normal",
        };
    }
    dbg::fini("l_check_forbidden_modifiers");
    forbidden_state
}

/// l_check_hidden_modifiers(fullName, resultT, visibleT, show_hidden) ->
/// (isVisible, hidden_loaded, kind, count). A missing kind is "".
fn check_hidden_modifiers(full_name: &str, result_t: &LTbl, visible_t: &BTreeMap<String, bool>, show_hidden: bool) -> (bool, bool, String, bool) {
    dbg::start(&["l_check_hidden_modifiers(fullName:", full_name, ", resultT, visibleT, show_hidden)"]);
    let hide_active = check_time_range(result_t, 0.0) == "inRange" && check_user_groups(result_t);
    if !hide_active {
        dbg::fini("l_check_hidden_modifiers");
        return (true, false, "normal".into(), true);
    }
    let kind = get_str(result_t, "kind").unwrap_or("").to_string();
    let (is_visible, count) = if show_hidden {
        (kind != "hard", kind != "hard")
    } else {
        (visible_t.contains_key(&kind), false)
    };
    dbg::fini("l_check_hidden_modifiers");
    let hidden_loaded = get(result_t, "hidden_loaded").is_some_and(LVal::truthy);
    (is_visible, hidden_loaded, kind, count)
}

/// wantedA of l_findHiddenState / l_findForbiddenState. Lmod stops at the
/// first nil, so without fn only sn and fullName are tried.
fn wanted_a(sn: &str, full_name: &str, fn_: Option<&str>) -> Vec<String> {
    let mut a = vec![sn.to_string(), full_name.to_string()];
    let Some(f) = fn_ else { return a };
    a.push(f.to_string());
    a.push(f.strip_suffix(".lua").unwrap_or(f).to_string());
    let mut n = full_name;
    while n != sn {
        match split_last_slash(n) {
            Some((p, _)) => {
                a.push(p.to_string());
                n = p;
            }
            None => break,
        }
    }
    a
}

impl MRC {
    /// l_new(self, fnA)
    fn new(fn_a: Option<&[RcFile]>) -> MRC {
        dbg::start(&["MRC l_new(fnA)"]);
        let mut o = MRC {
            mpath_t: LTbl::new(),
            version2mod_t: BTreeMap::new(),
            alias2mod_t: BTreeMap::new(),
            virtual2mod_t: BTreeMap::new(),
            full_name_dflt_t: LTbl::new(),
            default_t: BTreeMap::new(),
            forbidden_t: LTbl::new(),
            forbidden_rx_t: LTbl::new(),
            hidden_t: LTbl::new(),
            hidden_rx_t: LTbl::new(),
            mod2version_t: None,
            full2aliases_t: None,
        };
        o.update(fn_a);
        dbg::fini("MRC l_new");
        o
    }
    /// MRC:singleton(fnA); fnA defaults to getModuleRCT().
    pub fn singleton() -> Rc<RefCell<MRC>> {
        Self::singleton_opt(None)
    }
    /// MRC:singleton(fnA) with explicit RC files (first call only).
    pub fn singleton_with(fn_a: &[RcFile]) -> Rc<RefCell<MRC>> {
        Self::singleton_opt(Some(fn_a))
    }
    fn singleton_opt(fn_a: Option<&[RcFile]>) -> Rc<RefCell<MRC>> {
        dbg::start(&["MRC:singleton()"]);
        let m = match S_MRC.with(|s| s.borrow().clone()) {
            Some(m) => m,
            None => {
                let m = Rc::new(RefCell::new(MRC::new(fn_a)));
                S_MRC.with(|s| *s.borrow_mut() = Some(m.clone()));
                m
            }
        };
        if S_EPOCH.with(|e| e.borrow().is_none()) {
            let e = crate::utils::epoch().floor() as i64;
            S_EPOCH.with(|s| *s.borrow_mut() = Some(e));
        }
        if S_SHOW_HIDDEN_T.with(|s| s.borrow().is_none()) {
            let t = m.borrow().sane_show_hidden();
            S_SHOW_HIDDEN_T.with(|s| *s.borrow_mut() = Some(t));
        }
        dbg::fini("MRC:singleton");
        m
    }
    /// MRC:__clear()
    pub fn clear() {
        S_MRC.with(|s| *s.borrow_mut() = None);
    }
    /// MRC:parseModA(modA, weight)
    pub fn parse_mod_a(&mut self, mod_a: &[LTbl], weight: &str) {
        dbg::start(&["MRC:parseModA(modA, weight: \"", weight, "\")"]);
        for entry in mod_a {
            let s = |key: &str| get_str(entry, key).unwrap_or("").to_string();
            match get_str(entry, "action").unwrap_or("") {
                "module_version" => {
                    let full_name = self.resolve(&[], &s("module_name"));
                    let Some((shorter, _)) = split_last_slash(&full_name) else {
                        crate::main_control::mcp().warning(&msg_args(&[("msg", "w_Broken_FullName".into()), ("fullName", full_name.clone().into())]));
                        continue;
                    };
                    for version in str_array(entry, "module_versionA") {
                        if version == "default" {
                            save_su_weights(&mut self.full_name_dflt_t, &full_name, weight);
                        } else {
                            self.version2mod_t.insert(format!("{shorter}/{version}"), full_name.clone());
                        }
                    }
                }
                "module_alias" => {
                    self.alias2mod_t.insert(s("name"), s("mfile"));
                }
                "module_virtual" => {
                    self.alias2mod_t.insert(s("name"), s("mfile"));
                    self.hidden_t.insert(k(&s("mfile")), LVal::Tbl(hidden_kind()));
                    self.virtual2mod_t.insert(s("name"), s("mfile"));
                }
                "hide_version" | "hide_modulefile" => {
                    self.hidden_t.insert(k(&s("mfile")), LVal::Tbl(hidden_kind()));
                }
                "hide" => {
                    self.hidden_t.insert(k(&s("name")), LVal::Tbl(entry.clone()));
                }
                "hideRegex" => {
                    let mut e = entry.clone();
                    e.insert(k("action"), "hide".into());
                    self.hidden_rx_t.insert(k(&s("name")), LVal::Tbl(e));
                }
                "forbid" => {
                    self.forbidden_t.insert(k(&s("name")), LVal::Tbl(entry.clone()));
                }
                "forbidRegex" => {
                    let mut e = entry.clone();
                    e.insert(k("action"), "forbid".into());
                    self.forbidden_rx_t.insert(k(&s("name")), LVal::Tbl(e));
                }
                _ => (),
            }
        }
        dbg::fini("MRC:parseModA");
    }

    /// self.__mpathT[mpath][tblName]
    fn mpath_tbl(&self, mpath: &str, tbl_name: &str) -> Option<&LTbl> {
        get_tbl(&self.mpath_t, mpath).and_then(|t| get_tbl(t, tbl_name))
    }

    /// l_build_reverse_maps_from_v2mT(self, mpath, v2mT)
    fn build_reverse_maps_from_v2m_t<'a>(&self, mpath: &str, v2m_t: impl Iterator<Item = (&'a str, &'a str)>) -> (BTreeMap<String, String>, BTreeMap<String, Vec<String>>) {
        dbg::start(&["MRC:l_build_reverse_maps_from_v2mT(mpath: ", mpath, ")"]);
        let mpath_a = [mpath.to_string()];
        let mut t: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (k, v) in v2m_t {
            t.entry(self.resolve(&mpath_a, v)).or_default().push(k.to_string());
        }
        let mut m2v_t = BTreeMap::new();
        let mut f2a_t = BTreeMap::new();
        for (modname, mut b) in t {
            b.sort();
            b.dedup();
            let a: Vec<&str> = b.iter().map(|k| k.rsplit('/').next().unwrap_or(k)).collect();
            m2v_t.insert(modname.clone(), a.join(":"));
            f2a_t.insert(modname, b);
        }
        dbg::fini("MRC:l_build_reverse_maps_from_v2mT");
        (m2v_t, f2a_t)
    }

    /// l_build_m2vT_f2aT(self, mpath)
    fn build_m2v_t_f2a_t(&mut self, mpath: &str) {
        dbg::start(&["l_build_m2vT_f2aT(self, mpath)"]);
        if self.mod2version_t.is_none() {
            let (m, f) = self.build_reverse_maps_from_v2m_t(mpath, self.version2mod_t.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            self.mod2version_t = Some(m);
            self.full2aliases_t = Some(f);
        }
        if self.mpath_tbl(mpath, "mod2versionT").is_none() {
            let empty = LTbl::new();
            let v2m = self.mpath_tbl(mpath, "version2modT").unwrap_or(&empty);
            let pairs = v2m.iter().filter_map(|(k, v)| match (k, v) {
                (LKey::Str(k), LVal::Str(v)) => Some((k.as_str(), v.as_str())),
                _ => None,
            });
            let (m, f) = self.build_reverse_maps_from_v2m_t(mpath, pairs);
            let m: LTbl = m.into_iter().map(|(k, v)| (LKey::Str(k), LVal::Str(v))).collect();
            let f: LTbl = f.into_iter().map(|(k, v)| (LKey::Str(k), LVal::Tbl(array(v.into_iter().map(LVal::Str))))).collect();
            let t = self.mpath_t.entry(k(mpath)).or_insert_with(|| LVal::Tbl(LTbl::new()));
            if let LVal::Tbl(t) = t {
                t.insert(k("mod2versionT"), LVal::Tbl(m));
                t.insert(k("full2aliasesT"), LVal::Tbl(f));
            }
        }
        dbg::fini("l_build_m2vT_f2aT");
    }

    /// l_findKeyA(self, mpathA, tbl_kind) for alias2modT
    fn find_key_a(&self, mpath_a: &[String]) -> Vec<String> {
        let mut a: Vec<String> = self.alias2mod_t.keys().cloned().collect();
        for mpath in mpath_a.iter().rev() {
            if let Some(tt) = self.mpath_tbl(mpath, "alias2modT") {
                a.extend(tt.keys().filter_map(|k| if let LKey::Str(s) = k { Some(s.clone()) } else { None }));
            }
        }
        a.sort();
        a.dedup();
        a
    }

    /// MRC:pairsForMRC_aliases(mpathA): sorted (alias, target).
    pub fn pairs_for_mrc_aliases(&self, mpath_a: &[String]) -> Vec<(String, Option<String>)> {
        self.find_key_a(mpath_a)
            .into_iter()
            .map(|key| {
                let mut ans = self.alias2mod_t.get(&key).cloned();
                if ans.is_none() {
                    for mpath in mpath_a.iter().rev() {
                        if let Some(v) = self.mpath_tbl(mpath, "alias2modT").and_then(|tt| get_str(tt, &key)) {
                            ans = Some(v.to_string());
                        }
                    }
                }
                (key, ans)
            })
            .collect()
    }
    /// MRC:isModuleVirtual(name)
    pub fn is_module_virtual(&self, name: &str) -> bool {
        if self.virtual2mod_t.contains_key(name) {
            return true;
        }
        self.mpath_t.values().any(|tt| tt.as_tbl().and_then(|tt| get_tbl(tt, "virtual2modT")).is_some_and(|v| get(v, name).is_some_and(LVal::truthy)))
    }
    /// MRC:pairsForMRC_virtual_at_mpath(mpath): sorted (virtual, impl).
    pub fn pairs_for_mrc_virtual_at_mpath(&self, mpath: &str) -> Vec<(String, String)> {
        self.mpath_tbl(mpath, "virtual2modT")
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| match (k, v) {
                        (LKey::Str(k), LVal::Str(v)) => Some((k.clone(), v.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// l_find_alias_value(tblName, t, mrcMpathT, mpathA, key)
    fn find_alias_value(&self, tbl_name: &str, t: &BTreeMap<String, String>, mpath_a: &[String], key: &str) -> Option<String> {
        if let Some(v) = t.get(key) {
            return Some(v.clone());
        }
        mpath_a.iter().find_map(|mpath| self.mpath_tbl(mpath, tbl_name).and_then(|tt| get_str(tt, key)).map(str::to_string))
    }

    /// MRC:resolve(mpathA, name)
    pub fn resolve(&self, mpath_a: &[String], name: &str) -> String {
        let mut name = name.to_string();
        if let Some(value) = self.find_alias_value("alias2modT", &self.alias2mod_t, mpath_a, &name) {
            // Lmod resolves the alias target here, then drops the result.
            let _ = self.resolve(mpath_a, &value);
            name = value;
        }
        match self.find_alias_value("version2modT", &self.version2mod_t, mpath_a, &name) {
            None => name,
            Some(value) => self.resolve(mpath_a, &value),
        }
    }
    /// MRC:search_mapT(tbl_kind, mpath, key): mod2versionT -> Str,
    /// full2aliasesT -> Tbl (array of strings).
    pub fn search_map_t(&mut self, tbl_kind: &str, mpath: &str, key: &str) -> Option<LVal> {
        dbg::start(&["MRC:search_mapT(", tbl_kind, ", mpath: ", mpath, ", key: ", key, ")"]);
        self.build_m2v_t_f2a_t(mpath);
        let global = match tbl_kind {
            "mod2versionT" => self.mod2version_t.as_ref().and_then(|t| t.get(key)).map(|v| LVal::Str(v.clone())),
            "full2aliasesT" => self.full2aliases_t.as_ref().and_then(|t| t.get(key)).map(|v| LVal::Tbl(array(v.iter().cloned().map(LVal::Str)))),
            _ => None,
        };
        let ans = global.or_else(|| self.mpath_tbl(mpath, tbl_kind).and_then(|t| get(t, key)).cloned());
        dbg::fini("MRC:search_mapT");
        ans
    }

    /// l_store_mpathT(self, mpath, tblName, key, value)
    fn store_mpath_t(&mut self, mpath: &str, tbl_name: &str, key: LKey, value: LVal) {
        let t = self.mpath_t.entry(k(mpath)).or_insert_with(|| LVal::Tbl(LTbl::new()));
        let Some(t) = t.as_tbl_mut() else { return };
        let tt = t.entry(k(tbl_name)).or_insert_with(|| LVal::Tbl(LTbl::new()));
        if let Some(tt) = tt.as_tbl_mut() {
            tt.insert(key, value);
        }
    }

    /// MRC:parseModA_for_moduleA(name, mpath, modA): the default version.
    pub fn parse_mod_a_for_module_a(&mut self, name: &str, mpath: &str, mod_a: &[LTbl]) -> Option<String> {
        dbg::start(&["MRC:parseModA_for_moduleA(name: ", name, ", mpath: ", mpath, ", modA)"]);
        let mut default_v = None;
        let mpath_a = [mpath.to_string()];
        let rel = |n: String| if n.starts_with('/') { format!("{name}{n}") } else { n };
        for entry in mod_a {
            let s = |key: &str| get_str(entry, key).unwrap_or("").to_string();
            match get_str(entry, "action").unwrap_or("") {
                "module_version" => {
                    let orig_full_name = rel(s("module_name"));
                    let full_name = self.resolve(&mpath_a, &orig_full_name);
                    for version in str_array(entry, "module_versionA") {
                        if version == "default" {
                            if self.is_module_virtual(&orig_full_name) {
                                default_v = Some(orig_full_name.clone());
                                save_su_weights(&mut self.full_name_dflt_t, &orig_full_name, "^");
                            } else {
                                default_v = Some(full_name.clone());
                            }
                        } else if let Some((shorter, _)) = split_last_slash(&full_name) {
                            let key = format!("{shorter}/{version}");
                            self.store_mpath_t(mpath, "version2modT", LKey::Str(key), full_name.clone().into());
                        }
                    }
                }
                "set_default_version" => default_v = get_str(entry, "version").map(str::to_string),
                "module_alias" => {
                    let mfile = resolve_mfile(name, &s("mfile"));
                    self.store_mpath_t(mpath, "alias2modT", LKey::Str(rel(s("name"))), mfile.into());
                }
                "module_virtual" => {
                    let full_name = rel(s("name"));
                    let mfile = resolve_mfile(name, &s("mfile"));
                    self.store_mpath_t(mpath, "alias2modT", k(&full_name), mfile.clone().into());
                    self.store_mpath_t(mpath, "hiddenT", k(&mfile), LVal::Tbl(hidden_kind()));
                    self.store_mpath_t(mpath, "virtual2modT", k(&full_name), mfile.into());
                }
                "hide_version" | "hide_modulefile" => self.store_mpath_t(mpath, "hiddenT", k(&s("mfile")), LVal::Tbl(hidden_kind())),
                "hide" => self.store_mpath_t(mpath, "hiddenT", k(&s("name")), LVal::Tbl(entry.clone())),
                "forbid" => self.store_mpath_t(mpath, "forbiddenT", k(&s("name")), LVal::Tbl(entry.clone())),
                "hideRegex" => {
                    let mut e = entry.clone();
                    e.insert(k("action"), "hide".into());
                    self.store_mpath_t(mpath, "hiddenRxT", k(&s("name")), LVal::Tbl(e));
                }
                "forbidRegex" => {
                    let mut e = entry.clone();
                    e.insert(k("action"), "forbid".into());
                    self.store_mpath_t(mpath, "forbiddenRxT", k(&s("name")), LVal::Tbl(e));
                }
                _ => (),
            }
        }
        dbg::fini("MRC:parseModA_for_moduleA");
        default_v
    }
    /// MRC:fullNameDfltT()
    pub fn full_name_dflt_t(&self) -> &LTbl {
        &self.full_name_dflt_t
    }
    /// MRC:mrcMpathT()
    pub fn mrc_mpath_t(&self) -> &LTbl {
        &self.mpath_t
    }
    /// MRC:extract(): ({hiddenT, version2modT, alias2modT}, mrcMpathT).
    pub fn extract(&self) -> (LTbl, LTbl) {
        let m = |t: &BTreeMap<String, String>| LVal::Tbl(t.iter().map(|(k, v)| (LKey::Str(k.clone()), LVal::Str(v.clone()))).collect());
        let t = LTbl::from([
            (k("hiddenT"), LVal::Tbl(self.hidden_t.clone())),
            (k("version2modT"), m(&self.version2mod_t)),
            (k("alias2modT"), m(&self.alias2mod_t)),
        ]);
        (t, self.mpath_t.clone())
    }
    /// MRC:export(): serializeTbl of mrcMpathT.
    pub fn export(&self) -> String {
        use crate::tools::serialize_tbl::{serialize_tbl, Opts};
        let o = Opts { name: Some("mrcMpathT".into()), indent: Some(String::new()), ..Default::default() };
        serialize_tbl(&o, &LVal::Tbl(self.mpath_t.clone()))
    }
    /// MRC:import(mrcMpathT)
    pub fn import(&mut self, mrc_mpath_t: &LTbl) {
        dbg::start(&["MRC:import()"]);
        for (mpath, v) in mrc_mpath_t {
            let (LKey::Str(mpath), LVal::Tbl(v)) = (mpath, v) else { continue };
            for (tbl_name, vv) in v {
                let (LKey::Str(tbl_name), LVal::Tbl(vv)) = (tbl_name, vv) else { continue };
                for (key, value) in vv {
                    self.store_mpath_t(mpath, tbl_name, key.clone(), value.clone());
                }
            }
        }
        self.update(None);
        dbg::fini("MRC:import");
    }

    /// l_find_resultT(self, tbl_kind, tbl_kindRx, replaceT, mpath, wantedA)
    fn find_result_t(&self, tbl_kind: &str, tbl_kind_rx: &str, replace_t: LTbl, mpath: Option<&str>, wanted_a: &[String]) -> Option<LTbl> {
        dbg::start(&["MRC:l_find_resultT( tbl_kind: ", tbl_kind, ", tbl_kindRx, replaceT, mpath, wantedA)"]);
        let mpath_a: Vec<String> = mpath.into_iter().map(str::to_string).collect();
        let empty = LTbl::new();
        let pick = |ans: &LVal| match ans {
            LVal::Tbl(t) => t.clone(),
            _ => replace_t.clone(),
        };
        let (lmod_t, lmod_rx_t) = if tbl_kind == "hiddenT" { (&self.hidden_t, &self.hidden_rx_t) } else { (&self.forbidden_t, &self.forbidden_rx_t) };
        let tree_t = mpath.and_then(|m| self.mpath_tbl(m, tbl_kind)).unwrap_or(&empty);
        let lookup = |w: &str| get(lmod_t, w).filter(|v| v.truthy()).or_else(|| get(tree_t, w).filter(|v| v.truthy()));

        // Check non-regex names first
        for wanted in wanted_a {
            if let Some(ans) = lookup(wanted) {
                dbg::fini("MRC:l_find_resultT via non-regex match");
                return Some(pick(ans));
            }
            if !self.is_module_virtual(wanted) {
                if let Some(ans) = lookup(&self.resolve(&mpath_a, wanted)) {
                    dbg::fini("MRC:l_find_resultT via non-regex match");
                    return Some(pick(ans));
                }
            }
        }

        // Check regex names
        let tree_rx_t = mpath.and_then(|m| self.mpath_tbl(m, tbl_kind_rx)).unwrap_or(&empty);
        for rx_t in [lmod_rx_t, tree_rx_t] {
            for (pat, ans) in rx_t {
                let LKey::Str(pat) = pat else { continue };
                for wanted in wanted_a {
                    let key = if self.is_module_virtual(wanted) { wanted.clone() } else { self.resolve(&mpath_a, wanted) };
                    if lua_pattern::find(&key, pat, 1, false).is_some() {
                        dbg::fini("MRC:l_find_resultT via regex match");
                        return Some(pick(ans));
                    }
                }
            }
        }
        dbg::fini("MRC:l_find_resultT (false)");
        None
    }

    /// l_findHiddenState(self, modT)
    fn find_hidden_state(&self, mod_t: &ModT) -> Option<LTbl> {
        let wanted = wanted_a(&mod_t.sn, &mod_t.full_name, mod_t.fn_.as_deref());
        let mut result_t = self.find_result_t("hiddenT", "hiddenRxT", hidden_kind(), mod_t.mpath.as_deref(), &wanted);

        // Apply isVisibleHook, convert false isVisible flag to resultT.
        if crate::hook::exists("isVisibleHook") {
            let is_visible = crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<bool> {
                let t = hook_mod_t(lua, mod_t)?;
                t.set("isVisible", true)?;
                crate::hook::apply("isVisibleHook", &[omnilua::Value::Table(t.clone())]);
                let v: omnilua::Value = t.get("isVisible")?;
                Ok(!matches!(v, omnilua::Value::Nil | omnilua::Value::Boolean(false)))
            })
            .unwrap_or(true);
            if !is_visible {
                // shortcut: Lmod changes the stored rule table in place here; Rmod changes a copy.
                let mut r = result_t.unwrap_or_default();
                r.insert(k("kind"), "hidden".into());
                r.insert(k("name"), mod_t.full_name.clone().into());
                result_t = Some(r);
            }
        }
        result_t
    }

    /// MRC:isVisible(modT). Reads the FrameStk mt; the mname/mt it puts in
    /// modT are only for hooks, so they are not part of `ModT`.
    pub fn is_visible(&self, mod_t: &ModT) -> VisibleResult {
        let mt = crate::frame_stk::FrameStk::singleton().borrow().mt();
        let full_name = mod_t.full_name.as_str();
        let show_hidden = MRC::show_hidden();
        let visible_t = &mod_t.visible_t;

        // If sn is already in the ModuleTable then use MT data instead
        let in_mt = {
            let mt = mt.borrow();
            mt.exists(&mod_t.sn, Some(full_name)).then(|| mt.module_kind_t(&mod_t.sn))
        };
        if let Some(module_kind_t) = in_mt {
            return match module_kind_t {
                None => VisibleResult { is_visible: true, count: true, module_kind_t: ModuleKindT { kind: "normal".into(), hidden_loaded: false } },
                Some(mk) => VisibleResult { is_visible: show_hidden || visible_t.get(&mk.kind) == Some(&true), count: true, module_kind_t: mk },
            };
        }

        let (is_visible, hidden_loaded, kind, count) = match self.find_hidden_state(mod_t) {
            Some(result_t) => check_hidden_modifiers(full_name, &result_t, visible_t, show_hidden),
            None if full_name.starts_with('.') => (visible_t.get("hidden") == Some(&true) || show_hidden, false, "hidden".into(), show_hidden),
            None => {
                let dot = full_name.contains("/.");
                (!dot || visible_t.get("hidden") == Some(&true) || show_hidden, false, if dot { "hidden" } else { "normal" }.into(), show_hidden || !dot)
            }
        };
        VisibleResult { is_visible, count, module_kind_t: ModuleKindT { kind, hidden_loaded } }
    }
    /// MRC:isForbidden(modT): None unless a forbid rule matches.
    pub fn is_forbidden(&self, mod_t: &ModT) -> Option<ForbiddenT> {
        dbg::start(&["MRC:isForbidden(modT}"]);
        let mpath = mod_t.mpath.as_deref().expect("WTF");
        dbg::start(&["l_findForbiddenState(self, mpath, sn, fullName:", &mod_t.full_name, ", fn)"]);
        let wanted = wanted_a(&mod_t.sn, &mod_t.full_name, mod_t.fn_.as_deref());
        let result_t = self.find_result_t("forbiddenT", "forbiddenRxT", LTbl::new(), Some(mpath), &wanted).unwrap_or_default();
        dbg::fini("l_findForbiddenState");

        if get_str(&result_t, "action") != Some("forbid") {
            dbg::fini("MRC:isForbidden");
            return None;
        }
        let mut my_result_t = ForbiddenT {
            forbidden_state: check_forbidden_modifiers(&result_t).to_string(),
            message: get_str(&result_t, "message").map(str::to_string),
            nearlymessage: get_str(&result_t, "nearlymessage").map(str::to_string),
            after: get_str(&result_t, "after").map(str::to_string),
        };
        if crate::hook::exists("isForbiddenHook") {
            let _ = crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<()> {
                let t = hook_mod_t(lua, mod_t)?;
                t.set("forbiddenState", my_result_t.forbidden_state.as_str())?;
                t.set("message", my_result_t.message.as_deref())?;
                t.set("nearlymessage", my_result_t.nearlymessage.as_deref())?;
                crate::hook::apply("isForbiddenHook", &[omnilua::Value::Table(t.clone())]);
                my_result_t.forbidden_state = t.get::<_, Option<String>>("forbiddenState")?.unwrap_or_default();
                my_result_t.message = t.get("message")?;
                my_result_t.nearlymessage = t.get("nearlymessage")?;
                Ok(())
            });
        }
        dbg::fini("MRC:isForbidden");
        Some(my_result_t)
    }
    /// MRC:update(fnA)
    pub fn update(&mut self, fn_a: Option<&[RcFile]>) {
        let owned;
        let fn_a = match fn_a {
            Some(a) => a,
            None => {
                owned = crate::utils::get_module_rc_t(false);
                &owned[..]
            }
        };
        // l_build(self, fnA)
        dbg::start(&["MRC l_build(self,fnA)"]);
        for (fname, weight) in fn_a {
            if crate::tools::file_ops::is_file(fname) {
                let mod_a = crate::mrc_load::mrc_load(fname);
                self.parse_mod_a(&mod_a, weight);
            }
        }
        dbg::fini("MRC l_build");
    }
    /// MRC:find_wght_for_fullName(fullName, wV)
    pub fn find_wght_for_full_name(&self, full_name: Option<&str>, wv: &str) -> String {
        dbg::start(&["MRC:find_wght_for_fullName(fullName: \"", full_name.unwrap_or("nil"), ")"]);
        let weight = full_name.and_then(|f| walk_dflt_t(&self.full_name_dflt_t, f)).and_then(|t| get_str(t, "weight"));
        let wv = match weight {
            Some(w) => put_weight(wv, w),
            None => wv.to_string(),
        };
        dbg::fini("MRC:find_wght_for_fullName");
        wv
    }

    /// l_impl_version_for_virtual(self, mpathA, sn, suVersion)
    fn impl_version_for_virtual(&self, mpath_a: &[String], sn: &str, su_version: &str) -> Option<String> {
        let virtual_name = format!("{sn}/{su_version}");
        if !self.is_module_virtual(&virtual_name) {
            return None;
        }
        let imp = self
            .find_alias_value("virtual2modT", &self.virtual2mod_t, mpath_a, &virtual_name)
            .or_else(|| self.find_alias_value("alias2modT", &self.alias2mod_t, mpath_a, &virtual_name))?;
        let (impl_sn, impl_ver) = imp.split_once('/')?;
        (impl_sn == sn).then(|| impl_ver.to_string())
    }

    /// MRC:applyWeights(sn, fileA)
    pub fn apply_weights(&self, sn: Option<&str>, file_a: &mut FileA) {
        dbg::start(&["MRC:applyWeights(sn: \"", sn.unwrap_or("nil"), "\", fileA)"]);
        let Some(sn) = sn.filter(|_| !file_a.is_empty()) else {
            dbg::fini("MRC:applyWeights via no sn or fileA");
            return;
        };
        let Some(t) = walk_dflt_t(&self.full_name_dflt_t, sn) else {
            dbg::fini("MRC:applyWeights sn not found");
            return;
        };
        let mut result_a = Vec::new();
        for (key, v) in t {
            if let LKey::Str(key) = key {
                find_all_su_defaults(key, v, Vec::new(), &mut result_a);
            }
        }
        for block_a in file_a.iter_mut() {
            for entry in block_a.iter_mut() {
                // FileEntry keeps a nil version (meta module) as "".
                let version = Some(entry.version.clone()).filter(|v| !v.is_empty());
                let mpath_a = [entry.mpath.clone()];
                for (su_version, weight) in &result_a {
                    let hit = version.as_deref() == Some(su_version.as_str())
                        || self.impl_version_for_virtual(&mpath_a, sn, su_version).is_some_and(|iv| version.as_deref() == Some(iv.as_str()));
                    if hit {
                        entry.w_v = put_weight(&entry.w_v, weight);
                    }
                }
            }
        }
        dbg::fini("MRC:applyWeights");
    }
    /// MRC:set_display_mode(kind)
    /// Lua always calls it as mrc:set_display_mode() on the singleton, so build it here.
    pub fn set_display_mode(kind: &str) {
        MRC::singleton();
        S_DISPLAY_MODE.with(|m| *m.borrow_mut() = Some(kind.to_string()));
    }
    /// MRC:sane_show_hidden(): set of show-hidden modes.
    pub fn sane_show_hidden(&self) -> BTreeMap<String, bool> {
        let valid = |v: &str| match v {
            "no" => "no",
            "spider" => "spider",
            "list" => "list",
            "avail" => "avail",
            _ => "all",
        };
        let show_h = crate::tools::cosmic::value("LMOD_SHOW_HIDDEN").unwrap_or_else(|| "no".into()).to_lowercase();
        let mut t = BTreeMap::new();
        if show_h.contains(':') {
            for a in crate::utils::path2path_a(Some(&show_h), ":", false) {
                t.insert(valid(&a).to_string(), true);
            }
        } else {
            t.insert(valid(&show_h).to_string(), true);
        }
        t
    }
    /// MRC:show_hidden() (class function).
    pub fn show_hidden() -> bool {
        let mode = S_DISPLAY_MODE.with(|m| m.borrow().clone()).expect("display mode not set!");
        S_SHOW_HIDDEN_T.with(|s| {
            let s = s.borrow();
            let t = s.as_ref().expect("MRC:singleton() sets s_Show_HiddenT");
            t.contains_key("all") || t.contains_key(&mode)
        })
    }
}

/// Array of strings at `entry[key]`.
fn str_array(entry: &LTbl, key: &str) -> Vec<String> {
    let Some(a) = get_tbl(entry, key) else { return Vec::new() };
    (1..=crate::lval::tbl_len(a) as i64).filter_map(|i| a.get(&LKey::Int(i)).map(LVal::to_lua_string)).collect()
}

/// The modT table that isVisibleHook / isForbiddenHook get.
fn hook_mod_t(lua: &omnilua::Lua, mod_t: &ModT) -> omnilua::Result<omnilua::Table> {
    use crate::lua::bridge::ltbl_to_table;
    let t = lua.create_table()?;
    t.set("fullName", mod_t.full_name.as_str())?;
    t.set("sn", mod_t.sn.as_str())?;
    t.set("fn", mod_t.fn_.as_deref())?;
    t.set("mpath", mod_t.mpath.as_deref())?;
    if let Some(a) = &mod_t.mpath_a {
        t.set("mpathA", ltbl_to_table(lua, &array(a.iter().cloned().map(LVal::Str)))?)?;
    }
    let vt: LTbl = mod_t.visible_t.iter().map(|(k, v)| (LKey::Str(k.clone()), LVal::Bool(*v))).collect();
    t.set("visibleT", ltbl_to_table(lua, &vt)?)?;
    let fs = crate::frame_stk::FrameStk::singleton();
    let (mname, mt) = {
        let fs = fs.borrow();
        (fs.mname(), fs.mt())
    };
    if let Some(m) = mname {
        t.set("mname", crate::lua::shims::mname_userdata(lua, m)?)?;
    }
    t.set("mt", lua.create_userdata(crate::lua::shims::LuaMT(mt))?)?;
    Ok(t)
}

#[cfg(test)]
pub(crate) fn test_setup(show_hidden: &str, mode: &str) {
    crate::my_globals::init_cosmic(); // set_display_mode now builds the MRC singleton, which reads cosmic
    S_EPOCH.with(|e| *e.borrow_mut() = Some(1_700_000_000));
    let t = BTreeMap::from([(show_hidden.to_string(), true)]);
    S_SHOW_HIDDEN_T.with(|s| *s.borrow_mut() = Some(t));
    // not set_display_mode(): that builds the singleton, which needs the full cosmic setup.
    S_DISPLAY_MODE.with(|m| *m.borrow_mut() = Some(mode.to_string()));
}

#[cfg(test)]
pub(crate) fn test_new() -> MRC {
    MRC::new(Some(&[]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mrc_funcs::{reset_mod_a, take_mod_a};

    fn mod_a(code: &str) -> Vec<LTbl> {
        reset_mod_a();
        crate::mrc_sandbox::mrc_sandbox_run(code).unwrap();
        take_mod_a()
    }

    const LUA_MRC: &str = r#"package.path = "src/?.lua;tools/?.lua;" .. package.path
require("posix") require("strict") require("declare")
declare("ModA", {}) declare("mcp", false)
require("myGlobals") require("utils") require("serializeTbl") require("mrc_funcs")
local m = require("MRC"):singleton({})
RC1
m:parseModA(ModA, "u")
ModA = {}
RC2
print(m:parseModA_for_moduleA("A","/mp",ModA))
print(m:resolve({},"gcc/nine"), m:resolve({},"cc"), m:resolve({"/mp"},"A/old"), m:resolve({"/mp"},"A/new"))
print(m:find_wght_for_fullName("intel/19/1","a/000000019.*zfinal/000000001.*zfinal"))
print(m:find_wght_for_fullName("gcc/9.1","000000009.*zfinal"))
print(m:search_mapT("mod2versionT","/mp","A/1.0"))
print(m:export())"#;

    #[test]
    fn mrc_matches_lua51() {
        let rc1 = r#"module_version("gcc/9.1","default","nine") module_alias("cc","gcc/nine") module_version("intel/19/1","default")"#;
        let rc2 = r#"module_version("/1.0","default","old") module_alias("/new","./2.0") hide{name="A/3.0"} forbidRegex{name="A/4"}"#;
        let mut m = test_new();
        m.parse_mod_a(&mod_a(rc1), "u");
        let mut got = String::new();
        got += &format!("{}\n", m.parse_mod_a_for_module_a("A", "/mp", &mod_a(rc2)).unwrap_or_default());
        let mp = ["/mp".to_string()];
        got += &format!("{}\t{}\t{}\t{}\n", m.resolve(&[], "gcc/nine"), m.resolve(&[], "cc"), m.resolve(&mp, "A/old"), m.resolve(&mp, "A/new"));
        got += &format!("{}\n", m.find_wght_for_full_name(Some("intel/19/1"), "a/000000019.*zfinal/000000001.*zfinal"));
        got += &format!("{}\n", m.find_wght_for_full_name(Some("gcc/9.1"), "000000009.*zfinal"));
        got += &format!("{}\n", m.search_map_t("mod2versionT", "/mp", "A/1.0").unwrap().to_lua_string());
        got += &format!("{}\n", m.export());
        assert_eq!(m.pairs_for_mrc_aliases(&mp), vec![("A/new".to_string(), Some("A/./2.0".to_string())), ("cc".to_string(), Some("gcc/nine".to_string()))]);
        let entry = |v: &str| crate::collection_file_a::FileEntry { version: v.into(), w_v: "0000.*zfinal".into(), ..Default::default() };
        let mut fa: FileA = vec![vec![entry("9.1"), entry("8.1")]];
        m.apply_weights(Some("gcc"), &mut fa);
        assert_eq!(fa[0][0].w_v, "u000.*zfinal");
        assert_eq!(fa[0][1].w_v, "0000.*zfinal");

        let script = LUA_MRC.replace("RC1", rc1).replace("RC2", rc2);
        let root = crate::my_globals::project_dir();
        let Ok(out) = std::process::Command::new("lua").args(["-e", &script]).current_dir(root).output() else { return };
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(got, String::from_utf8_lossy(&out.stdout));
    }

    #[test]
    fn time_strings() {
        assert_eq!(strptime("2024-02-03T04:05"), Some([2024, 2, 3, 4, 5]));
        assert_eq!(strptime("2024-13-03T04:05"), None);
        assert_eq!(strptime("2024/02/03T04:05"), None);
        // Compare with Lua posix mktime when lua is on PATH.
        let script = r#"local t=require("posix.time"); local tm={}; for k,v in pairs(t.strptime("2023-07-14T10:30","%Y-%m-%dT%H:%M")) do tm[k]=v end; tm.tm_isdst=-1; io.write(t.mktime(tm))"#;
        if let Ok(out) = std::process::Command::new("lua").args(["-e", script]).output() {
            if out.status.success() {
                assert_eq!(convert_time_str_to_epoch("2023-07-14T10:30").to_string(), String::from_utf8_lossy(&out.stdout));
            }
        }
    }

    #[test]
    fn hide_forbid_rules() {
        test_setup("no", "avail");
        let mut m = test_new();
        let ma = mod_a(r#"hide{name="B/1.0", kind="soft"} hideRegex{name="C/1%."} forbid{name="D/2.0", after="2000-01-01", message="no"}"#);
        m.parse_mod_a_for_module_a("B", "/mp", &ma);
        let rx = mod_a(r#"forbid{name="E", before="2000-01-01"}"#);
        m.parse_mod_a(&rx, "s");
        let r = m.find_result_t("hiddenT", "hiddenRxT", hidden_kind(), Some("/mp"), &wanted_a("B", "B/1.0", Some("/mp/B/1.0.lua")));
        assert_eq!(r.as_ref().and_then(|r| get_str(r, "kind")), Some("soft"));
        let r = m.find_result_t("hiddenT", "hiddenRxT", hidden_kind(), Some("/mp"), &wanted_a("C", "C/1.5", Some("/mp/C/1.5")));
        assert_eq!(r.as_ref().and_then(|r| get_str(r, "action")), Some("hide"));
        assert!(m.find_result_t("hiddenT", "hiddenRxT", hidden_kind(), Some("/mp"), &wanted_a("C", "C/2.5", None)).is_none());
        let (vis, _, kind, count) = check_hidden_modifiers("B/1.0", r.as_ref().unwrap(), &BTreeMap::new(), false);
        assert_eq!((vis, kind.as_str(), count), (false, "", false));
        let f = m.find_result_t("forbiddenT", "forbiddenRxT", LTbl::new(), Some("/mp"), &wanted_a("D", "D/2.0", Some("/mp/D/2.0.lua"))).unwrap();
        assert_eq!(check_time_range(&f, 14.0), "inRange");
        let e = m.find_result_t("forbiddenT", "forbiddenRxT", LTbl::new(), Some("/mp"), &wanted_a("E", "E/1", Some("/mp/E/1"))).unwrap();
        // before in the past and no after: Lmod calls this "nearly".
        assert_eq!(check_time_range(&e, 14.0), "nearly");
    }

    #[test]
    fn wanted_a_stops_without_fn() {
        assert_eq!(wanted_a("a", "a/b/c", None), ["a", "a/b/c"]);
        assert_eq!(wanted_a("a", "a/b/c", Some("/m/a/b/c.lua")), ["a", "a/b/c", "/m/a/b/c.lua", "/m/a/b/c", "a/b", "a"]);
        assert_eq!(put_weight("ab/cd", "u"), "ab/ud");
        assert_eq!(put_weight("ab/", "u"), "ab/u");
        assert_eq!(put_weight("cd", "u"), "ud");
    }
}
