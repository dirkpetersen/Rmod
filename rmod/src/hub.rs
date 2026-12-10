//! Port of src/Hub.lua.
//!
//! Hub methods take `&self`: a load runs modulefiles that call back into
//! the Hub (nested `load`), so the mutable module state lives in `Cell`s
//! and callers only ever hold a shared `borrow()` of the singleton.

use crate::cache::{Cache, CacheOpts};
use crate::colorize::colorize;
use crate::frame_stk::FrameStk;
use crate::hook;
use crate::load_module_file::{load_module_file, LoadArgs};
use crate::lua::bridge::{from_lval, ltbl_to_table, table_to_ltbl};
use crate::lua::sandbox::with_lua;
use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::main_control::{self as mc, mcp, set_mcp, MRef, MCP};
use crate::mname::{EntryT, MName};
use crate::module_a::{AvailEntry, DefaultEntry, ModuleA};
use crate::mrc::{ForbiddenT, ModT, MRC};
use crate::mt::{ListEntry, ListResult, MT};
use crate::my_globals::{self as g, LMOD_COLUMN_TABLE_WIDTH};
use crate::options::master_tbl;
use crate::shells::base_shell;
use crate::timer::Timer;
use crate::tools::banner::Banner;
use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
use crate::tools::column_table::{ColumnTable, ColumnTableArgs, CtTbl};
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::{is_dir, is_file, path_join};
use crate::tools::i18n::{i18n, msg_args};
use crate::tools::lua_pattern;
use crate::tools::string_utils::{case_independent, escape};
use crate::tools::term_width::term_width;
use crate::utils;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Write;
use std::rc::Rc;

/// The Hub singleton (Hub.lua `M`).
pub struct Hub {
    /// `__safe`: true when MODULEPATH may be checked (lmod `checkMPATH`).
    pub safe: bool,
    /// Module local `s_same`.
    same: Cell<bool>,
    /// Module local `q_load`.
    q_load: Cell<i32>,
    /// Module local `s_stk` (only its size is used).
    stk: Cell<usize>,
}

thread_local! {
    static S_HUB: RefCell<Option<Rc<RefCell<Hub>>>> = const { RefCell::new(None) };
    static PRT_HDR: Cell<PrtHdr> = const { Cell::new(PrtHdr::Empty) };
}

/// The `_G.prtHdr` function that Help, Show and Whatis set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrtHdr {
    /// Whatis: `function () return "" end`
    Empty,
    /// Help: a banner with `specific_hlp`.
    Help,
    /// Show: border, ModuleFn, border.
    Show,
}

/// `_G.prtHdr = ...`
pub fn set_prt_hdr(p: PrtHdr) {
    PRT_HDR.with(|c| c.set(p));
}

/// `_G.prtHdr()`
fn prt_hdr() -> String {
    match PRT_HDR.with(|c| c.get()) {
        PrtHdr::Empty => String::new(),
        PrtHdr::Help => {
            let middle = i18n("specific_hlp", &msg_args(&[("fullName", g::full_name().map_or(LVal::Bool(false), LVal::Str))]))
                .unwrap_or_default();
            let title = Banner::singleton().borrow().banner_str(&middle);
            format!("\n{title}\n")
        }
        PrtHdr::Show => {
            let border = Banner::singleton().borrow_mut().border(0);
            format!("{border}   {}:\n{border}", g::module_fn().unwrap_or_default())
        }
    }
}

// ---- small helpers shared with cmdfuncs.rs ----

/// A message table `{msg = key, k = v, ...}` for LmodError and friends.
pub(crate) fn msg_t(key: &str, kv: &[(&str, LVal)]) -> LTbl {
    let mut t = msg_args(kv);
    t.insert("msg".into(), key.into());
    t
}
/// `LmodError{msg=key, ...}`
pub(crate) fn lmod_error(key: &str, kv: &[(&str, LVal)]) {
    mcp().error(&msg_t(key, kv));
}
/// `LmodWarning{msg=key, ...}`
pub(crate) fn lmod_warning(key: &str, kv: &[(&str, LVal)]) {
    mcp().warning(&msg_t(key, kv));
}
/// `LmodMessage{msg=key, ...}`
pub(crate) fn lmod_message(key: &str, kv: &[(&str, LVal)]) {
    mcp().message(&msg_t(key, kv));
}
/// Lua string or `false` for nil.
pub(crate) fn sv(s: Option<String>) -> LVal {
    s.map_or(LVal::Bool(false), LVal::Str)
}
/// `string.find(s, pat)` is not nil.
pub(crate) fn lfind(s: &str, pat: &str) -> bool {
    lua_pattern::find(s, pat, 1, false).is_some()
}
/// Names of `mt:list("short"|"sn"|"both", ...)`.
pub(crate) fn names(r: ListResult) -> Vec<String> {
    match r {
        ListResult::Names(a) => a,
        ListResult::Entries(a) => a.into_iter().map(|e| e.sn).collect(),
    }
}
/// Entries of `mt:list("userName"|"fullName"|..., ...)`.
pub(crate) fn entries(r: ListResult) -> Vec<ListEntry> {
    match r {
        ListResult::Entries(a) => a,
        ListResult::Names(_) => Vec::new(),
    }
}
/// `mt:have(sn, status)` where sn may be nil.
fn have(mt: &Rc<RefCell<MT>>, sn: &Option<String>, status: &str) -> bool {
    sn.as_deref().is_some_and(|s| mt.borrow().have(s, status))
}
/// Lua truth of a MainControl load result: `{}` and `true` are true.
pub(crate) fn ok(a: &[bool]) -> bool {
    !a.contains(&false)
}
/// `_G.Shell and _G.Shell:name() or "bash"`
fn shell_name() -> String {
    base_shell::shell_opt().map_or_else(|| "bash".into(), |s| s.name())
}
/// `optionTbl().rt and LMOD_COLUMN_TABLE_WIDTH or TermWidth()`
pub(crate) fn cwidth() -> usize {
    if master_tbl().borrow().rt {
        LMOD_COLUMN_TABLE_WIDTH
    } else {
        term_width()
    }
}
/// `ColumnTable:new{tbl=..., gap=..., width=..., len=length?}:build_tbl()`
pub(crate) fn column_tbl(tbl: CtTbl, gap: usize, width: usize, color_len: bool) -> String {
    ColumnTable::new(ColumnTableArgs { tbl, gap, width: Some(width), color_len }).build_tbl()
}
/// forbiddenT table form (the loadModuleFile/LTbl shape).
pub(crate) fn forbidden_ltbl(f: Option<ForbiddenT>) -> LTbl {
    let mut t = LTbl::new();
    if let Some(f) = f {
        t.insert("forbiddenState".into(), f.forbidden_state.into());
        for (k, v) in [("message", f.message), ("nearlymessage", f.nearlymessage), ("after", f.after)] {
            if let Some(v) = v {
                t.insert(k.into(), v.into());
            }
        }
    }
    t
}
/// String field of an LTbl.
fn ls(t: &LTbl, k: &str) -> Option<String> {
    t.get(&k.into()).and_then(|v| v.as_str()).map(str::to_string)
}
/// Array part of an LTbl as strings.
fn str_a(t: &LTbl) -> Vec<String> {
    (1..=tbl_len(t) as i64).filter_map(|i| t.get(&LKey::Int(i)).map(|v| v.to_lua_string())).collect()
}

