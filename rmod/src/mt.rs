//! Port of src/MT.lua.
//!
//! The module table. It is serialized into the `_ModuleTable_` env vars
//! with serializeTbl; field names below map 1:1 to the serialized keys
//! (Lua keys that start with `__` are not serialized: they are the
//! non-`pub` style "private" fields here and are skipped by `to_ltbl`).

use crate::frame_stk::FrameStk;
use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::main_control::{self, MRef};
use crate::mname::{EntryT, MName, VersionDescription};
use crate::modfuncs::ArgT;
use crate::mrc::{ForbiddenT, ModuleKindT, MRC};
use crate::tools::base64::{decode64, encode64};
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::i18n::{i18n, msg_args};
use crate::tools::lua_pattern::{find, gsub};
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use crate::tools::string_utils::{escape, split};
use crate::modfuncs::lmod_error_exit;
use crate::utils::{extract_version, path2path_a};
use crate::var::Var;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Write;
use std::rc::Rc;

const MODULE_PATH: &str = "MODULEPATH";

thread_local! {
    static S_MT: RefCell<Option<Rc<RefCell<MT>>>> = const { RefCell::new(None) }; // s_mt
    static S_LOAD_ORDER: Cell<i64> = const { Cell::new(0) };                       // s_loadOrder
    static S_FAMILY_A: RefCell<Option<Vec<String>>> = const { RefCell::new(None) }; // s_familyA
}

/// One `mT[sn]` entry.
#[derive(Debug, Clone, Default)]
pub struct MtEntry {
    pub full_name: String,                    // fullName
    pub fn_: String,                          // fn
    pub user_name: String,                    // userName
    pub stack_depth: i64,                     // stackDepth
    pub orig_user_name: Option<String>,       // origUserName
    pub module_kind_t: Option<ModuleKindT>,   // moduleKindT
    pub forbidden_t: Option<ForbiddenT>,      // forbiddenT
    pub ref_count: Option<i64>,               // ref_count
    pub depends_on_any_a: Option<Vec<String>>, // depends_on_anyA
    pub status: String,                       // "active" | "inactive" | "pending"
    pub load_order: i64,                      // loadOrder
    /// propT[name][value] = 1 (shape is checked by ReadLmodRC:validPropValue).
    pub prop_t: LTbl,
    pub wv: Option<String>,                   // wV (false -> None)
    pub hash: Option<String>,
    pub action_a: Option<Vec<String>>,        // actionA
    pub mcmd_t_64: Option<BTreeMap<String, Vec<String>>>, // mcmdT_64
    pub mname_a: Option<Vec<EntryT>>,         // mnameA (inherit stack)
    /// depT = { depA = {...}, doaA = {{...}} }, entries {sn, version = get_version_description()}.
    pub dep_t: Option<LTbl>,
    /// __depends_on_any_ckA (not serialized).
    pub depends_on_any_ck_a: Option<Vec<String>>,
}

/// One element of `MT:list("userName"|"fullName"|"fullName_Meta", ...)`.
#[derive(Debug, Clone, Default)]
pub struct ListEntry {
    pub sn: String,
    pub full_name: String,
    pub user_name: String,
    pub name: String,
    pub fn_: String,
    pub load_order: i64,
    pub stack_depth: i64,
    pub ref_count: Option<i64>,
    pub depends_on_any_a: Option<Vec<String>>,
    pub display_name: String,
    pub orig_user_name: Option<String>,
    pub module_kind_t: Option<ModuleKindT>,
    pub forbidden_t: Option<ForbiddenT>,
}

/// Result of `MT:list(kind, status)`: plain names for "short"/"sn"/"both",
impl ListEntry {
    /// The Lua table MT:list() builds for one entry.
    /// shortcut: moduleKindT and forbiddenT are left out (no rt/ user reads them), add if a site needs them.
    pub fn to_ltbl(&self) -> LTbl {
        let mut t = LTbl::new();
        let mut put = |k: &str, v: LVal| { t.insert(k.into(), v); };
        put("sn", self.sn.clone().into());
        put("fullName", self.full_name.clone().into());
        put("userName", self.user_name.clone().into());
        put("name", self.name.clone().into());
        put("fn", self.fn_.clone().into());
        put("loadOrder", LVal::Int(self.load_order));
        put("stackDepth", LVal::Int(self.stack_depth));
        put("displayName", self.display_name.clone().into());
        put("origUserName", self.orig_user_name.clone().map_or(LVal::Bool(false), LVal::from));
        if let Some(r) = self.ref_count { put("ref_count", LVal::Int(r)); }
        if let Some(a) = &self.depends_on_any_a { put("depends_on_anyA", LVal::Tbl(array(a.iter().cloned().map(LVal::from)))); }
        t
    }
}

/// objects for "userName"/"fullName"/"fullName_Meta".
#[derive(Debug, Clone)]
pub enum ListResult {
    Names(Vec<String>),
    Entries(Vec<ListEntry>),
}

impl ListResult {
    /// The plain names ("short"/"sn"/"both" lists).
    pub fn names(self) -> Vec<String> {
        match self {
            ListResult::Names(a) => a,
            ListResult::Entries(a) => a.into_iter().map(|e| e.name).collect(),
        }
    }
    /// The entry objects ("userName"/"fullName"/"fullName_Meta" lists).
    pub fn entries(self) -> Vec<ListEntry> {
        match self {
            ListResult::Entries(a) => a,
            ListResult::Names(_) => Vec::new(),
        }
    }
}

/// `__stickyA` entry (MT:addStickyA).
#[derive(Debug, Clone, Default)]
pub struct StickyEntry {
    pub sn: String,
    pub fn_: String,
    pub version: Option<String>,
    pub user_name: String,
}

/// Argument of MT:getMTfromFile (tt).
#[derive(Debug, Clone, Default)]
pub struct MtFromFileArgs {
    pub fn_: String,
    pub msg: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct MT {
    pub c_rebuild_time: Option<f64>,      // c_rebuildTime
    pub c_short_time: Option<f64>,        // c_shortTime
    pub m_t: BTreeMap<String, MtEntry>,   // mT
    pub mt_version: i64,                  // MTversion
    pub family: BTreeMap<String, String>,
    pub mpath_a: Vec<String>,             // mpathA
    /// depthT: paired2pathT(LMOD_MAXDEPTH), mpath -> maxdepth.
    pub depth_t: BTreeMap<String, i64>,
    pub system_base_mpath: Option<String>, // systemBaseMPATH
    pub mpath_ref_count_t: Option<LTbl>,   // mpathRefCountT
    conflict_t: BTreeMap<String, Vec<MName>>, // __conflictT (serialized as conflictT via MName:print())
    sticky_a: Vec<StickyEntry>,               // __stickyA
    load_t: BTreeMap<String, String>,         // __loadT
    change_mpath: bool,                       // __changeMPATH
}

// ---- LTbl helpers ----

fn t_str(t: &LTbl, k: &str) -> Option<String> {
    match t.get(&k.into())? {
        LVal::Str(s) => Some(s.clone()),
        LVal::Int(_) | LVal::Num(_) => Some(t[&k.into()].to_lua_string()),
        _ => None,
    }
}
fn t_num(t: &LTbl, k: &str) -> Option<f64> {
    match t.get(&k.into())? {
        LVal::Int(i) => Some(*i as f64),
        LVal::Num(n) => Some(*n),
        LVal::Str(s) => s.trim().parse().ok(),
        _ => None,
    }
}
fn t_int(t: &LTbl, k: &str) -> Option<i64> {
    t_num(t, k).map(|n| n as i64)
}
fn t_tbl<'a>(t: &'a LTbl, k: &str) -> Option<&'a LTbl> {
    t.get(&k.into()).and_then(LVal::as_tbl)
}
fn str_a(t: &LTbl) -> Vec<String> {
    (1..=tbl_len(t)).filter_map(|i| t[&LKey::Int(i as i64)].as_str().map(str::to_string)).collect()
}
fn str_array(a: &[String]) -> LVal {
    LVal::Tbl(array(a.iter().map(|s| LVal::Str(s.clone()))))
}
fn put(t: &mut LTbl, k: &str, v: impl Into<LVal>) {
    t.insert(k.into(), v.into());
}
fn opt_num(v: Option<f64>) -> LVal {
    v.map_or(LVal::Bool(false), LVal::Num)
}

fn module_kind_t_from(t: &LTbl) -> ModuleKindT {
    ModuleKindT {
        kind: t_str(t, "kind").unwrap_or_default(),
        hidden_loaded: t.get(&"hidden_loaded".into()).is_some_and(LVal::truthy),
    }
}
fn module_kind_t_to(m: &ModuleKindT) -> LTbl {
    let mut t = LTbl::new();
    put(&mut t, "kind", m.kind.as_str());
    if m.hidden_loaded {
        put(&mut t, "hidden_loaded", true);
    }
    t
}
pub fn forbidden_t_from(t: &LTbl) -> ForbiddenT {
    ForbiddenT {
        forbidden_state: t_str(t, "forbiddenState").unwrap_or_default(),
        message: t_str(t, "message"),
        nearlymessage: t_str(t, "nearlymessage"),
        after: t_str(t, "after"),
    }
}
/// ForbiddenT as the Lua table (also what colorizePropA gets).
pub fn forbidden_t_to(f: &ForbiddenT) -> LTbl {
    let mut t = LTbl::new();
    put(&mut t, "forbiddenState", f.forbidden_state.as_str());
    for (k, v) in [("message", &f.message), ("nearlymessage", &f.nearlymessage), ("after", &f.after)] {
        if let Some(v) = v {
            put(&mut t, k, v.as_str());
        }
    }
    t
}