/// `hook.apply(name, args...)`: the first result if it is a table.
pub(crate) fn hook_ltbl(name: &str, args: &[LVal]) -> Option<LTbl> {
    with_lua(|lua| {
        let vals: Vec<omnilua::Value> = args.iter().filter_map(|v| from_lval(lua, v).ok()).collect();
        match hook::apply(name, &vals).first() {
            Some(omnilua::Value::Table(t)) => Some(table_to_ltbl(t)),
            _ => None,
        }
    })
}
/// `a = hook.apply("msgHook", kind, a) or a`
pub(crate) fn msg_hook(kind: &str, a: Vec<String>) -> Vec<String> {
    let t = array(a.iter().map(|s| LVal::Str(s.clone())));
    hook_ltbl("msgHook", &[kind.into(), LVal::Tbl(t)]).map_or(a, |r| str_a(&r))
}
/// hook.apply("load"|"unload", {fn=..., modFullName=..., mname=mname})
fn hook_mname(name: &str, mref: &MRef) {
    let fn_ = mref.borrow_mut().fn_();
    let full = mref.borrow_mut().full_name();
    with_lua(|lua| {
        let r = (|| -> omnilua::Result<()> {
            let t = lua.create_table()?;
            if let Some(f) = fn_ {
                t.set("fn", f)?;
            }
            if let Some(f) = full {
                t.set("modFullName", f)?;
            }
            t.set("mname", crate::lua::shims::mname_userdata(lua, mref.clone())?)?;
            hook::apply(name, &[omnilua::Value::Table(t)]);
            Ok(())
        })();
        if let Err(e) = r {
            dbg::print(&["hook ", name, ": ", &e.to_string(), "\n"]);
        }
    });
}

/// `unload_internal(mA)` of modfuncs.lua.
pub fn unload_internal(m_a: &[MRef]) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["unload_internal(mA={", &mc::m_a_list(m_a), "})"]);
    }
    MRC::set_display_mode("all");
    mc::mcp_stack_push(mcp());
    if let Some(u) = mcp().build_unload() {
        set_mcp(u);
    }
    let b = mcp().unload(m_a);
    set_mcp(mc::mcp_stack_pop());
    dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
    dbg::fini("unload_internal");
    b
}

/// `unload_usr_internal(mA, force)` of modfuncs.lua.
pub fn unload_usr_internal(m_a: &[MRef], force: bool) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["unload_usr_internal(mA={", &mc::m_a_list(m_a), "},force=", &force.to_string(), ")"]);
    }
    MRC::set_display_mode("all");
    mc::mcp_stack_push(mcp());
    set_mcp(mc::build("unload", None));
    let b = mc::unload_usr(&*mcp(), m_a, force);
    set_mcp(mc::mcp_stack_pop());
    dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
    dbg::fini("unload_usr_internal");
    b
}

/// `moduleStackTraceBack(msg)` of modfuncs.lua.
pub fn module_stack_trace_back(msg: Option<&str>) -> String {
    let fstk = FrameStk::singleton();
    if fstk.borrow().empty() {
        return String::new();
    }
    let msg = msg.unwrap_or("While processing the following module(s):\n");
    let mut aa: Vec<Vec<String>> = vec![
        vec!["  ".into(), "Module fullname".into(), "Module Filename".into()],
        vec!["  ".into(), "---------------".into(), "---------------".into()],
    ];
    let a = fstk.borrow().trace_back();
    for m in a {
        let mut m = m.borrow_mut();
        aa.push(vec!["  ".into(), m.full_name().unwrap_or_default(), m.fn_().unwrap_or_default()]);
    }
    let bt = BeautifulTbl::new(BeautifulTblArgs { tbl: aa, ..Default::default() });
    format!("{msg}{}", bt.build_tbl())
}

fn new_mref(s_type: &str, name: &str) -> MRef {
    Rc::new(RefCell::new(MName::new(s_type, name, None, None, None)))
}

/// Return true when a modulefile calls inherit().
fn l_has_inherit(fn_: &str) -> bool {
    if fn_.is_empty() || !is_file(fn_) {
        return false;
    }
    match std::fs::read(fn_) {
        Ok(b) => lfind(&String::from_utf8_lossy(&b), "inherit%s*%("),
        Err(_) => false,
    }
}

/// Build terse show output: module path plus inherit chain (-->) lines.
fn l_terse_show_path(mname: &mut MName) -> String {
    let fn_ = mname.fn_().unwrap_or_default();
    if fn_.is_empty() {
        return "\n".into();
    }
    let mut a = vec![fn_.clone()];
    let full_name = mname.full_name().unwrap_or_default();
    let cached_loads = cosmic::value("LMOD_CACHED_LOADS");
    let module_a = ModuleA::singleton(cached_loads.as_deref() != Some("no"));
    let mut current = fn_;
    while l_has_inherit(&current) {
        let Some(fn_i) = module_a.borrow().inherited_search(&full_name, &current) else { break };
        a.push("\n--> ".into());
        a.push(fn_i.clone());
        current = fn_i;
    }
    a.push("\n".into());
    a.concat()
}

/// l_missingFn_action(actionA)
fn l_missing_fn_action(action_a: &[String]) -> bool {
    dbg::start(&["l_missingFn_action(actionA)"]);
    if action_a.is_empty() {
        dbg::fini("l_missingFn_action with empty actionA");
        return true;
    }
    let whole = action_a.join("\n");
    dbg::print(&["whole: ", &whole, "\n"]);
    let r = with_lua(|lua| crate::lua::sandbox::sandbox_run(lua, whole.as_bytes()).map(|_| ()));
    let status = r.is_ok();
    if let Err(e) = r {
        let sn = FrameStk::singleton().borrow().sn();
        lmod_error("e_Missing_Action", &[("name", sv(sn)), ("message", e.to_string().into())]);
    }
    dbg::fini("l_missingFn_action");
    status
}

// ---- avail helpers ----

type SearchA = Vec<String>;

/// l_availEntry: (sn, fullName, fn, provides) when entry is shown.
fn l_avail_entry(
    default_only: bool,
    label: &str,
    search_a: &SearchA,
    default_t: &BTreeMap<String, DefaultEntry>,
    entry: &LTbl,
) -> Option<(String, String, String, Vec<String>)> {
    let mpath_avail = cosmic::value("LMOD_MPATH_AVAIL");
    let fn_ = ls(entry, "fn").unwrap_or_default();
    if default_only && !default_t.contains_key(&fn_) {
        return None;
    }
    let full_name = ls(entry, "fullName").unwrap_or_default();
    let sn = ls(entry, "sn").unwrap_or_default();
    let provide_a = entry.get(&"provides".into()).and_then(|v| v.as_tbl()).map(str_a).unwrap_or_default();
    let mut found = true;
    if !search_a.is_empty() {
        found = search_a.iter().any(|s| {
            lfind(&full_name, s) || lfind(&sn, s) || (mpath_avail.as_deref() != Some("no") && lfind(label, s))
        });
    }
    found.then_some((sn, full_name, fn_, provide_a))
}

fn mark_as_default(entry: &LTbl, default_t: &BTreeMap<String, DefaultEntry>) -> bool {
    let full_name = ls(entry, "fullName").unwrap_or_default();
    let mrc = MRC::singleton();
    if mrc.borrow().is_module_virtual(&full_name) {
        let wv = mrc.borrow().find_wght_for_full_name(Some(&full_name), " ");
        return utils::is_marked(&wv);
    }
    let fn_ = ls(entry, "fn").unwrap_or_default();
    default_t.get(&fn_).is_some_and(|d| d.count > 1)
}

fn l_build_virtual_avail_a(
    mpath: &str,
    label: &str,
    search_a: &SearchA,
    default_only: bool,
    default_t: &BTreeMap<String, DefaultEntry>,
) -> Vec<LTbl> {
    let mut virt_a = Vec::new();
    let virtuals = MRC::singleton().borrow().pairs_for_mrc_virtual_at_mpath(mpath);
    for (virtual_name, _) in virtuals {
        let mut mname = MName::new("load", &virtual_name, None, None, None);
        let Some(fn_) = mname.fn_() else { continue };
        let sn = mname.sn().unwrap_or_else(|| virtual_name.clone());
        let mod_t = ModT {
            full_name: virtual_name.clone(),
            sn: sn.clone(),
            fn_: Some(fn_.clone()),
            mpath: Some(mpath.to_string()),
            ..Default::default()
        };
        let mrc = MRC::singleton();
        let result_t = mrc.borrow().is_visible(&ModT { fn_: None, ..mod_t.clone() });
        if result_t.count {
            let forbidden = mrc.borrow().is_forbidden(&mod_t);
            let mut entry = LTbl::new();
            entry.insert("fullName".into(), virtual_name.clone().into());
            entry.insert("sn".into(), sn.into());
            entry.insert("fn".into(), fn_.into());
            entry.insert("propT".into(), LVal::Tbl(LTbl::new()));
            entry.insert("forbiddenT".into(), LVal::Tbl(forbidden_ltbl(forbidden)));
            if l_avail_entry(default_only, label, search_a, default_t, &entry).is_some() {
                virt_a.push(entry);
            }
        }
    }
    virt_a
}

#[allow(clippy::too_many_arguments)]
fn l_avail_row_from_entry(
    entry: &mut LTbl,
    sn: &str,
    full_name: &str,
    fn_: &str,
    mpath: &str,
    mt: &Rc<RefCell<MT>>,
    default_only: bool,
    default_t: &BTreeMap<String, DefaultEntry>,
    legend_t: &mut BTreeMap<String, String>,
    default: &str,
) -> Vec<String> {
    let mrc = MRC::singleton();
    let entry_full = ls(entry, "fullName").unwrap_or_default();
    let is_virtual = mrc.borrow().is_module_virtual(&entry_full);
    let full_name = if is_virtual { entry_full.clone() } else { full_name.to_string() };
    let mut dflt: Option<String> = None;
    if !default_only && mark_as_default(entry, default_t) {
        dflt = Some(default.to_string());
        legend_t.insert(default.into(), i18n("DefaultM", &LTbl::new()).unwrap_or_default());
    }
    if mt.borrow().have(sn, "active") && mt.borrow().fn_(sn).as_deref() == Some(fn_) {
        let prop = entry.entry("propT".into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
        if let Some(p) = prop.as_tbl_mut() {
            let mut st = LTbl::new();
            st.insert("active".into(), LVal::Int(1));
            p.insert("status".into(), LVal::Tbl(st));
        }
    }
    let result_a = if is_virtual {
        vec![full_name.clone()]
    } else {
        let mod_t = crate::mrc::ModT {
            full_name: full_name.clone(),
            sn: sn.to_string(),
            fn_: Some(fn_.to_string()),
            mpath: Some(mpath.to_string()),
            ..Default::default()
        };
        let prop_t = entry.get(&"propT".into()).and_then(|v| v.as_tbl()).cloned();
        let forb = entry.get(&"forbiddenT".into()).and_then(|v| v.as_tbl()).map(crate::mt::forbidden_t_from);
        let mt_b = mt.borrow();
        let mrc_b = mrc.borrow();
        utils::colorize_prop_a("short", &mt_b, &mod_t, None, &mrc_b, prop_t.as_ref(), legend_t, forb.as_ref())
    };
    let mut c = vec!["  ".to_string()];
    c.extend(result_a);
    let prop_str = c.get(2).cloned().unwrap_or_default();
    let ver_map = mrc.borrow_mut().search_map_t("mod2versionT", mpath, &full_name);
    if let Some(v) = ver_map.and_then(|v| v.as_str().map(str::to_string)) {
        legend_t.insert("Aliases".into(), i18n("aliasMsg", &LTbl::new()).unwrap_or_default());
        dflt = Some(if dflt.as_deref() == Some(default) { format!("{default}:{v}") } else { v });
    }
    let mut d = Vec::new();
    if !prop_str.is_empty() {
        d.push(prop_str);
    }
    if let Some(x) = dflt {
        d.push(x);
    }
    let mut c3 = d.join(",");
    if !c3.is_empty() {
        c3 = format!("({c3})");
    }
    if c.len() > 2 {
        c[2] = c3;
    } else {
        c.push(c3);
    }
    c
}

fn pv_cmp(case_ind: bool) -> impl Fn(&LTbl, &LTbl) -> std::cmp::Ordering {
    move |x, y| {
        let (xp, yp) = (ls(x, "pV").unwrap_or_default(), ls(y, "pV").unwrap_or_default());
        if case_ind {
            let (xl, yl) = (xp.to_lowercase(), yp.to_lowercase());
            if xl == yl {
                xp.cmp(&yp)
            } else {
                xl.cmp(&yl)
            }
        } else {
            xp.cmp(&yp)
        }
    }
}

fn regroup_avail_blocks(avail_style: &str, avail_a: Vec<AvailEntry>) -> Vec<AvailEntry> {
    if avail_style == "system" {
        return avail_a;
    }
    dbg::start(&["regroup_avail_blocks(", avail_style, ", availA)"]);
    let mut label_t: LTbl = avail_a.iter().map(|e| (LKey::from(e.mpath.as_str()), LVal::Str(e.mpath.clone()))).collect();
    // hook "avail" changes labelT in place.
    with_lua(|lua| {
        if let Ok(t) = ltbl_to_table(lua, &label_t) {
            hook::apply("avail", &[omnilua::Value::Table(t.clone())]);
            label_t = table_to_ltbl(&t);
        }
    });
    let mut label2mpath_t: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, e) in avail_a.iter().enumerate() {
        let label = ls(&label_t, &e.mpath).unwrap_or_default();
        label2mpath_t.entry(label).or_default().push(i);
    }
    let mut order_a: Vec<(usize, String)> = label2mpath_t.iter().map(|(l, v)| (v[0], l.clone())).collect();
    order_a.sort_by_key(|x| x.0);
    let case_ind = cosmic::value("LMOD_CASE_INDEPENDENT_SORTING").as_deref() == Some("yes");
    let mut new_a = Vec::new();
    for (_, label) in order_a {
        let mut a: Vec<LTbl> = Vec::new();
        for &idx in &label2mpath_t[&label] {
            a.extend(avail_a[idx].a.iter().cloned());
        }
        a.sort_by(pv_cmp(case_ind));
        new_a.push(AvailEntry { mpath: label, a });
    }
    dbg::fini("regroup_avail_blocks");
    new_a
}

fn l_build_search_a(mpath_a: &[String], arg_a: &[String]) -> SearchA {
    let mrc = MRC::singleton();
    arg_a
        .iter()
        .map(|s| {
            let ss = mrc.borrow().resolve(mpath_a, s);
            if &ss != s {
                escape(&ss)
            } else {
                case_independent(s)
            }
        })
        .collect()
}

/// Count the MODULEPATH directories that exist.
fn num_dirs(mpath_a: &[String]) -> usize {
    mpath_a.iter().filter(|p| is_dir(p)).count()
}

/// Strip a trailing (`"%s+$"`) and decoration (`" *<.*"`) from a terse line.
fn strip_entry(s: &str) -> String {
    lua_pattern::gsub(&lua_pattern::gsub(s, "%s+$", ""), " *<.*", "")
}

impl Hub {
    /// Hub:singleton() with the default `safe = false`.
    pub fn singleton() -> Rc<RefCell<Hub>> {
        Self::singleton_safe(false)
    }

    /// Hub:singleton(safe); `safe` is used only on the first call.
    pub fn singleton_safe(safe: bool) -> Rc<RefCell<Hub>> {
        S_HUB.with(|s| {
            s.borrow_mut()
                .get_or_insert_with(|| {
                    Rc::new(RefCell::new(Hub { safe, same: Cell::new(true), q_load: Cell::new(0), stk: Cell::new(0) }))
                })
                .clone()
        })
    }