impl MtEntry {
    fn from_ltbl(t: &LTbl) -> MtEntry {
        MtEntry {
            full_name: t_str(t, "fullName").unwrap_or_default(),
            fn_: t_str(t, "fn").unwrap_or_default(),
            user_name: t_str(t, "userName").unwrap_or_default(),
            stack_depth: t_int(t, "stackDepth").unwrap_or(0),
            orig_user_name: t_str(t, "origUserName"),
            module_kind_t: t_tbl(t, "moduleKindT").map(module_kind_t_from),
            forbidden_t: t_tbl(t, "forbiddenT").map(forbidden_t_from),
            ref_count: t_int(t, "ref_count"),
            depends_on_any_a: t_tbl(t, "depends_on_anyA").map(str_a),
            status: t_str(t, "status").unwrap_or_default(),
            load_order: t_int(t, "loadOrder").unwrap_or(0),
            prop_t: t_tbl(t, "propT").cloned().unwrap_or_default(),
            wv: t_str(t, "wV"),
            hash: t_str(t, "hash"),
            action_a: t_tbl(t, "actionA").map(str_a),
            mcmd_t_64: t_tbl(t, "mcmdT_64").map(|m| {
                m.iter()
                    .filter_map(|(k, v)| match (k, v) {
                        (LKey::Str(k), LVal::Tbl(a)) => Some((k.clone(), str_a(a))),
                        _ => None,
                    })
                    .collect()
            }),
            mname_a: t_tbl(t, "mnameA").map(|a| {
                (1..=tbl_len(a))
                    .filter_map(|i| a[&LKey::Int(i as i64)].as_tbl())
                    .map(|e| EntryT {
                        sn: t_str(e, "sn").unwrap_or_default(),
                        fn_: t_str(e, "fn").unwrap_or_default(),
                        version: t_str(e, "version"),
                        user_name: t_str(e, "userName").unwrap_or_default(),
                        wv: None,
                    })
                    .collect()
            }),
            dep_t: t_tbl(t, "depT").cloned(),
            depends_on_any_ck_a: None,
        }
    }

    fn to_ltbl(&self) -> LTbl {
        let mut t = LTbl::new();
        put(&mut t, "fullName", self.full_name.as_str());
        put(&mut t, "fn", self.fn_.as_str());
        put(&mut t, "userName", self.user_name.as_str());
        put(&mut t, "stackDepth", self.stack_depth);
        if let Some(v) = &self.orig_user_name {
            put(&mut t, "origUserName", v.as_str());
        }
        if let Some(v) = &self.module_kind_t {
            put(&mut t, "moduleKindT", module_kind_t_to(v));
        }
        if let Some(v) = &self.forbidden_t {
            put(&mut t, "forbiddenT", forbidden_t_to(v));
        }
        if let Some(v) = self.ref_count {
            put(&mut t, "ref_count", v);
        }
        if let Some(v) = &self.depends_on_any_a {
            t.insert("depends_on_anyA".into(), str_array(v));
        }
        put(&mut t, "status", self.status.as_str());
        put(&mut t, "loadOrder", self.load_order);
        put(&mut t, "propT", self.prop_t.clone());
        put(&mut t, "wV", self.wv.clone().map_or(LVal::Bool(false), LVal::Str));
        if let Some(v) = &self.hash {
            put(&mut t, "hash", v.as_str());
        }
        if let Some(v) = &self.action_a {
            t.insert("actionA".into(), str_array(v));
        }
        if let Some(m) = &self.mcmd_t_64 {
            put(&mut t, "mcmdT_64", m.iter().map(|(k, a)| (LKey::Str(k.clone()), str_array(a))).collect::<LTbl>());
        }
        if let Some(a) = &self.mname_a {
            let a = array(a.iter().map(|e| {
                let mut x = LTbl::new();
                put(&mut x, "sn", e.sn.as_str());
                put(&mut x, "fn", e.fn_.as_str());
                if let Some(v) = &e.version {
                    put(&mut x, "version", v.as_str());
                }
                put(&mut x, "userName", e.user_name.as_str());
                LVal::Tbl(x)
            }));
            put(&mut t, "mnameA", a);
        }
        if let Some(d) = &self.dep_t {
            put(&mut t, "depT", d.clone());
        }
        t
    }
}

/// get_version_description() as the Lua table stored in depT.
fn version_description_to(v: &VersionDescription) -> LTbl {
    let mut t = LTbl::new();
    match v {
        VersionDescription::Between(is, ie) => {
            put(&mut t, "kind", "between");
            // MName:new stores a missing bound as false: {is, ie} keeps both slots.
            let bound = |b: &Option<String>| b.as_deref().map_or(LVal::Bool(false), LVal::from);
            let mut a = LTbl::new();
            a.insert(LKey::Int(1), bound(is));
            a.insert(LKey::Int(2), bound(ie));
            put(&mut t, "value", a);
        }
        VersionDescription::Fixed(v) => {
            put(&mut t, "kind", "fixed");
            put(&mut t, "value", v.as_str());
        }
        VersionDescription::Bool => {
            put(&mut t, "kind", "bool");
            put(&mut t, "value", true);
        }
    }
    t
}

/// The `LmodError{...}` / `LmodWarning{...}` argument.
fn msg_t(kv: &[(&str, &str)]) -> LTbl {
    msg_args(&kv.iter().map(|(k, v)| (*k, LVal::from(*v))).collect::<Vec<_>>())
}
fn lmod_error(kv: &[(&str, &str)]) {
    main_control::mcp().error(&msg_t(kv));
}
fn lmod_warning(kv: &[(&str, &str)]) {
    main_control::mcp().warning(&msg_t(kv));
}

fn rt_test() -> bool {
    crate::options::master_tbl().borrow().rt
}

/// l_build_AB
fn build_ab<T>(a: &mut Vec<(i64, String, T)>, b: &mut Vec<(i64, String, T)>, load_order: i64, name: &str, value: T) {
    if load_order > 0 {
        a.push((load_order, name.to_string(), value));
    } else {
        b.push((load_order.abs(), name.to_string(), value));
    }
}

/// Sort a and b by (loadOrder, name) and return a's values then b's.
fn sorted_ab<T>(mut a: Vec<(i64, String, T)>, mut b: Vec<(i64, String, T)>) -> Vec<T> {
    a.sort_by(|x, y| (x.0, &x.1).cmp(&(y.0, &y.1)));
    b.sort_by(|x, y| (x.0, &x.1).cmp(&(y.0, &y.1)));
    a.into_iter().chain(b).map(|x| x.2).collect()
}

/// Parse a serialized `_ModuleTable_` string; None when it is corrupt.
fn load_mt_string(s: &str) -> Option<LTbl> {
    crate::lua::sandbox::with_lua(|lua| {
        let env = lua.create_table().ok()?;
        lua.load(&*crate::tools::bytes::encode(s)).set_environment(env.clone()).exec().ok()?;
        let v: omnilua::Value = env.get("_ModuleTable_").ok()?;
        crate::lua::bridge::to_lval(&v).and_then(|v| match v {
            LVal::Tbl(t) => Some(t),
            _ => None,
        })
    })
}