    /// Hub:access(...): help, whatis or show for each user module name.
    pub fn access(&self, arg_a: &[String]) {
        dbg::start(&["Hub:access(...)"]);
        let (location, terse, raw) = {
            let o = master_tbl();
            let o = o.borrow();
            (o.location, o.terse, o.raw_display)
        };
        let shell = base_shell::shell();
        let fstk = FrameStk::singleton();
        let shell_nm = shell.name();
        let mut a: Vec<String> = Vec::new();
        MRC::set_display_mode("all");

        let mk = |user_name: &str| -> MRef {
            let mt = fstk.borrow().mt();
            let any = mt.borrow().have(user_name, "any");
            new_mref(if any { "mt" } else { "load" }, user_name)
        };

        if location {
            let m = mk(arg_a.first().map_or("", String::as_str));
            let fn_ = m.borrow_mut().fn_().unwrap_or_default();
            shell.echo(&[&format!("{fn_}\n")]);
            return;
        }
        if terse {
            let m = mk(arg_a.first().map_or("", String::as_str));
            let s = l_terse_show_path(&mut m.borrow_mut());
            shell.echo(&[&s]);
            return;
        }

        for user_name in arg_a {
            let m = mk(user_name);
            let fn_ = m.borrow_mut().fn_();
            g::set_module_fn(fn_.clone());
            g::set_full_name(m.borrow_mut().full_name());
            match fn_.filter(|f| is_file(f)) {
                Some(fn_) => {
                    g::show_results_push(&prt_hdr());
                    if raw {
                        let whole = std::fs::read(&fn_).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                        g::show_results_push(&whole);
                    } else {
                        let mt = fstk.borrow().mt();
                        let m_list = names(mt.borrow().list("both", "active")).join(":");
                        fstk.borrow_mut().push(&m.borrow());
                        let forbidden_t = forbidden_ltbl(m.borrow().forbidden_t());
                        load_module_file(&LoadArgs {
                            file: fn_,
                            help: true,
                            shell: shell_nm.clone(),
                            m_list: Some(m_list),
                            report_err: true,
                            forbidden_t,
                        });
                        fstk.borrow_mut().pop();
                        g::show_results_push("\n");
                    }
                }
                None => a.push(user_name.clone()),
            }
            mc::register_admin_msg(&*mcp(), &[m]);
        }

        shell.echo(&[&g::show_results_a().concat()]);

        if !a.is_empty() {
            let kv = [("quote_comma_list", LVal::Str(a.join("\", \""))), ("module_list", LVal::Str(a.join(" ")))];
            if utils::quiet() {
                lmod_warning("e_Failed_2_Find_w_Access", &kv);
            } else {
                lmod_error("e_Failed_2_Find_w_Access", &kv);
            }
        }
        dbg::fini("Hub:access");
    }

    /// Hub:inheritModule(): load the next modulefile with the same name in MODULEPATH.
    pub fn inherit_module(&self) {
        dbg::start(&["Hub:inheritModule()"]);
        let shell_nm = shell_name();
        let fstk = FrameStk::singleton();
        let (my_fn, my_version, my_user_name, my_full_name, sn) = {
            let f = fstk.borrow();
            (f.fn_(), f.version(), f.user_name(), f.full_name(), f.sn())
        };
        let sn_s = sn.clone().unwrap_or_default();
        dbg::print(&["myFn:  ", my_fn.as_deref().unwrap_or("nil"), "\n"]);
        dbg::print(&["mFull: ", my_full_name.as_deref().unwrap_or("nil"), "\n"]);
        let mode = mcp().mode();

        let mname: Option<MName> = if mode == "unload" {
            let mt = fstk.borrow().mt();
            let r = mt.borrow_mut().pop_inherit_fn(&sn_s);
            r
        } else {
            let t = EntryT {
                sn: sn_s.clone(),
                version: my_version,
                user_name: my_user_name.unwrap_or_default(),
                fn_: my_fn.unwrap_or_default(),
                wv: None,
            };
            Some(MName::new_from_entry("inherit", t))
        };
        let mref = mname.map(|m| Rc::new(RefCell::new(m)));
        let fn_i = mref.as_ref().and_then(|m| m.borrow_mut().fn_());
        dbg::print(&[&mode, " fnI: ", fn_i.as_deref().unwrap_or("nil"), "\n"]);
        match (&mref, fn_i) {
            (Some(m), Some(fn_i)) => {
                let mt = fstk.borrow().mt();
                let m_list = names(mt.borrow().list("both", "active")).join(":");
                fstk.borrow_mut().push(&m.borrow());
                if mode == "show" {
                    g::show_results_push("--> ");
                    g::show_results_push(&fn_i);
                    g::show_results_push("\n\n");
                }
                let forbidden_t = forbidden_ltbl(m.borrow().forbidden_t());
                load_module_file(&LoadArgs {
                    file: fn_i,
                    m_list: Some(m_list),
                    shell: shell_nm,
                    report_err: true,
                    forbidden_t,
                    help: false,
                });
                fstk.borrow_mut().pop();
            }
            _ => lmod_error("e_Failed_2_Inherit", &[("name", sv(my_full_name))]),
        }
        if mode == "show" {
            g::show_results_push("\n");
        }
        if mode == "load" {
            if let Some(m) = &mref {
                let mt = fstk.borrow().mt();
                mt.borrow_mut().push_inherit_fn(&sn_s, &mut m.borrow_mut());
            }
        }
        dbg::fini("Hub:inheritModule");
    }

    /// Hub:mgrload(active): reload a saved collection entry. `active` is an MT entry
    /// (`userName`, `ref_count`, `stackDepth`).
    pub fn mgrload(&self, active: &LTbl) -> bool {
        let user_name = ls(active, "userName").unwrap_or_default();
        dbg::start(&["Hub:mgrload(", &user_name, ")"]);
        mc::mcp_stack_push(mcp());
        set_mcp(mc::build("mgrload", Some("load")));
        dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
        let num = |k: &str| match active.get(&k.into()) {
            Some(LVal::Int(i)) => Some(*i),
            Some(LVal::Num(n)) => Some(*n as i64),
            _ => None,
        };
        let ref_count = num("ref_count").map(|r| r - 1);
        let mname = new_mref("load", &user_name);
        {
            let mut m = mname.borrow_mut();
            m.set_ref_count(ref_count);
            m.set_stack_depth(num("stackDepth").unwrap_or(0));
            m.set_depends_on_flag(ref_count.is_some());
        }
        let a = mc::load(&*mcp(), &[mname]);
        set_mcp(mc::mcp_stack_pop());
        dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
        dbg::fini("Hub:mgrload");
        ok(&a)
    }

    /// Hub:load(mA): load modules. Returns false when a load failed.
    pub fn load(&self, m_a: &[Rc<RefCell<MName>>]) -> bool {
        if dbg::active() {
            dbg::start(&["Hub:load(mA={", &mc::m_a_list(m_a), "})"]);
        }
        let disable_same_name_autoswap = cosmic::value("LMOD_DISABLE_NAME_AUTOSWAP");
        let ds_conflicts = cosmic::value("LMOD_DOWNSTREAM_CONFLICTS");
        let tracing = cosmic::value("LMOD_TRACING").as_deref() == Some("yes");
        let fstk = FrameStk::singleton();
        let shell_nm = shell_name();
        let mut a = true;

        for (i, mref) in m_a.iter().enumerate() {
            let user_name = mref.borrow().user_name();
            let is_depend_module = mref.borrow().get_depends_on_flag();
            let sn = mref.borrow_mut().sn();
            dbg::print(&["Hub:load i: ", &(i + 1).to_string(), ", userName: ", &user_name, "\n"]);

            if sn.is_none() && (i > 0 || fstk.borrow().stack_depth() > 0) {
                dbg::print(&["Pushing ", &user_name, " on moduleQ\n"]);
                mref.borrow_mut().reset();
                mcp().push_module(mref.clone());
                if tracing {
                    utils::tracing_msg(&["Pushing ", &user_name, " on moduleQ"]);
                }
                continue;
            }

            let full_name = mref.borrow_mut().full_name();
            let fn_ = mref.borrow_mut().fn_();

            if tracing {
                let use_cache = !master_tbl().borrow().terse || cosmic::value("LMOD_CACHED_LOADS").as_deref() != Some("no");
                let is_nvv = ModuleA::singleton(use_cache).borrow().is_nvv();
                let tc = g::trace_counter_incr().to_string();
                let rc = g::reload_all_cntr().to_string();
                utils::tracing_msg(&[
                    &format!("({tc})"),
                    &format!("({rc})"),
                    "Loading: ",
                    &user_name,
                    " (fn: ",
                    fn_.as_deref().unwrap_or("nil"),
                    if is_nvv { ", using Find-First" } else { ", using Find-Best" },
                    ")",
                ]);
            }

            let mt = fstk.borrow().mt();
            if have(&mt, &sn, "active") {
                let sn = sn.clone().unwrap_or_default();
                let version = mref.borrow_mut().version();
                let mt_version = mt.borrow().version(&sn);
                if disable_same_name_autoswap.as_deref() == Some("yes") && mt_version != version {
                    let old_full = path_join(&[&sn, mt_version.as_deref().unwrap_or("")]);
                    lmod_error(
                        "e_No_AutoSwap",
                        &[
                            ("oldFullName", old_full.into()),
                            ("sn", sn.clone().into()),
                            ("oldVersion", sv(mt_version)),
                            ("newFullName", sv(full_name.clone())),
                            ("newVersion", sv(version)),
                        ],
                    );
                }
                // Lua: `local mcp = MCP`; the global mcp is not changed.
                mc::mcp_stack_push(mcp());
                unload_internal(&[new_mref("mt", &sn)]);
                mref.borrow_mut().reset();
                MCP().load_usr(&[mref.clone()]);
                mc::mcp_stack_pop();
            } else if fn_.is_none() && !fstk.borrow().empty() {
                let msg = format!(
                    "Executing this command requires loading \"{user_name}\" which failed while processing the following module(s):\n\n"
                );
                let msg = utils::build_msg(term_width(), &[&msg]);
                if utils::have_warnings() {
                    g::stack_trace_back_push(module_stack_trace_back(Some(&msg)));
                }
            } else if let Some(fn_) = &fn_ {
                let sn_s = sn.clone().unwrap_or_default();
                dbg::print(&["Hub:loading: \"", &user_name, "\" from file: \"", fn_, "\"\n"]);
                let m_list = names(mt.borrow().list("both", "active")).join(":");
                fstk.borrow_mut().push(&mref.borrow());
                let mt = fstk.borrow().mt();
                mt.borrow_mut().add(&mut mref.borrow_mut(), "pending", None);
                if ds_conflicts.as_deref() == Some("yes") {
                    let up = mt.borrow_mut().have_ds_conflict(&mut mref.borrow_mut());
                    if let Some(up) = up {
                        let full_up = mt.borrow().full_name(&up);
                        lmod_error("e_Conflict_Downstream", &[("fullNameUpstream", sv(full_up)), ("userName", user_name.clone().into())]);
                    }
                }
                let forbidden_t = forbidden_ltbl(mref.borrow().forbidden_t());
                let status = load_module_file(&LoadArgs {
                    file: fn_.clone(),
                    shell: shell_nm.clone(),
                    m_list: Some(m_list),
                    report_err: true,
                    forbidden_t,
                    help: false,
                });
                let mt = fstk.borrow().mt();
                // A modulefile can load the same named module over the current one
                // (abc/2.0 loads abc/.cpu/2.0); then the filename does not match.
                let same_fn = mt.borrow().fn_(&sn_s).as_deref() == Some(fn_.as_str());
                if same_fn && status {
                    mt.borrow_mut().set_status(&sn_s, "active");
                    hook_mname("load", mref);
                    dbg::print(&["Marking ", full_name.as_deref().unwrap_or(""), " as active and loaded\n"]);
                }
                fstk.borrow_mut().pop();
            }

            let mt = fstk.borrow().mt();
            if !have(&mt, &sn, "active") && !is_depend_module {
                let sn_match = sn.clone().or_else(|| mt.borrow().lookup_w_user_name(&user_name));
                let show = mref.borrow_mut().show();
                mc::add_missing_module(&*mcp(), &user_name, sn_match.as_deref(), &show);
                a = false;
            }

            if mc::process_family_stack(full_name.as_deref().unwrap_or("")) {
                let mut b: Vec<(Vec<MRef>, Vec<MRef>)> = Vec::new();
                while !mc::family_stack_empty() {
                    let (old, new) = mc::family_stack_pop();
                    let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
                    lmod_message(
                        "m_Family_Swap",
                        &[("oldFullName", sv(old.full_name.clone())), ("newFullName", sv(new.full_name.clone()))],
                    );
                    let um_a = vec![new_mref("mt", &old.sn), new_mref("mt", &new.sn)];
                    let lm_a = vec![new_mref("load", new.user_name.as_deref().unwrap_or(""))];
                    b.push((um_a, lm_a));
                }
                for (um_a, lm_a) in b {
                    self.stk.set(self.stk.get() + 1);
                    unload_usr_internal(&um_a, true);
                    mcp().load(&lm_a);
                    self.stk.set(self.stk.get() - 1);
                }
            }
        }

        let mt = fstk.borrow().mt();
        let change = mt.borrow().change_mpath();
        if self.safe_to_update() && change && fstk.borrow().empty() && self.stk.get() == 0 {
            mt.borrow_mut().reset_mpath_change_flag();
            dbg::print(&["Hub:load calling reloadAll()\n"]);
            if !self.reload_all(false) {
                self.same.set(false);
                dbg::print(&["setting s_same: false\n"]);
            }
        }

        let mut clear = false;
        if !self.same.get() {
            while !mcp().is_empty() {
                let mname = mcp().pop_module();
                self.q_load.set(self.q_load.get() + 1);
                if self.q_load.get() > 10 {
                    break;
                }
                if !self.load(&[mname]) {
                    clear = true;
                }
            }
        }
        if clear {
            self.same.set(true);
        }
        dbg::fini("Hub:load");
        a
    }

    /// Hub:unload(mA): unload modules. One status per module: true when it
    /// was unloaded (Lua returns an array of true/false).
    pub fn unload(&self, m_a: &[Rc<RefCell<MName>>]) -> Vec<bool> {
        if dbg::active() {
            dbg::start(&["Hub:unload(mA={", &mc::m_a_list(m_a), "})"]);
        }
        let tracing = cosmic::value("LMOD_TRACING").as_deref() == Some("yes");
        let fstk = FrameStk::singleton();
        let shell_nm = shell_name();
        let mut a = Vec::new();

        for mref in m_a {
            let mt = fstk.borrow().mt();
            let user_name = mref.borrow().user_name();
            let sn = mref.borrow_mut().sn();
            let fn_ = mref.borrow_mut().fn_();
            let status = sn.as_deref().and_then(|s| mt.borrow().status(s));
            if tracing {
                let tc = g::trace_counter_incr().to_string();
                let rc = g::reload_all_cntr().to_string();
                utils::tracing_msg(&[
                    &format!("({tc})"),
                    &format!("({rc})"),
                    "Unloading: ",
                    &user_name,
                    " (status: ",
                    status.as_deref().unwrap_or(""),
                    ") (fn: ",
                    fn_.as_deref().unwrap_or("nil"),
                    ")",
                ]);
            }
            let sn_match = sn.clone().or_else(|| mt.borrow().lookup_w_user_name(&user_name));
            let show = mref.borrow_mut().show();
            mc::remove_missing_module(&*mcp(), &user_name, sn_match.as_deref(), &show);

            if have(&mt, &sn, "inactive") {
                mt.borrow_mut().remove(sn.as_deref().unwrap_or(""));
                a.push(true);
            } else if have(&mt, &sn, "active") {
                let sn = sn.clone().unwrap_or_default();
                let fn_s = fn_.clone().unwrap_or_default();
                fstk.borrow_mut().push(&mref.borrow());
                let mt = fstk.borrow().mt();
                if mt.borrow().have_property(&sn, "lmod", "sticky") {
                    mt.borrow_mut().add_sticky_a(&sn);
                }
                mt.borrow_mut().set_status(&sn, "pending");
                let status = if !is_file(&fn_s) {
                    let action_a = mt.borrow().get_action_a(&sn);
                    l_missing_fn_action(&action_a)
                } else {
                    let m_list = names(mt.borrow().list("both", "active")).join(":");
                    load_module_file(&LoadArgs {
                        file: fn_s,
                        m_list: Some(m_list),
                        shell: shell_nm.clone(),
                        report_err: false,
                        forbidden_t: LTbl::new(),
                        help: false,
                    })
                };
                if status {
                    let mt = fstk.borrow().mt();
                    mt.borrow_mut().remove(&sn);
                    hook_mname("unload", mref);
                }
                fstk.borrow_mut().pop();
                a.push(status);
            } else {
                if fstk.borrow().stack_depth() == 0 && !mc::purge_flg() {
                    lmod_message("m_Unload_unknown", &[("modName", user_name.into())]);
                }
                a.push(false);
            }
        }

        let mt = fstk.borrow().mt();
        let change = mt.borrow().change_mpath();
        if self.safe_to_update() && change && fstk.borrow().empty() && self.stk.get() == 0 {
            mt.borrow_mut().reset_mpath_change_flag();
            self.reload_all(false);
        }
        dbg::fini("Hub:unload");
        a
    }