impl MT {
    /// MT:name()
    pub fn name() -> &'static str {
        "_ModuleTable_"
    }

    /// The fields l_new sets before it reads `s`.
    fn blank() -> MT {
        MT { mt_version: 3, ..Default::default() }
    }

    /// l_new(self, s, restoreFn): parse a serialized MT (or None: fresh from env).
    pub fn new(s: Option<&str>, restore_fn: Option<&str>) -> MT {
        dbg::start(&["MT l_new(s,restoreFn:", restore_fn.unwrap_or("false"), ")"]);
        let current_mpath = crate::tools::bytes::var(MODULE_PATH).ok();
        dbg::print(&["currentMPATH: ", current_mpath.as_deref().unwrap_or("nil"), "\n"]);
        let Some(s) = s else {
            let mut o = MT::blank();
            if let Some(cur) = &current_mpath {
                o.mpath_a = path2path_a(Some(cur), ":", true);
                o.system_base_mpath = Some(o.mpath_a.join(":"));
            }
            let maxdepth = cosmic::value("LMOD_MAXDEPTH");
            // paired2pathT(nil) is {}
            o.depth_t = maxdepth.as_deref().map(|m| crate::utils::paired2path_t(Some(m))).unwrap_or_default();
            dbg::print(&["LMOD_MAXDEPTH: ", maxdepth.as_deref().unwrap_or("nil"), "\n"]);
            dbg::print(&["s is nil\n"]);
            dbg::fini("MT l_new");
            return o;
        };

        let Some(t) = load_mt_string(s) else {
            // Do not call LmodError here. It leads to an endless loop.
            let msg = match restore_fn {
                Some(f) => i18n("e_coll_corrupt", &msg_t(&[("fn", f)])),
                None => i18n("e_MT_corrupt", &LTbl::new()),
            };
            lmod_error_exit(Some(&msg.unwrap_or_default()));
        };
        let mut o = MT::from_ltbl(&t);

        S_LOAD_ORDER.with(|c| c.set(o.m_t.len() as i64));

        // No matter what the MODULEPATH was before use the current
        // environment value. Unless it is a module restore.
        if restore_fn.is_none() {
            o.mpath_a = path2path_a(current_mpath.as_deref(), ":", true);
        }
        dbg::fini("MT l_new");
        o
    }

    /// MT:singleton(t); `testing` clears it first. The live MT is the one in
    /// the bottom frame; FrameStk::singleton() owns that copy.
    pub fn singleton(testing: bool) -> Rc<RefCell<MT>> {
        if testing {
            dbg::print(&["Clearing s_mt\n"]);
            S_MT.with(|m| *m.borrow_mut() = None);
            remove_env_mt();
        }
        if let Some(mt) = S_MT.with(|m| m.borrow().clone()) {
            return mt;
        }
        dbg::start(&["MT:singleton()"]);
        let s = crate::utils::get_mt();
        let mt = Rc::new(RefCell::new(MT::new(s.as_deref(), None)));
        if dbg::active() {
            let s = mt.borrow().serialize_tbl(true);
            dbg::print(&["s_mt: ", &s]);
        }
        dbg::fini("MT:singleton");
        S_MT.with(|m| *m.borrow_mut() = Some(mt.clone()));
        mt
    }

    /// MT:__clearMT(t)
    pub fn clear_mt(testing: bool) {
        if testing {
            dbg::print(&["Clearing s_mt\n"]);
            S_MT.with(|m| *m.borrow_mut() = None);
        }
    }

    /// Drop the singleton without a debug line (`s_mt = false` in getMTfromFile).
    fn reset_singleton() {
        S_MT.with(|m| *m.borrow_mut() = None);
    }

    /// MT:__convertMT(v2)
    pub fn convert_mt(&mut self, v2: &LTbl) {
        self.mt_version = 3;
        self.c_rebuild_time = t_num(v2, "c_rebuildTime");
        self.c_short_time = t_num(v2, "c_shortTime");
        self.depth_t = BTreeMap::new();
        self.family = t_tbl(v2, "family").map(str_map).unwrap_or_default();
        self.mpath_a = t_tbl(v2, "mpathA").map(str_a).unwrap_or_default();
        self.system_base_mpath = t_str(v2, "systemBaseMPATH");
        let mut m_t = BTreeMap::new();
        for (sn, vv) in t_tbl(v2, "mT").into_iter().flatten() {
            let (LKey::Str(sn), LVal::Tbl(vv)) = (sn, vv) else { continue };
            let full_name = t_str(vv, "fullName").unwrap_or_default();
            let is_default = t_int(vv, "default") == Some(1);
            m_t.insert(
                sn.clone(),
                MtEntry {
                    fn_: t_str(vv, "FN").unwrap_or_default(),
                    user_name: if is_default { sn.clone() } else { full_name.clone() },
                    full_name,
                    hash: t_str(vv, "hash"),
                    load_order: t_int(vv, "loadOrder").unwrap_or(0),
                    prop_t: t_tbl(vv, "propT").cloned().unwrap_or_default(),
                    status: t_str(vv, "status").unwrap_or_default(),
                    wv: t_str(vv, "wV"),
                    ..Default::default()
                },
            );
        }
        self.m_t = m_t;
    }

    /// Table form for serializeTbl (only non-`__` keys).
    pub fn to_ltbl(&self) -> LTbl {
        let mut t = LTbl::new();
        put(&mut t, "c_rebuildTime", opt_num(self.c_rebuild_time));
        put(&mut t, "c_shortTime", opt_num(self.c_short_time));
        put(&mut t, "mT", self.m_t.iter().map(|(k, e)| (LKey::Str(k.clone()), LVal::Tbl(e.to_ltbl()))).collect::<LTbl>());
        put(&mut t, "MTversion", self.mt_version);
        put(&mut t, "family", self.family.iter().map(|(k, v)| (LKey::Str(k.clone()), LVal::Str(v.clone()))).collect::<LTbl>());
        t.insert("mpathA".into(), str_array(&self.mpath_a));
        put(&mut t, "depthT", self.depth_t.iter().map(|(k, v)| (LKey::Str(k.clone()), LVal::Int(*v))).collect::<LTbl>());
        if let Some(v) = &self.system_base_mpath {
            put(&mut t, "systemBaseMPATH", v.as_str());
        }
        if let Some(v) = &self.mpath_ref_count_t {
            put(&mut t, "mpathRefCountT", v.clone());
        }
        t
    }

    /// Build from the `_ModuleTable_` table (v3 or v2 via convert_mt).
    pub fn from_ltbl(t: &LTbl) -> MT {
        let mut o = MT::blank();
        if t_int(t, "version") == Some(2) {
            o.convert_mt(t);
            return o;
        }
        if t.contains_key(&"c_rebuildTime".into()) {
            o.c_rebuild_time = t_num(t, "c_rebuildTime");
        }
        if t.contains_key(&"c_shortTime".into()) {
            o.c_short_time = t_num(t, "c_shortTime");
        }
        if let Some(m) = t_tbl(t, "mT") {
            o.m_t = m
                .iter()
                .filter_map(|(k, v)| match (k, v) {
                    (LKey::Str(k), LVal::Tbl(v)) => Some((k.clone(), MtEntry::from_ltbl(v))),
                    _ => None,
                })
                .collect();
        }
        if let Some(v) = t_int(t, "MTversion") {
            o.mt_version = v;
        }
        if let Some(f) = t_tbl(t, "family") {
            o.family = str_map(f);
        }
        if let Some(a) = t_tbl(t, "mpathA") {
            o.mpath_a = str_a(a);
        }
        if let Some(d) = t_tbl(t, "depthT") {
            o.depth_t = d
                .iter()
                .filter_map(|(k, v)| match (k, v) {
                    (LKey::Str(k), LVal::Int(i)) => Some((k.clone(), *i)),
                    (LKey::Str(k), LVal::Num(n)) => Some((k.clone(), *n as i64)),
                    _ => None,
                })
                .collect();
        }
        o.system_base_mpath = t_str(t, "systemBaseMPATH");
        o.mpath_ref_count_t = t_tbl(t, "mpathRefCountT").cloned();

        // Convert the list of MName constructors into mnames that hold the conflicts.
        if let Some(ct) = t_tbl(t, "conflictT").filter(|c| !c.is_empty()) {
            for (sn, vv) in ct {
                let (LKey::Str(sn), LVal::Tbl(vv)) = (sn, vv) else { continue };
                let a = (1..=tbl_len(vv))
                    .filter_map(|i| vv[&LKey::Int(i as i64)].as_tbl())
                    .map(|c| {
                        MName::new(
                            &t_str(c, "sType").unwrap_or_default(),
                            &t_str(c, "userName").unwrap_or_default(),
                            t_str(c, "action").as_deref(),
                            t_str(c, "is").as_deref(),
                            t_str(c, "ie").as_deref(),
                        )
                    })
                    .collect();
                o.conflict_t.insert(sn.clone(), a);
            }
        }
        o
    }

    /// MT:add(mname, status, loadOrder)
    pub fn add(&mut self, mname: &mut MName, status: &str, load_order: Option<i64>) {
        let sn = mname.sn().expect("MT:add: sn");
        let old_status = self.m_t.get(&sn).map(|e| e.status.clone());
        let load_order = load_order.unwrap_or(-1);

        // Issue #604: If old_status is "inactive" then ref_count must be nil.
        //             The ref_count will be bumped back up by the loading of
        //             modules that depend on the dependent modules.
        let mut ref_count = mname.ref_count();
        if old_status.as_deref() == Some("inactive") && status != "inactive" && mname.get_depends_on_flag() {
            ref_count = Some(0);
        }
        let entry = MtEntry {
            full_name: mname.full_name().unwrap_or_default(),
            fn_: mname.fn_().unwrap_or_default(),
            user_name: mname.user_name(),
            stack_depth: mname.stack_depth(),
            orig_user_name: mname.orig_user_name(),
            module_kind_t: mname.module_kind_t(),
            forbidden_t: mname.forbidden_t(),
            ref_count,
            depends_on_any_a: mname.get_depends_on_any_a(),
            status: status.to_string(),
            load_order,
            prop_t: LTbl::new(),
            wv: mname.wv(),
            ..Default::default()
        };
        self.m_t.insert(sn, entry);
        if status != "inactive" && old_status.as_deref() != Some("inactive") {
            self.safely_incr_ref_count(mname);
        }
    }

    /// MT:reportContents(t): (module names, "module use" paths).
    pub fn report_contents(&self, fn_: Option<&str>) -> (Vec<String>, Vec<String>) {
        dbg::start(&["mt:reportContents(", fn_.unwrap_or("nil"), ")"]);
        let mut a = Vec::new();
        let mut use_path_a = Vec::new();
        let Some(s) = fn_.and_then(|f| std::fs::read(crate::tools::bytes::path(f)).ok()) else {
            dbg::fini("mt:reportContents");
            return (a, use_path_a);
        };
        let s = crate::tools::bytes::decode(&s);
        let l_mt = MT::new(Some(&s), fn_);
        let kind = if cosmic::value("LMOD_PIN_VERSIONS").as_deref() == Some("no") { "userName" } else { "fullName" };
        for e in l_mt.list(kind, "active").entries() {
            a.push(e.name);
        }

        // Compute paths from "module use" (not base, not from loaded modules).
        if !l_mt.mpath_a.is_empty() {
            let mut base_path_t = std::collections::BTreeSet::new();
            if let Some(base) = l_mt.system_base_mpath.as_deref().filter(|b| !b.is_empty()) {
                base_path_t.extend(path2path_a(Some(base), ":", true));
            }
            let module_path_t = paths_from_action_a(&l_mt.m_t);
            for p in &l_mt.mpath_a {
                if !p.is_empty() && !base_path_t.contains(p) && !module_path_t.contains(p) {
                    use_path_a.push(p.clone());
                }
            }
        }
        dbg::fini("mt:reportContents");
        (a, use_path_a)
    }

    /// MT:changeMPATH()
    pub fn change_mpath(&self) -> bool {
        self.change_mpath
    }
    /// MT:set_MPATH_change_flag()
    pub fn set_mpath_change_flag(&mut self) {
        dbg::print(&["MT:set_MPATH_change_flag(self)\n"]);
        self.change_mpath = true
    }
    /// MT:reset_MPATH_change_flag()
    pub fn reset_mpath_change_flag(&mut self) {
        self.change_mpath = false
    }
    /// MT:add_actionA(sn, action, value)
    pub fn add_action_a(&mut self, sn: &str, action: &str, value: &str) {
        if let Some(entry) = self.m_t.get_mut(sn) {
            entry.action_a.get_or_insert_with(Vec::new).push(format!("{action}(\"MODULEPATH\",\"{value}\")"));
        }
    }
    /// MT:get_actionA(sn)
    pub fn get_action_a(&self, sn: &str) -> Vec<String> {
        self.m_t.get(sn).and_then(|e| e.action_a.clone()).unwrap_or_default()
    }
    /// MT:add_sh2mf_cmds(sn, script, mcmdA)
    pub fn add_sh2mf_cmds(&mut self, sn: &str, script: &str, mcmd_a: &[String]) {
        if let Some(entry) = self.m_t.get_mut(sn) {
            let a64 = mcmd_a.iter().map(|c| encode64(c)).collect();
            entry.mcmd_t_64.get_or_insert_with(BTreeMap::new).insert(encode64(script), a64);
        }
    }
    /// MT:get_sh2mf_cmds(sn, script)
    pub fn get_sh2mf_cmds(&self, sn: &str, script: &str) -> Option<Vec<String>> {
        let m = self.m_t.get(sn)?.mcmd_t_64.as_ref().filter(|m| !m.is_empty())?;
        let a64 = m.get(&encode64(script))?;
        Some(a64.iter().map(|c| decode64(c)).collect())
    }
    /// MT:setStatus(sn, status)
    pub fn set_status(&mut self, sn: &str, status: &str) {
        if let Some(entry) = self.m_t.get_mut(sn) {
            entry.status = status.to_string();
            if status == "active" {
                entry.load_order = S_LOAD_ORDER.with(|c| {
                    c.set(c.get() + 1);
                    c.get()
                });
            }
        }
    }
    /// MT:status(sn)
    pub fn status(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.status.clone())
    }
    /// MT:exists(sn, fullName)
    pub fn exists(&self, sn: &str, full_name: Option<&str>) -> bool {
        let Some(entry) = self.m_t.get(sn) else { return false };
        match full_name {
            None => true,
            Some(f) => entry.status != "inactive" && entry.full_name == f,
        }
    }
    /// MT:moduleKindT(sn)
    pub fn module_kind_t(&self, sn: &str) -> Option<ModuleKindT> {
        self.m_t.get(sn).and_then(|e| e.module_kind_t.clone())
    }
    /// MT:setRebuildTime(long, short)
    pub fn set_rebuild_time(&mut self, long: Option<f64>, short: Option<f64>) {
        let (l, s) = (long.map_or("nil".into(), crate::lval::fmt_num), short.map_or("nil".into(), crate::lval::fmt_num));
        dbg::start_level(Some(2.0), &["MT:setRebuildTime(long: ", &l, ", short: ", &s, ")"]);
        self.c_rebuild_time = long;
        self.c_short_time = short;
        dbg::fini("MT:setRebuildTime");
    }

    /// l_setLoadOrder(self)
    fn set_load_order(&mut self) {
        let a = self.list("short", "active").names();
        for (i, sn) in a.iter().enumerate() {
            if let Some(e) = self.m_t.get_mut(sn) {
                e.load_order = i as i64 + 1;
            }
        }
    }

    /// MT:serializeTbl(state); `pretty` = state == "pretty".
    pub fn serialize_tbl(&self, pretty: bool) -> String {
        let mut mt = self.clone();
        let r_test = rt_test();
        if r_test {
            mt.c_rebuild_time = None;
            mt.c_short_time = None;
        }
        mt.set_load_order();
        let mut t = mt.to_ltbl();

        if !self.conflict_t.is_empty() {
            let tt: LTbl = mt
                .conflict_t
                .iter()
                .map(|(sn, vv)| (LKey::Str(sn.clone()), LVal::Tbl(array(vv.iter().map(|m| LVal::Tbl(m.print()))))))
                .collect();
            put(&mut t, "conflictT", tt);
        }

        if pretty {
            if let Some(LVal::Tbl(m_t)) = t.get_mut(&"mT".into()) {
                for (sn, e) in &mt.m_t {
                    let Some(mcmd_t_64) = e.mcmd_t_64.as_ref().filter(|m| !m.is_empty()) else { continue };
                    let mcmd_t: LTbl = mcmd_t_64
                        .iter()
                        .map(|(script64, a64)| {
                            let a: Vec<String> = a64.iter().map(|c| decode64(c)).collect();
                            (LKey::Str(decode64(script64)), str_array(&a))
                        })
                        .collect();
                    let Some(LVal::Tbl(entry)) = m_t.get_mut(&LKey::Str(sn.clone())) else { continue };
                    put(entry, "mcmdT", mcmd_t);
                    if r_test {
                        entry.remove(&"mcmdT_64".into());
                    }
                }
            }
        }

        let opts = Opts { indent: pretty.then(String::new), name: Some(MT::name().into()), ..Default::default() };
        serialize_tbl(&opts, &LVal::Tbl(t))
    }

    /// MT:encodeMT(): env var name -> value (build_MT_envT).
    pub fn encode_mt(&self) -> BTreeMap<String, String> {
        crate::utils::build_mt_env_t(&self.serialize_tbl(false))
    }
    /// MT:remove(sn)
    pub fn remove(&mut self, sn: &str) {
        self.m_t.remove(sn);
    }

    /// MT:list(kind, status)
    pub fn list(&self, kind: &str, status: &str) -> ListResult {
        dbg::print(&["MT:list(kind: ", kind, ", status:", status, ")\n"]);
        let want = |v: &MtEntry| (status == "any" || status == v.status) && v.status != "pending";
        match kind {
            "short" | "sn" | "both" => {
                let (mut a, mut b) = (Vec::new(), Vec::new());
                for (k, v) in self.m_t.iter().filter(|(_, v)| want(v)) {
                    if kind != "both" {
                        build_ab(&mut a, &mut b, v.load_order, k, k.clone());
                        continue;
                    }
                    build_ab(&mut a, &mut b, v.load_order, &v.user_name, v.user_name.clone());
                    if &v.user_name != k {
                        build_ab(&mut a, &mut b, v.load_order, k, k.clone());
                    }
                    if v.user_name != v.full_name {
                        build_ab(&mut a, &mut b, v.load_order, &v.full_name, v.full_name.clone());
                    }
                }
                ListResult::Names(sorted_ab(a, b))
            }
            "userName" | "fullName" | "fullName_Meta" => {
                let (mut a, mut b) = (Vec::new(), Vec::new());
                for (k, v) in self.m_t.iter().filter(|(_, v)| want(v)) {
                    if kind == "fullName_Meta" && v.stack_depth != 0 {
                        continue;
                    }
                    let name = if kind == "userName" { &v.user_name } else { &v.full_name };
                    let obj = ListEntry {
                        sn: k.clone(),
                        full_name: v.full_name.clone(),
                        user_name: v.user_name.clone(),
                        name: name.clone(),
                        fn_: v.fn_.clone(),
                        load_order: v.load_order,
                        stack_depth: v.stack_depth,
                        ref_count: v.ref_count,
                        depends_on_any_a: v.depends_on_any_a.clone(),
                        display_name: v.full_name.clone(),
                        orig_user_name: v.orig_user_name.clone(),
                        module_kind_t: v.module_kind_t.clone(),
                        forbidden_t: v.forbidden_t.clone(),
                    };
                    build_ab(&mut a, &mut b, v.load_order, name, obj);
                }
                ListResult::Entries(sorted_ab(a, b))
            }
            _ => ListResult::Names(Vec::new()),
        }
    }

    /// MT:empty()
    pub fn empty(&self) -> bool {
        self.m_t.is_empty()
    }

    /// MT:add_property(sn, name, value)
    pub fn add_property(&mut self, sn: &str, name: &str, value: &str) {
        dbg::start(&["MT:add_property(\"", sn, "\", \"", name, "\", \"", value, "\")"]);
        let Some(entry) = self.m_t.get_mut(sn) else {
            lmod_error(&[("msg", "e_No_Mod_Entry"), ("routine", "MT:add_property()"), ("name", sn)]);
            return;
        };
        let mut t = match entry.prop_t.get(&name.into()) {
            Some(LVal::Tbl(t)) => t.clone(),
            _ => LTbl::new(),
        };
        let rc = crate::read_lmodrc::ReadLmodRC::singleton();
        rc.borrow().valid_prop_value(name, value, &mut t);
        put(&mut entry.prop_t, name, t);
        dbg::fini("MT:add_property");
    }

    /// MT:remove_property(sn, name, value)
    pub fn remove_property(&mut self, sn: &str, name: &str, value: &str) {
        dbg::start(&["MT:remove_property(\"", sn, "\", \"", name, "\", \"", value, "\")"]);
        if !self.m_t.contains_key(sn) {
            lmod_error(&[("msg", "e_No_Mod_Entry"), ("routine", "MT:remove_property()"), ("name", sn)]);
            return;
        }
        let rc = crate::read_lmodrc::ReadLmodRC::singleton();
        let Some(prop_kind_t) = t_tbl(rc.borrow().prop_t(), name).cloned() else {
            lmod_error(&[("msg", "e_No_PropT_Entry"), ("routine", "MT:remove_property()"), ("location", "entry"), ("name", name)]);
            return;
        };
        let Some(valid_t) = t_tbl(&prop_kind_t, "validT").cloned() else {
            lmod_error(&[
                ("msg", "e_No_PropT_Entry"),
                ("routine", "MT:remove_property()"),
                ("location", "validT table"),
                ("name", name),
            ]);
            return;
        };
        let entry = self.m_t.get_mut(sn).unwrap();
        let mut t = t_tbl(&entry.prop_t, name).cloned().unwrap_or_default();
        for v in split(value, ":") {
            if !valid_t.contains_key(&LKey::Str(v.clone())) {
                lmod_error(&[("msg", "e_No_ValidT_Entry"), ("routine", "MT:remove_property()"), ("name", name), ("value", value)]);
            }
            t.remove(&LKey::Str(v));
        }
        put(&mut entry.prop_t, name, t);
        dbg::fini("MT:remove_property");
    }

    /// MT:list_w_property(idx, sn, style, legendT): row cells for ColumnTable.
    pub fn list_w_property(&self, idx: usize, sn: &str, style: &str, legend_t: &mut BTreeMap<String, String>) -> Vec<String> {
        dbg::start(&["MT:list_w_property(\"", sn, "\", \"", style, "\")"]);
        let mrc = MRC::singleton();
        let Some(entry) = self.m_t.get(sn) else {
            lmod_error(&[("msg", "e_No_Mod_Entry"), ("routine", "MT:list_w_property()"), ("name", sn)]);
            return Vec::new();
        };
        let mod_t = crate::mrc::ModT {
            full_name: entry.full_name.clone(),
            sn: sn.to_string(),
            fn_: Some(entry.fn_.clone()),
            ..Default::default()
        };
        let mut result_a = crate::utils::colorize_prop_a(
            style,
            self,
            &mod_t,
            entry.orig_user_name.as_deref(),
            &mrc.borrow(),
            Some(&entry.prop_t),
            legend_t,
            entry.forbidden_t.as_ref(),
        );
        dbg::print(&[
            "resultA: ",
            result_a.first().map_or("nil", |s| s.as_str()),
            " ",
            result_a.get(1).map_or("nil", |s| s.as_str()),
            "\n",
        ]);
        if let Some(r) = result_a.get_mut(1) {
            *r = format!("({r})");
        }
        result_a.insert(0, format!("{idx:3})"));
        dbg::fini("MT:list_w_property");
        result_a
    }

    /// MT:haveProperty(sn, propName, propValue)
    pub fn have_property(&self, sn: &str, prop_name: &str, prop_value: &str) -> bool {
        self.m_t
            .get(sn)
            .and_then(|e| t_tbl(&e.prop_t, prop_name))
            .and_then(|t| t.get(&prop_value.into()))
            .is_some_and(LVal::truthy)
    }
    /// MT:have(sn, status)
    pub fn have(&self, sn: &str, status: &str) -> bool {
        self.m_t.get(sn).is_some_and(|e| status == "any" || status == e.status)
    }

    /// MT:find_possible_sn(userName): (matched, sn).
    pub fn find_possible_sn(&self, user_name: &str) -> (bool, String) {
        let mut sn = user_name;
        loop {
            if self.exists(sn, None) {
                return (true, sn.to_string());
            }
            match sn.rfind('/') {
                Some(idx) => sn = &sn[..idx],
                None => return (false, user_name.to_string()),
            }
        }
    }

    /// MT:lookup_w_userName(userName): sn or None.
    pub fn lookup_w_user_name(&self, user_name: &str) -> Option<String> {
        let (sn_match, sn) = self.find_possible_sn(user_name);
        if !sn_match {
            return None;
        }
        // Case 1: userName -> sn ?
        if user_name == sn {
            return Some(sn);
        }
        // Case 2: userName -> fullName ?
        let full_name = self.full_name(&sn).unwrap_or_default();
        if user_name == full_name {
            return Some(sn);
        }
        // Case 3: Partial match?
        let partial_match = gsub(&format!("^{}", escape(user_name)), "//+", "/");
        if find(&full_name, &partial_match, 1, false).is_some() {
            return Some(sn);
        }
        // Case 4: Partial version match (e.g. c/1 matches loaded c/1.0)
        let req_version = extract_version(user_name, &sn);
        if req_version.is_some() && crate::utils::version_prefix_match(req_version.as_deref(), extract_version(&full_name, &sn).as_deref()) {
            return Some(sn);
        }
        None
    }

    /// MT:userName(sn)
    pub fn user_name(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.user_name.clone())
    }
    /// MT:fullName(sn)
    pub fn full_name(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.full_name.clone())
    }
    /// MT:wV(sn)
    pub fn wv(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).and_then(|e| e.wv.clone())
    }
    /// MT:fn(sn)
    pub fn fn_(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.fn_.clone())
    }
    /// MT:version(sn)
    pub fn version(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).and_then(|e| extract_version(&e.full_name, sn))
    }
    /// MT:stackDepth(sn)
    pub fn stack_depth(&self, sn: &str) -> Option<i64> {
        self.m_t.get(sn).map(|e| e.stack_depth)
    }

    /// MT:safely_incr_ref_count(mname)
    pub fn safely_incr_ref_count(&mut self, mname: &mut MName) {
        let sn = mname.sn().expect("MT:safely_incr_ref_count: sn");
        let Some(entry) = self.m_t.get_mut(&sn) else {
            dbg::print(&["MT:safely_incr_ref_count(): Did not find: ", &sn, "\n"]);
            return;
        };
        if !mname.get_depends_on_flag() && entry.ref_count.is_none() {
            dbg::print(&["MT:safely_incr_ref_count(): depends_on_flag not set ", &sn, "\n"]);
            return;
        }
        let n = entry.ref_count.unwrap_or(0) + 1;
        entry.ref_count = Some(n);
        dbg::print(&["MT:safely_incr_ref_count(): stackDepth > 0, sn: ", &sn, ", new ref_count: ", &n.to_string(), "\n"]);
    }
    /// MT:decr_ref_count(sn)
    pub fn decr_ref_count(&mut self, sn: &str) -> Option<i64> {
        let Some(entry) = self.m_t.get_mut(sn).filter(|e| e.ref_count.is_some()) else {
            dbg::print(&["MT:decr_ref_count(): sn: ", sn, ", ref_count: nil\n"]);
            return None;
        };
        let n = entry.ref_count.unwrap() - 1;
        entry.ref_count = Some(n);
        dbg::print(&["MT:decr_ref_count(): sn: ", sn, ", ref_count: ", &n.to_string(), "\n"]);
        Some(n)
    }
    /// MT:get_ref_count(sn)
    pub fn get_ref_count(&self, sn: &str) -> Option<i64> {
        self.m_t.get(sn).and_then(|e| e.ref_count)
    }
    /// MT:get_depends_on_anyA(sn)
    pub fn get_depends_on_any_a(&self, sn: &str) -> Option<Vec<String>> {
        self.m_t.get(sn).filter(|e| e.ref_count.is_some()).and_then(|e| e.depends_on_any_a.clone())
    }
    /// MT:save_depends_on_any(sn, child_sn)
    pub fn save_depends_on_any(&mut self, sn: &str, child_sn: &str) {
        let entry = self.m_t.get_mut(sn).expect("MT:save_depends_on_any: entry");
        entry.depends_on_any_a.get_or_insert_with(Vec::new).push(child_sn.to_string());
    }
    /// MT:pop_depends_on_any(sn)
    pub fn pop_depends_on_any(&mut self, sn: &str) -> Option<String> {
        let entry = self.m_t.get_mut(sn).expect("MT:pop_depends_on_any: entry");
        let a = entry.depends_on_any_a.as_mut().filter(|a| !a.is_empty())?;
        Some(a.remove(0))
    }
    /// MT:pop_depends_on_any_ck(sn)
    pub fn pop_depends_on_any_ck(&mut self, sn: &str) -> Option<String> {
        dbg::start(&["MT:pop_depends_on_any_ck(sn: \"", sn, "\")"]);
        let entry = self.m_t.get_mut(sn).expect("MT:pop_depends_on_any_ck: entry");
        let Some(any_a) = entry.depends_on_any_a.as_ref().filter(|a| !a.is_empty()) else {
            dbg::fini("MT:pop_depends_on_any_ck with no doA");
            return None;
        };
        let ck_a = entry.depends_on_any_ck_a.get_or_insert_with(|| any_a.clone());
        let child_sn = (!ck_a.is_empty()).then(|| ck_a.remove(0));
        dbg::print(&["child_sn: ", child_sn.as_deref().unwrap_or("nil"), "\n"]);
        dbg::fini("MT:pop_depends_on_any_ck");
        child_sn
    }

    /// MT:updateMPathA(value): string is split on ':', None clears.
    pub fn update_mpath_a_str(&mut self, value: Option<&str>) {
        self.mpath_a = match value {
            Some(v) => path2path_a(Some(v), ":", true),
            None => Vec::new(),
        };
    }
    /// MT:updateMPathA(value) with a table value.
    pub fn update_mpath_a(&mut self, value: Vec<String>) {
        self.mpath_a = value;
    }
    /// MT:modulePathA()
    pub fn module_path_a(&self) -> &[String] {
        &self.mpath_a
    }
    /// MT:maxDepthT()
    pub fn max_depth_t(&self) -> &BTreeMap<String, i64> {
        &self.depth_t
    }
    /// MT:getShortTime()
    pub fn get_short_time(&self) -> Option<f64> {
        self.c_short_time
    }
    /// MT:getRebuildTime()
    pub fn get_rebuild_time(&self) -> Option<f64> {
        self.c_rebuild_time
    }
    /// MT:addStickyA(sn)
    pub fn add_sticky_a(&mut self, sn: &str) {
        let entry = self.m_t.get(sn).expect("MT:addStickyA: entry");
        self.sticky_a.push(StickyEntry {
            sn: sn.to_string(),
            fn_: entry.fn_.clone(),
            version: extract_version(&entry.full_name, sn),
            user_name: entry.user_name.clone(),
        });
    }
    /// MT:getStickyA()
    pub fn get_sticky_a(&self) -> &[StickyEntry] {
        &self.sticky_a
    }
    /// MT:userLoad(sn, userName)
    pub fn user_load(&mut self, sn: &str, user_name: &str) {
        dbg::start(&["MT:userLoad(", sn, ")"]);
        self.load_t.insert(sn.to_string(), user_name.to_string());
        dbg::fini("MT:userLoad");
    }

    /// MT:reportChanges()
    pub fn report_changes(&self) {
        dbg::start(&["MT:reportChanges()"]);
        if !crate::shells::base_shell::shell().is_active() {
            dbg::print(&["Expansion is inactive\n"]);
            dbg::fini("MT:reportChanges");
            return;
        }
        let orig_mt = FrameStk::singleton().borrow().orig_mt();
        let orig_mt = orig_mt.borrow();
        let (mut inactive_a, mut active_a, mut changed_a, mut reload_a) = (vec![], vec![], vec![], vec![]);

        for (sn, v_orig) in &orig_mt.m_t {
            if self.have(sn, "inactive") && v_orig.status == "active" {
                inactive_a.push(v_orig.user_name.clone());
            } else if self.have(sn, "active") {
                let full_name = self.full_name(sn).unwrap_or_default();
                if v_orig.status == "inactive" {
                    active_a.push(full_name);
                } else if self.fn_(sn).as_deref() != Some(v_orig.fn_.as_str()) {
                    if full_name == v_orig.full_name {
                        reload_a.push(v_orig.full_name.clone());
                    } else if self.load_t.get(sn) != Some(&full_name) {
                        changed_a.push(format!("{} => {}", v_orig.full_name, full_name));
                    }
                }
            }
        }

        let mut entries = false;
        for (key, a) in [
            ("m_Inactive_Modules", inactive_a),
            ("m_Activate_Modules", active_a),
            ("m_Reload_Modules", reload_a),
            ("m_Reload_Version_Chng", changed_a),
        ] {
            if !a.is_empty() {
                entries = true;
                column_list(i18n(key, &LTbl::new()).as_deref(), a);
            }
        }
        if entries {
            let _ = std::io::stderr().write_all(b"\n");
        }
        dbg::fini("MT:reportChanges");
    }

    /// MT:setfamily(familyNm, mName): previous holder of the family.
    pub fn setfamily(&mut self, family_nm: &str, m_name: &str) -> Option<String> {
        let results = self.family.insert(family_nm.to_string(), m_name.to_string());
        for prefix in build_family_prefix() {
            let n = format!("{prefix}{}", family_nm.to_uppercase());
            let mcp_g = main_control::MCP();
            mcp_g.setenv(&argt("setenv", &n, Some(m_name)));
            let version = main_control::mcp().my_module_version();
            // FrameStk:version() is false when there is no version: Lua sets "false".
            mcp_g.setenv(&argt("setenv", &format!("{n}_VERSION"), Some(version.as_deref().unwrap_or("false"))));
        }
        results
    }
    /// MT:unsetfamily(familyNm)
    pub fn unsetfamily(&mut self, family_nm: &str) {
        for prefix in build_family_prefix() {
            let n = format!("{prefix}{}", family_nm.to_uppercase());
            let mcp_g = main_control::MCP();
            mcp_g.unsetenv(&argt("unsetenv", &n, Some("")));
            mcp_g.unsetenv(&argt("unsetenv", &format!("{n}_VERSION"), Some("")));
        }
        self.family.remove(family_nm);
    }
    /// MT:getfamily(familyNm) (the nil-arg form is `self.family`).
    pub fn getfamily(&self, family_nm: &str) -> Option<String> {
        self.family.get(family_nm).cloned()
    }

    /// MT:pushInheritFn(sn, mname)
    pub fn push_inherit_fn(&mut self, sn: &str, mname: &mut MName) {
        let entry_t = EntryT {
            sn: mname.sn().unwrap_or_default(),
            fn_: mname.fn_().unwrap_or_default(),
            version: mname.version(),
            user_name: mname.user_name(),
            wv: None,
        };
        let entry = self.m_t.get_mut(sn).expect("MT:pushInheritFn: entry");
        entry.mname_a.get_or_insert_with(Vec::new).push(entry_t);
    }
    /// MT:popInheritFn(sn)
    pub fn pop_inherit_fn(&mut self, sn: &str) -> Option<MName> {
        let entry = self.m_t.get_mut(sn).expect("MT:popInheritFn: entry");
        let mname_a = entry.mname_a.as_mut().filter(|a| !a.is_empty())?;
        let entry_t = mname_a.pop().unwrap();
        if mname_a.is_empty() {
            entry.mname_a = None;
        }
        Some(MName::new_from_entry("entryT", entry_t))
    }

    /// MT:hideHash()
    pub fn hide_hash(&mut self) {
        for v in self.m_t.values_mut().filter(|v| v.status == "active") {
            v.hash = None;
        }
    }
    /// MT:getHash(sn)
    pub fn get_hash(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).and_then(|e| e.hash.clone())
    }

    /// MT:setHashSum()
    pub fn set_hash_sum(&mut self) {
        dbg::start(&["MT:setHashSum()"]);
        // Lmod runs `lua <cmdDir>/computeHashSum`; rmod runs its own subcommand.
        let Ok(exe) = std::env::current_exe() else {
            lmod_error(&[("msg", "e_Failed_2_Find"), ("name", "computeHashSum")]);
            return;
        };
        let mut cmd_a = vec![exe.to_string_lossy().into_owned(), "computeHashSum".to_string()];
        if dbg::active() {
            cmd_a.push("--indentLevel".into());
            cmd_a.push((dbg::indent_level() + 1).to_string());
            cmd_a.push("-D".into());
        }
        let cmd_start = cmd_a.join(" ");
        for (sn, v) in self.m_t.iter_mut().filter(|(_, v)| v.status == "active") {
            let cmd = [cmd_start.as_str(), "--fullName", &v.full_name, "--userName", &v.user_name, "--sn", sn, &v.fn_].join(" ");
            let (s, _) = crate::tools::capture::capture(&cmd, None);
            let mut s = s;
            s.pop(); // s:sub(1,-2)
            v.hash = Some(s);
            dbg::print(&["cmd: ", &cmd, ", v.hash: \"", v.hash.as_deref().unwrap_or(""), "\"\n"]);
        }
        dbg::fini("MT:setHashSum");
    }

    /// MT:getMTfromFile(tt). Not `&mut self`: it rebuilds the FrameStk and MT.
    pub fn get_mt_from_file(this: &Rc<RefCell<MT>>, tt: &MtFromFileArgs) -> bool {
        dbg::start(&["mt:getMTfromFile(", &tt.fn_, ")"]);
        let collection_name = tt.name.as_str();
        let Ok(s) = std::fs::read(crate::tools::bytes::path(&tt.fn_)) else {
            lmod_error_exit(Some(&i18n("e_Failed_2_Find", &msg_t(&[("name", &tt.fn_)])).unwrap_or_default()));
        };
        let s = crate::tools::bytes::decode(&s);
        if let Some(msg) = &tt.msg {
            let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(&i18n("m_Restore_Coll", &msg_t(&[("msg", msg)])).unwrap_or_default()));
        }

        // Initialize MT with file: fn. Save module name in hash table "t"
        // with Hash Sum as value.
        dbg::print(&["s: ", &s, "\n"]);
        let l_mt = MT::new(Some(&s), Some(&tt.fn_));
        let active_a = l_mt.list("userName", "active").entries();
        let saved_mpath = l_mt.mpath_a.join(":");
        let tracing = cosmic::value("LMOD_TRACING");

        let mut t: BTreeMap<String, String> = BTreeMap::new();
        for e in &active_a {
            let hash = l_mt.get_hash(&e.sn);
            dbg::print(&["sn: ", &e.sn, ", hash: ", hash.as_deref().unwrap_or("nil"), "\n"]);
            if let Some(h) = hash {
                t.insert(e.sn.clone(), h);
            }
        }

        main_control::mcp().purge(true);

        let saved_base_mpath = l_mt.system_base_mpath.clone();
        let cur_base = this.borrow().system_base_mpath.clone();
        dbg::print(&["Saved baseMPATH: ", saved_base_mpath.as_deref().unwrap_or("nil"), "\n"]);
        dbg::print(&["Current BaseMPATH: ", cur_base.as_deref().unwrap_or("nil"), "\n"]);
        if cur_base != saved_base_mpath {
            lmod_warning(&[("msg", "w_MPATH_Coll")]);
            if collection_name != "default" {
                lmod_error_exit(Some(&i18n("e_Failed_default", &LTbl::new()).unwrap_or_default()));
            }
            dbg::fini("MT:getMTfromFile");
            return false;
        }

        // Build a new MT with only the savedBaseMPATH from before. This means
        // resetting s_mt, s_frameStk and defining MODULEPATH in the
        // environment. Then we can rebuild a fresh FrameStk and MT.
        let frame_stk = FrameStk::singleton();
        let s = this.borrow().serialize_tbl(false);
        if dbg::active() {
            let ss = this.borrow().serialize_tbl(true);
            dbg::print(&["mt after purge", &ss, "\n"]);
        }
        for (k, v) in crate::utils::build_mt_env_t(&s) {
            crate::tools::bytes::set_var(k, v);
        }
        MT::reset_singleton();
        remove_env_mt();

        let var_t = frame_stk.borrow().var_t();
        FrameStk::clear(false);
        dbg::print(&["Setting MODULEPATH to: ", &saved_mpath, "\n"]);
        crate::tools::bytes::set_var(MODULE_PATH, &saved_mpath);
        let frame_stk = FrameStk::singleton_with_var_t(var_t);
        let mt = frame_stk.borrow().mt();
        {
            let mut mt = mt.borrow_mut();
            mt.system_base_mpath = saved_base_mpath.clone();
            mt.update_mpath_a_str(Some(&saved_mpath));
        }

        if tracing.as_deref() == Some("yes") {
            let mut e = std::io::stderr();
            let _ = write!(e, "  Using collection:      {}\n", tt.fn_);
            let _ = write!(e, "  Setting MODULEPATH to: {}\n", saved_base_mpath.as_deref().unwrap_or(""));
        }

        let use_cache = cosmic::value("LMOD_CACHED_LOADS").as_deref() != Some("no");
        let module_a = crate::module_a::ModuleA::singleton(use_cache);
        module_a.borrow_mut().update(use_cache);

        // Save the shortTime found from Module Collection file:
        mt.borrow_mut().c_short_time = l_mt.c_short_time;

        // Load all modules: use Mgrload load for all modules
        main_control::mcp_stack_push(main_control::mcp());
        main_control::set_mcp(main_control::build("mgrload", Some("load")));

        // Normally we load the user name which means that defaults will be
        // followed. However some sites/users wish to use the fullname.
        let pin_no = cosmic::value("LMOD_PIN_VERSIONS").as_deref() == Some("no");
        // Remember to transfer the old stackDepth to the new mname object.
        let m_a: Vec<MRef> = active_a
            .iter()
            .map(|e| {
                let mut mname = MName::new("load", if pin_no { &e.user_name } else { &e.full_name }, None, None, None);
                mname.set_depends_on_any_a(e.depends_on_any_a.clone());
                mname.set_depends_on_flag(e.ref_count.is_some_and(|r| r > 0));
                mname.set_ref_count(e.ref_count.map(|r| r - 1));
                mname.set_stack_depth(e.stack_depth);
                Rc::new(RefCell::new(mname))
            })
            .collect();
        dbg::print(&["Running MCP.load(mcp, mA)\n"]);
        main_control::load(&*main_control::mcp(), &m_a);
        main_control::set_mcp(main_control::mcp_stack_pop());
        dbg::print(&["Setting mcp to ", main_control::mcp().name(), "\n"]);

        let frame_stk = FrameStk::singleton();
        let mt = frame_stk.borrow().mt();
        let var_t = frame_stk.borrow().var_t();
        if let Some(v) = var_t.borrow_mut().get_mut(MODULE_PATH) {
            let rc: BTreeMap<String, i64> = l_mt
                .mpath_ref_count_t
                .iter()
                .flatten()
                .filter_map(|(k, v)| match (k, v) {
                    (LKey::Str(k), LVal::Int(i)) => Some((k.clone(), *i)),
                    (LKey::Str(k), LVal::Num(n)) => Some((k.clone(), *n as i64)),
                    _ => None,
                })
                .collect();
            v.set_ref_count_t(&rc);
        }

        // Now check to see that all requested modules got loaded.
        let active_a = mt.borrow().list("userName", "active").entries();
        if active_a.is_empty() {
            lmod_warning(&[("msg", "w_Empty_Coll"), ("collectionName", collection_name)]);
        }
        dbg::print(&["#activeA: ", &active_a.len().to_string(), "\n"]);
        let active_t: std::collections::BTreeSet<&str> = active_a.iter().map(|e| e.sn.as_str()).collect();
        let aa: Vec<String> = t.keys().filter(|sn| !active_t.contains(sn.as_str())).cloned().collect();
        for sn in &aa {
            dbg::print(&["did not find activeT sn: ", sn, "\n"]);
            t.remove(sn); // do not need to check hash for a non-existent module
        }
        if !aa.is_empty() {
            lmod_warning(&[("msg", "w_Mods_Not_Loaded"), ("module_list", &aa.join(" "))]);
        }

        // Check that the hash sums match between collection and current values.
        mt.borrow_mut().set_hash_sum();
        let aa: Vec<String> = t.iter().filter(|(sn, hash)| mt.borrow().get_hash(sn).as_ref() != Some(*hash)).map(|(sn, _)| sn.clone()).collect();
        if !aa.is_empty() {
            let list = aa.join("\", \"");
            if collection_name != "default" {
                lmod_error(&[("msg", "w_Broken_Coll"), ("collectionName", collection_name), ("module_list", &list)]);
            }
            lmod_warning(&[("msg", "w_Broken_Coll"), ("collectionName", collection_name), ("module_list", &list)]);
            return false;
        }

        mt.borrow_mut().hide_hash();

        // Set __LMOD_DEFAULT_MODULES_LOADED__ so that users know that their
        // default collection was safely read in.
        if collection_name == "default" {
            let n = "__LMOD_DEFAULT_MODULES_LOADED__";
            var_t.borrow_mut().insert(n.to_string(), Var::new(n, Some("1"), false, None));
        }
        dbg::fini("MT:getMTfromFile");
        true
    }

    /// MT:extractModulesFiles(): (changed, LOADEDMODULES, _LMFILES_).
    pub fn extract_modules_files(&self) -> (bool, Option<String>, Option<String>) {
        let mut kind = "fullName";
        if cosmic::value("LMOD_PIN_VERSIONS").as_deref() == Some("no") {
            kind = "userName";
            if cosmic::value("LMOD_DOT_HIDDEN_LOAD_ALIAS").as_deref() != Some("yes") {
                kind = "fullName";
            }
        }
        let a = self.list(kind, "active").entries();
        let (mut load_str, mut file_str) = (None, None);
        if !a.is_empty() {
            load_str = Some(a.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(":"));
            file_str = Some(a.iter().map(|e| e.fn_.as_str()).collect::<Vec<_>>().join(":"));
        }
        let old_v = crate::tools::bytes::var("LOADEDMODULES").ok();
        dbg::print(&["RTM: oldV: ", old_v.as_deref().unwrap_or("nil"), ", loadStr: ", load_str.as_deref().unwrap_or("nil"), "\n"]);
        let status = old_v != load_str;
        (status, load_str, file_str)
    }

    /// MT:setMpathRefCountT(refCountT)
    pub fn set_mpath_ref_count_t(&mut self, ref_count_t: LTbl) {
        self.mpath_ref_count_t = Some(ref_count_t);
    }
    /// MT:hideMpathRefCountT()
    pub fn hide_mpath_ref_count_t(&mut self) {
        self.mpath_ref_count_t = None;
    }
    /// MT:resetMPATH2system(): returns systemBaseMPATH.
    pub fn reset_mpath2system(&mut self) -> Option<String> {
        self.mpath_a = path2path_a(self.system_base_mpath.as_deref(), ":", true);
        self.system_base_mpath.clone()
    }

    /// MT:name_w_possible_alias(entry, kind)
    pub fn name_w_possible_alias(&self, entry: &ListEntry, kind: &str) -> String {
        let mut module_name = entry.full_name.clone();
        if kind != "terse" {
            let r = crate::lua::sandbox::with_lua(|lua| -> Option<String> {
                let args = [
                    omnilua::Value::String(lua.create_string(crate::tools::bytes::encode(&module_name)).ok()?),
                    omnilua::Value::String(lua.create_string(crate::tools::bytes::encode(&entry.sn)).ok()?),
                ];
                crate::hook::apply("colorize_fullName", &args).first().and_then(crate::lua::bridge::to_string_opt)
            });
            if let Some(r) = r {
                module_name = r;
            }
        }
        if let Some(orig) = &entry.orig_user_name {
            module_name = if kind == "terse" { format!("{}\n{orig}", entry.full_name) } else { format!("{orig} -> {module_name}") };
        }
        module_name
    }

    /// MT:registerConflicts(mname, mA)
    pub fn register_conflicts(&mut self, mname: &mut MName, m_a: &[MName]) {
        let sn = mname.sn().unwrap_or_default();
        if dbg::active() {
            let s = m_a.iter().map(|m| m.user_name()).collect::<Vec<_>>().join(", ");
            dbg::start(&["MT:registerConflicts(sn:", &sn, ",mA={", &s, "})"]);
        }
        self.conflict_t.entry(sn).or_default().extend(m_a.iter().cloned());
        dbg::fini("MT:registerConflicts");
    }
    /// MT:removeConflicts(mname)
    pub fn remove_conflicts(&mut self, mname: &mut MName) {
        let sn = mname.sn().unwrap_or_default();
        if dbg::active() {
            dbg::start(&["MT:removeConflicts(sn:", &sn, ")"]);
        }
        self.conflict_t.remove(&sn);
        dbg::fini("MT:removeConflicts");
    }

    /// MT:haveDSConflict(mnameIn): sn of the module that conflicts.
    pub fn have_ds_conflict(&mut self, mname_in: &mut MName) -> Option<String> {
        if dbg::active() {
            let sn_in = mname_in.sn().unwrap_or_default();
            dbg::start(&["MT:haveDSConflict(sn:", &sn_in, ")"]);
        }
        let sns: Vec<String> = self.conflict_t.keys().cloned().collect();
        for sn in sns {
            dbg::print(&["upstreamSn: ", &sn, "\n"]);
            for i in 0..self.conflict_t[&sn].len() {
                let user_name = self.conflict_t[&sn][i].user_name();
                dbg::print(&["conflict_mname:userName(): ", &user_name, "\n"]);
                let in_mt = self.lookup_w_user_name(&user_name);
                dbg::print(&["userName_in_MT: ", in_mt.as_deref().unwrap_or("false"), "\n"]);
                if in_mt.is_some() {
                    let conflict_mname = &mut self.conflict_t.get_mut(&sn).unwrap()[i];
                    if conflict_mname.downstream_conflict_ck(mname_in).is_some() {
                        return Some(sn); // Lua returns here without dbg.fini
                    }
                }
            }
        }
        dbg::fini("MT:haveDSConflict");
        None
    }

    /// MT:record_depends_on(sn, mA)
    /// `recs` comes from dep_records(mA): it runs mname:sn(), which reads the MT,
    /// so it must run before the MT is borrowed mutably.
    pub fn record_depends_on(&mut self, sn: &str, recs: Vec<LVal>) {
        dbg::start(&["MT:record_depends_on(mA)"]);
        let entry = self.m_t.get_mut(sn).expect("MT:record_depends_on: entry");
        let dep_t = entry.dep_t.get_or_insert_with(LTbl::new);
        let dep_a = dep_t.entry("depA".into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
        if let LVal::Tbl(dep_a) = dep_a {
            for r in recs {
                dep_a.insert(LKey::Int(tbl_len(dep_a) as i64 + 1), r);
            }
        }
        dbg::fini("MT:record_depends_on");
    }

    /// MT:record_depends_on_any(sn, mA)
    pub fn record_depends_on_any(&mut self, sn: &str, recs: Vec<LVal>) {
        dbg::start(&["MT:record_depends_on_any(sn: \"", sn, "\", mA)"]);
        let my_doa_a = array(recs);
        let entry = self.m_t.get_mut(sn).expect("MT:record_depends_on_any: entry");
        let dep_t = entry.dep_t.get_or_insert_with(LTbl::new);
        let doa_a = dep_t.entry("doaA".into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
        if let LVal::Tbl(doa_a) = doa_a {
            doa_a.insert(LKey::Int(tbl_len(doa_a) as i64 + 1), LVal::Tbl(my_doa_a));
        }
        dbg::fini("MT:record_depends_on_any");
    }

    /// MT:check_deps(sn): reports via MCP:addMissingDepModule.
    pub fn check_deps(&self, sn: &str) {
        dbg::start(&["MT:check_deps(sn: \"", sn, "\","]);
        let entry = self.m_t.get(sn).expect("MT:check_deps: entry");
        let Some(dep_t) = &entry.dep_t else {
            dbg::fini("MT:check_deps");
            return;
        };
        let mcp_g = main_control::MCP();

        // Check regular dependencies
        if let Some(dep_a) = t_tbl(dep_t, "depA") {
            for dep in (1..=tbl_len(dep_a)).filter_map(|i| dep_a[&LKey::Int(i as i64)].as_tbl()) {
                if !self.dep_ck(dep) {
                    main_control::add_missing_dep_module(&*mcp_g, &dep_name_rpt(dep), &entry.full_name);
                }
            }
        }

        // Check depends_on_any dependencies
        if let Some(doa_a) = t_tbl(dep_t, "doaA") {
            for j in 1..=tbl_len(doa_a) {
                let Some(block_a) = doa_a[&LKey::Int(j as i64)].as_tbl() else { continue };
                let sn_match = entry.depends_on_any_a.as_ref().and_then(|a| a.get(j - 1));
                let mut failure = true;
                let mut idx_match = None;
                for i in 1..=tbl_len(block_a) {
                    let Some(dep) = block_a[&LKey::Int(i as i64)].as_tbl() else { continue };
                    if self.dep_ck(dep) {
                        failure = false;
                        break; // There is a match so quit looking.
                    }
                    if sn_match.map(String::as_str) == t_str(dep, "sn").as_deref() {
                        idx_match = Some(i);
                    }
                }
                if failure {
                    let broken = idx_match.and_then(|i| block_a[&LKey::Int(i as i64)].as_tbl()).expect("MT:check_deps: brokenEntryT");
                    main_control::add_missing_dep_module(&*mcp_g, &dep_name_rpt(broken), &entry.full_name);
                }
            }
        }
        dbg::fini("MT:check_deps");
    }

    /// s_fnDepT[depEntryT.version.kind](self, depEntryT)
    fn dep_ck(&self, dep: &LTbl) -> bool {
        let sn = t_str(dep, "sn").unwrap_or_default();
        let version = t_tbl(dep, "version").cloned().unwrap_or_default();
        let Some(entry) = self.m_t.get(&sn) else { return false };
        match t_str(&version, "kind").as_deref() {
            // l_fixedCk
            Some("fixed") => entry.full_name == crate::tools::file_ops::path_join(&[&sn, &t_str(&version, "value").unwrap_or_default()]),
            // l_betweenCk
            Some("between") => {
                let value = t_tbl(&version, "value").cloned().unwrap_or_default();
                let (is, lower_lt) = build_test(value_at(&value, 1));
                let (ie, upper_lt) = build_test(value_at(&value, 2));
                let lower = is.map_or(" ".to_string(), |v| crate::parse_version::parse_version(&v));
                let upper = ie.map_or("~".to_string(), |v| crate::parse_version::parse_version(&v));
                let pv = crate::parse_version::parse_version(&extract_version(&entry.full_name, &sn).unwrap_or_default());
                let lower_ok = if lower_lt { lower < pv } else { lower <= pv };
                let upper_ok = if upper_lt { pv < upper } else { pv <= upper };
                lower_ok && upper_ok
            }
            // l_boolCk
            _ => true,
        }
    }
}

fn value_at(t: &LTbl, i: i64) -> Option<String> {
    t.get(&LKey::Int(i)).and_then(LVal::as_str).map(str::to_string)
}

/// l_build_test(v): (version without <>, strict "<" test).
fn build_test(v: Option<String>) -> (Option<String>, bool) {
    match v {
        Some(v) if v.contains(['<', '>']) => (Some(v.replace(['<', '>'], "")), true),
        v => (v, false),
    }
}

/// s_fnNameT[depEntryT.version.kind](depEntryT)
fn dep_name_rpt(dep: &LTbl) -> String {
    let sn = t_str(dep, "sn").unwrap_or_default();
    let version = t_tbl(dep, "version").cloned().unwrap_or_default();
    match t_str(&version, "kind").as_deref() {
        Some("fixed") => crate::tools::file_ops::path_join(&[&sn, &t_str(&version, "value").unwrap_or_default()]),
        Some("between") => {
            // l_betweenNameRpt
            let value = t_tbl(&version, "value").cloned().unwrap_or_default();
            let (is, ie) = (value_at(&value, 1), value_at(&value, 2));
            let (func_name, range) = if ie.is_none() {
                ("atleast", 1..=1)
            } else if is.is_none() {
                ("atmost", 2..=2)
            } else {
                ("between", 1..=2)
            };
            let vals: Vec<String> = range.map(|i| value_at(&value, i).unwrap_or_default()).collect();
            format!("{func_name}({sn},{})", vals.join(","))
        }
        _ => sn,
    }
}

/// The {sn, version} records of record_depends_on(_any) for mA.
pub fn dep_records(m_a: &mut [MName]) -> Vec<LVal> {
    m_a.iter_mut().filter_map(dep_entry).collect()
}

/// One {sn, version} record of record_depends_on(_any); None if no sn.
fn dep_entry(mname: &mut MName) -> Option<LVal> {
    let sn = mname.sn()?;
    let mut t = LTbl::new();
    put(&mut t, "sn", sn);
    put(&mut t, "version", version_description_to(&mname.get_version_description()));
    Some(LVal::Tbl(t))
}

fn str_map(t: &LTbl) -> BTreeMap<String, String> {
    t.iter()
        .filter_map(|(k, v)| match (k, v) {
            (LKey::Str(k), LVal::Str(v)) => Some((k.clone(), v.clone())),
            _ => None,
        })
        .collect()
}

fn argt(cmd: &str, name: &str, value: Option<&str>) -> ArgT {
    ArgT { cmd_name: cmd.into(), pos: vec![Some(name.into()), value.map(LVal::from)], named: LTbl::new() }
}

/// l_paths_from_actionA(mT)
fn paths_from_action_a(m_t: &BTreeMap<String, MtEntry>) -> std::collections::BTreeSet<String> {
    let mut path_t = std::collections::BTreeSet::new();
    for action in m_t.values().flat_map(|e| e.action_a.iter().flatten()) {
        let path = crate::tools::lua_pattern::match1(action, "prepend_path%(\"MODULEPATH\",\"([^\"]+)\"")
            .or_else(|| crate::tools::lua_pattern::match1(action, "append_path%(\"MODULEPATH\",\"([^\"]+)\""));
        if let Some(p) = path {
            path_t.insert(p);
        }
    }
    path_t
}

/// l_columnList(io.stderr, msg, a)
fn column_list(msg: Option<&str>, mut a: Vec<String>) {
    use crate::tools::column_table::{ColumnTable, ColumnTableArgs, CtTbl};
    let cwidth =
        if rt_test() { crate::my_globals::LMOD_COLUMN_TABLE_WIDTH } else { crate::tools::term_width::term_width() };
    a.sort();
    let t: Vec<String> = a.iter().enumerate().map(|(i, s)| format!("{:3}) {s}", i + 1)).collect();
    let ct = ColumnTable::new(ColumnTableArgs { tbl: CtTbl::D1(t), gap: 3, width: Some(cwidth), color_len: false });
    let mut e = std::io::stderr();
    let _ = e.write_all(&crate::tools::bytes::encode(&msg.unwrap_or("")));
    let _ = write!(e, "{}\n", ct.build_tbl());
}

/// l_buildFamilyPrefix()
fn build_family_prefix() -> Vec<String> {
    if let Some(a) = S_FAMILY_A.with(|f| f.borrow().clone()) {
        return a;
    }
    let mut a = vec!["LMOD_FAMILY_".to_string()];
    let site_name = crate::hook::apply("SiteName", &[]).first().and_then(crate::lua::bridge::to_string_opt);
    if let Some(site_name) = site_name {
        a.push(format!("{site_name}_FAMILY_"));
    }
    S_FAMILY_A.with(|f| *f.borrow_mut() = Some(a.clone()));
    a
}

/// __removeEnvMT(): unset `_ModuleTable_Sz_` and `_ModuleTableNNN_`.
pub fn remove_env_mt() {
    let sz_str = "_ModuleTable_Sz_";
    let nblks: usize = crate::tools::bytes::var(sz_str).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    std::env::remove_var(sz_str);
    for i in 1..=nblks {
        std::env::remove_var(format!("_ModuleTable{i:03}_"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// testdata/mt/lua_out.txt is the output of testdata/mt/gen.lua (real
    /// Lmod MT.lua on Lua 5.1) for testdata/mt/in.lua, run from the repo root:
    /// lua -e 'package.path="src/?.lua;tools/?.lua;tools/?/init.lua;"..package.path' \
    ///     rmod/testdata/mt/gen.lua < rmod/testdata/mt/in.lua
    #[test]
    fn parse_serialize_and_list_match_lua() {
        crate::my_globals::init_cosmic();
        // A restoreFn keeps mpathA from the file (gen.lua sets MODULEPATH to the
        // same value), so the test does not touch the shared env.
        let mt = MT::new(Some(include_str!("../testdata/mt/in.lua")), Some("in.lua"));
        let want = include_str!("../testdata/mt/lua_out.txt");
        let names = |k: &str| mt.list(k, "any").names().join(",");
        let user: Vec<_> = mt.list("userName", "active").entries().into_iter().map(|e| e.name).collect();
        let got = format!(
            "{}=====\n{}\n=====\n{}\n{}\n{} \n",
            mt.serialize_tbl(true),
            mt.serialize_tbl(false),
            names("short"),
            names("both"),
            user.join(" ")
        );
        assert_eq!(got, want);
        assert_eq!(S_LOAD_ORDER.with(|c| c.get()), 3);

        // Round trip of both forms.
        for pretty in [true, false] {
            let s = mt.serialize_tbl(pretty);
            assert_eq!(MT::new(Some(&s), Some("x")).serialize_tbl(true), mt.serialize_tbl(true));
        }
    }

    #[test]
    fn lookups_and_ref_counts() {
        crate::my_globals::init_cosmic();
        let mut mt = MT::new(Some(include_str!("../testdata/mt/in.lua")), None);
        assert_eq!(mt.find_possible_sn("gcc/12.1/x"), (true, "gcc".to_string()));
        assert_eq!(mt.find_possible_sn("zz/1"), (false, "zz/1".to_string()));
        assert_eq!(mt.lookup_w_user_name("gcc").as_deref(), Some("gcc"));
        assert_eq!(mt.lookup_w_user_name("gcc/12.1").as_deref(), Some("gcc"));
        assert_eq!(mt.lookup_w_user_name("gcc/12").as_deref(), Some("gcc"));
        assert!(mt.exists("old", None) && !mt.exists("old", Some("old")));
        assert!(mt.have("old", "inactive") && mt.have("old", "any") && !mt.have("old", "active"));
        assert!(mt.have_property("gcc", "arch", "gpu") && !mt.have_property("gcc", "arch", "cpu"));
        assert_eq!(mt.decr_ref_count("mpi"), Some(1));
        assert_eq!(mt.decr_ref_count("gcc"), None);
        assert_eq!(mt.get_depends_on_any_a("mpi").unwrap(), ["a", "b"]);
        assert_eq!(mt.pop_depends_on_any_ck("mpi").as_deref(), Some("a"));
        assert_eq!(mt.pop_depends_on_any_ck("mpi").as_deref(), Some("b"));
        assert_eq!(mt.pop_depends_on_any_ck("mpi"), None);
        assert_eq!(mt.pop_depends_on_any("mpi").as_deref(), Some("a"));
        mt.add_action_a("mpi", "append_path", "/z");
        assert_eq!(mt.get_action_a("mpi"), ["append_path(\"MODULEPATH\",\"/z\")"]);
        assert_eq!(paths_from_action_a(&mt.m_t).into_iter().collect::<Vec<_>>(), ["/y/mf", "/z"]);
        mt.set_status("old", "active");
        assert_eq!(mt.m_t["old"].load_order, S_LOAD_ORDER.with(|c| c.get()));
        mt.hide_hash();
        assert_eq!(mt.get_hash("gcc"), None);
    }

    #[test]
    fn dep_checks() {
        let mut mt = MT::blank();
        mt.m_t.insert("x".into(), MtEntry { full_name: "x/1.0".into(), ..Default::default() });
        let dep = |kind: &str, value: LVal| {
            let mut v = LTbl::new();
            put(&mut v, "kind", kind);
            put(&mut v, "value", value);
            let mut t = LTbl::new();
            put(&mut t, "sn", "x");
            put(&mut t, "version", v);
            t
        };
        assert!(mt.dep_ck(&dep("bool", true.into())));
        assert!(mt.dep_ck(&dep("fixed", "1.0".into())));
        assert!(!mt.dep_ck(&dep("fixed", "2.0".into())));
        let range = array(["0.5".into(), "2.0".into()]);
        assert_eq!(dep_name_rpt(&dep("between", LVal::Tbl(range))), "between(x,0.5,2.0)");
        let mut atmost = LTbl::new();
        atmost.insert(LKey::Int(2), "2.0".into());
        assert_eq!(dep_name_rpt(&dep("between", LVal::Tbl(atmost))), "atmost(x,2.0)");
        assert_eq!(dep_name_rpt(&dep("fixed", "1.0".into())), "x/1.0");
        assert_eq!(build_test(Some("<2.0".into())), (Some("2.0".into()), true));
    }

    #[test]
    fn v2_is_converted() {
        let s = "_ModuleTable_ = { version = 2, mpathA = {\"/a\"}, family = {}, \
                 mT = { gcc = { FN = \"/a/gcc/1.lua\", fullName = \"gcc/1\", default = 1, \
                 loadOrder = 1, propT = {}, status = \"active\", }, }, }";
        let mt = MT::from_ltbl(&load_mt_string(s).unwrap());
        assert_eq!(mt.mt_version, 3);
        assert_eq!(mt.m_t["gcc"].user_name, "gcc");
        assert_eq!(mt.m_t["gcc"].fn_, "/a/gcc/1.lua");
        assert_eq!(mt.mpath_a, ["/a"]);
        assert!(load_mt_string("_ModuleTable_ = {").is_none());
        assert!(load_mt_string("x = 1").is_none());
    }
}