    /// Hub:reloadAll(force_update): reload after a MODULEPATH change.
    /// Returns true when nothing changed (`same`).
    pub fn reload_all(&self, force_update: bool) -> bool {
        g::set_reload_all_cntr(g::reload_all_cntr() + 1);
        dbg::start(&["Hub:reloadAll(count: ", &g::reload_all_cntr().to_string(), ")"]);
        let fstk = FrameStk::singleton();
        let mut mt = fstk.borrow().mt();
        mc::mcp_stack_push(mcp());
        set_mcp(MCP());

        let mut same = true;
        let a = entries(mt.borrow().list("userName", "any"));
        let mut m_a: Vec<MRef> = Vec::new();
        if cosmic::value("LMOD_TRACING").as_deref() == Some("yes") {
            let name_a: Vec<String> = a.iter().map(|v| v.user_name.clone()).collect();
            utils::tracing_msg(&["reloadAll(", &g::reload_all_cntr().to_string(), ")(", &name_a.join(", "), ")"]);
        }

        let mk = |s_type: &str, name: &str, flag: bool| -> MRef {
            let m = new_mref(s_type, name);
            m.borrow_mut().set_depends_on_flag(flag);
            m
        };

        for v in &a {
            mt = fstk.borrow().mt();
            let sn = v.sn.clone();
            let flag = v.ref_count.is_some();
            let mname_old = mk("mt", &v.user_name, flag);
            if mname_old.borrow_mut().sn().is_none() {
                continue;
            }
            m_a.push(mname_old.clone());

            if mt.borrow().have(&sn, "active") {
                let mt_uname = mt.borrow().user_name(&sn).unwrap_or_default();
                let mname = mk("load", &mt_uname, flag);
                let fn_new = mname.borrow_mut().fn_();
                let fn_old = mt.borrow().fn_(&sn);
                if fn_new != fn_old || force_update {
                    dbg::print(&["Hub:reloadAll: Unloading module: \"", &sn, "\"\n"]);
                    unload_internal(&[mname_old]);
                    // `mt` is the frame's old MT: it still knows sn (like Lua).
                    let mt_uname = mt.borrow().user_name(&sn).unwrap_or_default();
                    let mname = mk("load", &mt_uname, flag);
                    if mname.borrow_mut().valid().is_some() {
                        let status = ok(&mcp().load(&[mname]));
                        mt = fstk.borrow().mt();
                        if status && fn_old != mt.borrow().fn_(&sn) {
                            same = false;
                        }
                    }
                }
            } else {
                let fn_old = mt.borrow().fn_(&sn);
                let status = ok(&mcp().load(&[mk("load", &v.name, flag)]));
                mt = fstk.borrow().mt();
                if status && fn_old != mt.borrow().fn_(&sn) {
                    dbg::print(&["Hub:reloadAll module: ", &v.name, " marked as reloaded\n"]);
                }
                if status {
                    same = false;
                }
            }
        }

        mt = fstk.borrow().mt();
        for (i, m) in m_a.iter().enumerate() {
            let sn = m.borrow_mut().sn().unwrap_or_default();
            if !mt.borrow().have(&sn, "active") {
                mt.borrow_mut().add(&mut m.borrow_mut(), "inactive", Some(-(i as i64 + 1)));
            }
        }

        set_mcp(mc::mcp_stack_pop());
        dbg::fini("Hub:reloadAll");
        g::set_reload_all_cntr(g::reload_all_cntr() - 1);
        same
    }

    /// Hub.refresh(): re-run all active modulefiles in refresh mode.
    pub fn refresh(&self) {
        dbg::start(&["Hub:refresh()"]);
        let fstk = FrameStk::singleton();
        let mt = fstk.borrow().mt();
        let shell_nm = shell_name();
        mc::mcp_stack_push(mcp());
        set_mcp(mc::build("refresh", Some("load")));

        let active_a = names(mt.borrow().list("short", "active"));
        let m_list = names(mt.borrow().list("both", "active")).join(":");
        for sn in &active_a {
            let fn_ = mt.borrow().fn_(sn).unwrap_or_default();
            let user_name = mt.borrow().user_name(sn).unwrap_or_default();
            if is_file(&fn_) {
                fstk.borrow_mut().push(&MName::new("mt", &user_name, None, None, None));
                load_module_file(&LoadArgs {
                    file: fn_,
                    shell: shell_nm.clone(),
                    m_list: Some(m_list.clone()),
                    report_err: true,
                    forbidden_t: LTbl::new(),
                    help: false,
                });
                fstk.borrow_mut().pop();
            }
        }
        set_mcp(mc::mcp_stack_pop());
        dbg::fini("Hub:refresh");
    }

    /// Hub.dependencyCk(): run mt:check_deps for every active module.
    pub fn dependency_ck(&self) {
        dbg::start(&["Hub:dependencyCk()"]);
        let mt = FrameStk::singleton().borrow().mt();
        let active_a = names(mt.borrow().list("short", "active"));
        for sn in &active_a {
            let t1 = utils::epoch();
            mt.borrow().check_deps(sn);
            Timer::singleton().borrow_mut().delta_t("check_deps", utils::epoch() - t1);
        }
        dbg::fini("Hub:dependencyCk");
    }

    /// Hub:reload_sticky(force): reload sticky modules after purge/unload.
    pub fn reload_sticky(&self, force: bool) {
        let cw = cwidth();
        dbg::start(&["Hub:reload_sticky(", &force.to_string(), ")"]);
        if master_tbl().borrow().force || force {
            dbg::fini("Hub:reload_sticky");
            return;
        }
        let fstk = FrameStk::singleton();
        let mut mt = fstk.borrow().mt();
        let mut unstuck_a: Vec<Vec<String>> = Vec::new();
        let sticky_a = mt.borrow().get_sticky_a().to_vec();
        let mut reload = false;
        mc::mcp_stack_push(mcp());
        set_mcp(MCP());
        for entry in sticky_a.iter().rev() {
            let mname = new_mref("load", &entry.user_name);
            let fn_ = mname.borrow_mut().fn_();
            if fn_.as_deref() == Some(entry.fn_.as_str()) {
                mcp().load(&[mname.clone()]);
            }
            let sn = mname.borrow_mut().sn();
            mt = fstk.borrow().mt();
            if !have(&mt, &sn, "active") {
                let j = unstuck_a.len() + 1;
                unstuck_a.push(vec![format!("{j:3})"), mname.borrow().user_name()]);
            } else {
                reload = true;
            }
        }
        set_mcp(mc::mcp_stack_pop());

        if reload && !utils::quiet() {
            lmod_message("m_Sticky_Mods", &[]);
            let b = entries(mt.borrow().list("fullName", "active"));
            let a: Vec<Vec<String>> =
                b.iter().enumerate().map(|(i, e)| vec![format!("  {})", i + 1), e.full_name.clone()]).collect();
            let s = column_tbl(CtTbl::D2(a), 0, cw, false);
            let _ = write!(std::io::stderr(), "{s}\n");
        }
        if !unstuck_a.is_empty() && !utils::quiet() {
            lmod_message("m_Sticky_Unstuck", &[]);
            let s = column_tbl(CtTbl::D2(unstuck_a), 0, cw, false);
            let _ = write!(std::io::stderr(), "{s}\n");
        }
        dbg::fini("Hub:reload_sticky");
    }

    /// Hub.safeToUpdate(): returns the `safe` flag.
    pub fn safe_to_update(&self) -> bool {
        self.safe
    }

    /// Hub:overview(argA): output pieces (joined with "") for `module overview`.
    pub fn overview(&self, arg_a: &[String]) -> Vec<String> {
        dbg::start(&["Hub:overview(", &arg_a.join(", "), ")"]);
        let (avail_style, terse, regexp) = {
            let o = master_tbl();
            let o = o.borrow();
            (o.avail_style.clone(), o.terse, o.regexp)
        };
        let mt = FrameStk::singleton().borrow().mt();
        let mpath_a = mt.borrow().module_path_a().to_vec();
        MRC::set_display_mode("avail");

        if num_dirs(&mpath_a) < 1 {
            if !terse {
                lmod_error("e_Avail_No_MPATH", &[("name", "overview".into())]);
            }
            dbg::fini("Hub:overview");
            return Vec::new();
        }

        let module_a = ModuleA::singleton(false);
        let avail_a = module_a.borrow().build_avail_a();
        let cw = cwidth();
        let default_t = module_a.borrow_mut().default_t().clone();
        let mut search_a: SearchA = arg_a.to_vec();
        if !regexp && !arg_a.is_empty() {
            search_a = l_build_search_a(&mpath_a, arg_a);
        }
        let avail_a = regroup_avail_blocks(&avail_style, avail_a);
        let mut aa = Vec::new();
        self.terse_avail(&mpath_a, &avail_a, &search_a, true, false, &default_t, false, &mut aa);

        let mut label = String::new();
        let mut a: Vec<String> = Vec::new();
        let mut b: Vec<Vec<String>> = Vec::new();
        let mut sn: Option<String> = None;
        let mut sn_slash: Option<String> = None;
        let mut count = 0;

        let print_block = |a: &mut Vec<String>, b: &mut Vec<Vec<String>>, label: &str| {
            let tbl = std::mem::take(b);
            a.push("\n".into());
            a.push(Banner::singleton().borrow().banner_str(label));
            a.push("\n".into());
            a.push(column_tbl(CtTbl::D2(tbl), 1, cw, true));
            a.push("\n".into());
        };
        // register_sn_count_in_b(entry)
        let register = |b: &mut Vec<Vec<String>>,
                        sn: &mut Option<String>,
                        sn_slash: &mut Option<String>,
                        count: &mut i64,
                        entry: Option<&str>| {
            if let Some(s) = sn.as_ref() {
                if *count > 0 {
                    b.push(vec![s.clone(), format!("({count})  ")]);
                }
            }
            match entry {
                Some(e) => {
                    *sn_slash = Some(escape(e));
                    *sn = Some(e[..e.len() - 1].to_string());
                    *count = 0;
                }
                None => {
                    *sn = None;
                    *sn_slash = None;
                }
            }
        };

        for line in &aa {
            let entry = strip_entry(line);
            if lfind(&entry, "%(@") {
                continue;
            }
            if entry.ends_with(':') {
                register(&mut b, &mut sn, &mut sn_slash, &mut count, None);
                if !b.is_empty() {
                    print_block(&mut a, &mut b, &label);
                }
                label = entry[..entry.len() - 1].to_string();
                continue;
            }
            if entry.ends_with('/') {
                register(&mut b, &mut sn, &mut sn_slash, &mut count, Some(&entry));
                continue;
            }
            if sn_slash.as_deref().is_some_and(|p| lfind(&entry, p)) {
                count += 1;
                continue;
            }
            register(&mut b, &mut sn, &mut sn_slash, &mut count, None);
            b.push(vec![entry, "(1)  ".into()]);
        }
        register(&mut b, &mut sn, &mut sn_slash, &mut count, None);
        if !b.is_empty() {
            print_block(&mut a, &mut b, &label);
        }
        let a = msg_hook("overview", a);
        dbg::fini("Hub:overview");
        a
    }

    /// Hub:buildExtA(searchA, mpathA, providedByT, extA)
    pub fn build_ext_a(&self, search_a: &[String], mpath_a: &[String], provided_by_t: &LTbl, ext_a: &mut Vec<Vec<String>>) {
        dbg::start(&["Hub:buildExtA()"]);
        let visible = |vv: &LVal| -> bool {
            let Some(t) = vv.as_tbl() else { return false };
            let mpath = ls(t, "mpath").unwrap_or_default();
            let hidden = t.get(&"hidden".into()).is_some_and(|h| h.truthy());
            mpath_a.contains(&mpath) && !hidden
        };
        for (k, v) in provided_by_t {
            let LKey::Str(k) = k else { continue };
            let Some(v) = v.as_tbl() else { continue };
            let any_in = |kk_ok: &dyn Fn(&str) -> bool| {
                v.iter().any(|(kk, vv)| {
                    let kk = match kk {
                        LKey::Str(s) => s.clone(),
                        _ => return false,
                    };
                    kk_ok(&kk) && vv.as_tbl().is_some_and(|vv| vv.values().any(&visible))
                })
            };
            let found = if !search_a.is_empty() {
                search_a.iter().any(|s| any_in(&|kk: &str| lfind(kk, s)))
            } else {
                any_in(&|_| true)
            };
            if found {
                ext_a.push(vec![format!("    {}", colorize(Some("blue"), k)), "(E)".into()]);
            }
        }
        dbg::fini("Hub:buildExtA()");
    }

    /// Hub:terse_avail(...): terse lines appended to `a`.
    #[allow(clippy::too_many_arguments)]
    pub fn terse_avail(
        &self,
        mpath_a: &[String],
        avail_a: &[AvailEntry],
        search_a: &[String],
        show_sn: bool,
        default_only: bool,
        default_t: &BTreeMap<String, DefaultEntry>,
        show_module_ext: bool,
        a: &mut Vec<String>,
    ) {
        dbg::start(&["Hub:terse_avail()"]);
        let mrc = MRC::singleton();
        let aliases = mrc.borrow().pairs_for_mrc_aliases(mpath_a);
        for (k, v) in aliases {
            if mrc.borrow().is_module_virtual(&k) {
                continue;
            }
            let full_name = mrc.borrow().resolve(mpath_a, v.as_deref().unwrap_or(""));
            if !search_a.is_empty() {
                for s in search_a {
                    if lfind(&full_name, s) || lfind(&k, s) {
                        a.push(format!("{k}(@{full_name})\n"));
                    }
                }
            } else {
                a.push(format!("{k}(@{full_name})\n"));
            }
        }

        let search_v = search_a.to_vec();
        for av in avail_a {
            let mpath = &av.mpath;
            let label = mpath.as_str();
            let virt_a = l_build_virtual_avail_a(mpath, label, &search_v, default_only, default_t);
            let mut aa: Vec<String> = Vec::new();
            let mut prt_sn_t: std::collections::BTreeSet<String> = Default::default();
            for entry in av.a.iter().chain(virt_a.iter()) {
                let Some((sn, full_name, _fn, provide_a)) = l_avail_entry(default_only, label, &search_v, default_t, entry)
                else {
                    continue;
                };
                let disp_name = ls(entry, "fullName").unwrap_or_default();
                if !prt_sn_t.contains(&sn) && sn != disp_name && show_sn {
                    prt_sn_t.insert(sn.clone());
                    aa.push(format!("{sn}/\n"));
                }
                let is_virtual = mrc.borrow().is_module_virtual(&disp_name);
                if !is_virtual {
                    let alias_a = mrc.borrow_mut().search_map_t("full2aliasesT", mpath, &full_name);
                    if let Some(alias_a) = alias_a.as_ref().and_then(|v| v.as_tbl()) {
                        for alias in str_a(alias_a) {
                            let alias_full = mrc.borrow().resolve(mpath_a, &alias);
                            aa.push(format!("{alias}(@{alias_full})\n"));
                        }
                    }
                }
                let kind = if is_virtual {
                    Some("normal".to_string())
                } else {
                    entry.get(&"moduleKindT".into()).and_then(|v| v.as_tbl()).and_then(|t| ls(t, "kind"))
                };
                let forb = entry.get(&"forbiddenT".into()).and_then(|v| v.as_tbl()).and_then(|t| ls(t, "forbiddenState"));
                aa.push(format!("{}\n", utils::decorate_module(&disp_name, kind.as_deref(), forb.as_deref())));
                if show_module_ext {
                    for p in &provide_a {
                        aa.push(format!("#    {p}\n"));
                    }
                }
            }
            if !aa.is_empty() {
                a.push(format!("{label}:\n"));
                a.extend(aa);
            }
        }
        dbg::fini("Hub:terse_avail");
    }

    /// Hub:avail(argA): output pieces (joined with "") for `module avail`.
    pub fn avail(&self, arg_a: &[String]) -> Vec<String> {
        dbg::start(&["Hub:avail(", &arg_a.join(", "), ")"]);
        let mut a: Vec<String> = Vec::new();
        let o = master_tbl().borrow().clone();
        let mt = FrameStk::singleton().borrow().mt();
        let mpath_a = mt.borrow().module_path_a().to_vec();
        MRC::set_display_mode("avail");

        if num_dirs(&mpath_a) < 1 {
            if !o.terse {
                lmod_error("e_Avail_No_MPATH", &[("name", "avail".into())]);
            }
            dbg::fini("Hub:avail");
            return a;
        }

        let extensions = cosmic::value("LMOD_AVAIL_EXTENSIONS").as_deref() == Some("yes");
        let use_cache = !o.terse || cosmic::value("LMOD_CACHED_LOADS").as_deref() != Some("no");
        let module_a = ModuleA::singleton(use_cache);
        let is_nvv = module_a.borrow().is_nvv();
        let avail_a = module_a.borrow().build_avail_a();
        let twidth = term_width();
        let cw = cwidth();
        let default_t = module_a.borrow_mut().default_t().clone();
        let default_only = o.default_only;
        let show_sn = !default_only && arg_a.is_empty();

        let mut search_a: SearchA = arg_a.to_vec();
        if !o.regexp && !arg_a.is_empty() {
            search_a = l_build_search_a(&mpath_a, arg_a);
        }

        if o.terse || o.terse_show_extensions {
            self.terse_avail(&mpath_a, &avail_a, &search_a, show_sn, default_only, &default_t, o.terse_show_extensions, &mut a);
            dbg::fini("Hub:avail");
            return a;
        }

        let avail_a = regroup_avail_blocks(&o.avail_style, avail_a);
        let banner = Banner::singleton();
        let mut legend_t: BTreeMap<String, String> = BTreeMap::new();
        let default = "D";
        let na = "N/A";
        let pna = format!("({na})");

        let mrc = MRC::singleton();
        let mut b: Vec<Vec<String>> = Vec::new();
        let aliases = mrc.borrow().pairs_for_mrc_aliases(&mpath_a);
        for (k, v) in aliases {
            if mrc.borrow().is_module_virtual(&k) {
                continue;
            }
            let matched = search_a.is_empty() || {
                let full_name = mrc.borrow().resolve(&mpath_a, v.as_deref().unwrap_or(""));
                search_a.iter().any(|s| lfind(&full_name, s) || lfind(&k, s))
            };
            if matched {
                let full_name = MName::new("load", &k, None, None, None).full_name().unwrap_or_else(|| pna.clone());
                if full_name == pna {
                    legend_t.insert(na.into(), i18n("m_Global_Alias_na", &LTbl::new()).unwrap_or_default());
                }
                b.push(vec![format!("   {k}"), "->".into(), full_name]);
            }
        }
        if !b.is_empty() {
            a.push("\n".into());
            a.push(banner.borrow().banner_str("Global Aliases"));
            a.push("\n".into());
            a.push(column_tbl(CtTbl::D2(b.clone()), 1, cw, true));
            a.push("\n".into());
        }
        // Issue #818: global aliases count as found modules.
        let mut num_found = b.len();

        for av in avail_a {
            let mpath = av.mpath.clone();
            let label = mpath.clone();
            let virt_a = l_build_virtual_avail_a(&mpath, &label, &search_a, default_only, &default_t);
            if av.a.is_empty() && virt_a.is_empty() {
                continue;
            }
            let mut b: Vec<Vec<String>> = Vec::new();
            for mut entry in av.a.into_iter().chain(virt_a) {
                if let Some((sn, full_name, fn_, _)) = l_avail_entry(default_only, &label, &search_a, &default_t, &entry) {
                    b.push(l_avail_row_from_entry(
                        &mut entry, &sn, &full_name, &fn_, &mpath, &mt, default_only, &default_t, &mut legend_t, default,
                    ));
                }
            }
            num_found += b.len();
            if !b.is_empty() {
                a.push("\n".into());
                a.push(banner.borrow().banner_str(&label));
                a.push("\n".into());
                a.push(column_tbl(CtTbl::D2(b), 1, cw, true));
                a.push("\n".into());
            }
        }

        let cache = Cache::singleton(CacheOpts { build_cache: true, ..Default::default() });
        let tbls = Cache::build(&cache, false);
        if let Some(tbls) = tbls.filter(|_| extensions) {
            let provided_by_t = tbls.provided_by_t.borrow().clone();
            if !provided_by_t.is_empty() {
                let mut ext_a = Vec::new();
                self.build_ext_a(&search_a, &mpath_a, &provided_by_t, &mut ext_a);
                if !ext_a.is_empty() {
                    legend_t.insert("E".into(), i18n("Extension", &LTbl::new()).unwrap_or_default());
                    num_found += ext_a.len();
                    a.push("\n".into());
                    a.push(banner.borrow().banner_str(&i18n("m_Extensions_head", &LTbl::new()).unwrap_or_default()));
                    a.push("\n".into());
                    a.push(column_tbl(CtTbl::D2(ext_a), 1, cw, true));
                    a.push("\n".into());
                    a.push(i18n("m_Extensions_tail", &LTbl::new()).unwrap_or_default());
                }
            }
        }

        if num_found == 0 {
            a.push(colorize(Some("red"), &i18n("noModules", &LTbl::new()).unwrap_or_default()));
        }
        if !legend_t.is_empty() {
            a.push(i18n("m_Where", &LTbl::new()).unwrap_or_default());
            let b: Vec<Vec<String>> = legend_t.iter().map(|(k, v)| vec![format!("   {k}:"), v.clone()]).collect();
            let bt = BeautifulTbl::new(BeautifulTblArgs { tbl: b, column: twidth - 1, color_len: true, ..Default::default() });
            a.push(bt.build_tbl());
            a.push("\n".into());
        }
        if !utils::quiet() {
            if is_nvv {
                a.push("\n".into());
                a.push(i18n("m_IsNVV", &LTbl::new()).unwrap_or_default());
            }
            a = msg_hook("avail", a);
        }
        dbg::fini("Hub:avail");
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_terse_entry() {
        assert_eq!(strip_entry("gcc/9.1 <H>\n"), "gcc/9.1");
        assert_eq!(strip_entry("/opt/mf:\n"), "/opt/mf:");
    }

    #[test]
    fn forbidden_table() {
        let t = forbidden_ltbl(Some(ForbiddenT { forbidden_state: "nearly".into(), after: Some("x".into()), ..Default::default() }));
        assert_eq!(ls(&t, "forbiddenState").as_deref(), Some("nearly"));
        assert_eq!(ls(&t, "after").as_deref(), Some("x"));
        assert!(forbidden_ltbl(None).is_empty());
    }

    #[test]
    fn pv_sorting() {
        let e = |s: &str| {
            let mut t = LTbl::new();
            t.insert("pV".into(), s.into());
            t
        };
        let mut v = vec![e("b"), e("B"), e("a")];
        v.sort_by(pv_cmp(true));
        assert_eq!(v.iter().map(|t| ls(t, "pV").unwrap()).collect::<Vec<_>>(), ["a", "B", "b"]);
        v.sort_by(pv_cmp(false));
        assert_eq!(v.iter().map(|t| ls(t, "pV").unwrap()).collect::<Vec<_>>(), ["B", "a", "b"]);
    }

    #[test]
    fn load_result_truth() {
        assert!(ok(&[]));
        assert!(ok(&[true]));
        assert!(!ok(&[true, false]));
    }
}
