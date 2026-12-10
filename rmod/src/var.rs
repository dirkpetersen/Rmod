//! Port of src/Var.lua: one environment variable (path-like or plain),
//! alias, shell function or completion, as changed by modulefiles.

use crate::lval::fmt_num;
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::path_regularize;
use crate::tools::lua_pattern::gsub;
use crate::tools::string_utils::split;
use crate::utils::{allow_dups, path2path_a, prepend_order, tracing_msg};
use std::cell::RefCell;
use std::collections::BTreeMap;

const ENV_PRTY_NAME: &str = "__LMOD_Priority_";
const ENV_REF_COUNT_NAME: &str = "__LMOD_REF_COUNT_";
const MODULE_PATH: &str = "MODULEPATH";

/// One path entry: how many times it was added (`num`) and its
/// (index, priority) pairs (`idxA`).
#[derive(Debug, Clone, PartialEq)]
pub struct PathEntry {
    pub num: i64,
    pub idx_a: Vec<(i64, f64)>,
}

/// Lua `self.value`: false, a string, `true` (export_shell_function) or a
/// {bash, csh} pair (shell_function).
#[derive(Debug, Clone, PartialEq)]
pub enum VarValue {
    False,
    True,
    Str(String),
    ShellFunc(Option<String>, Option<String>),
}

impl VarValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            VarValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Result of `Var:expand()`: (value, type, priorityStrT, refCountT).
/// In the maps `None` means Lua `false` (unset the helper variable).
pub type Expanded = (VarValue, String, BTreeMap<String, Option<String>>, BTreeMap<String, Option<String>>);

#[derive(Debug, Clone)]
pub struct Var {
    pub name: String,
    pub value: VarValue,
    pub delim: String,
    pub nodups: bool,
    /// "path", "var", "alias", "shell_function", "complete", "export_shell_function".
    pub vtype: String,
    /// Shell method used to emit it: set_path, set_var, set_alias, ...
    pub func_name: String,
    pub tbl: BTreeMap<String, PathEntry>,
    pub imin: i64,
    pub imax: i64,
    pub export: bool,
}

thread_local! {
    static PROTECTED_VARS: RefCell<BTreeMap<String, String>> = RefCell::new(BTreeMap::new());
}

fn getenv(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// posix.setenv(name, value, true): `None` unsets.
pub fn setenv_posix(name: &str, value: Option<&str>) {
    match value {
        Some(v) => std::env::set_var(name, v),
        None => std::env::remove_var(name),
    }
}

/// tonumber() on a priority string; non numbers count as 0.
fn tonum(s: &str) -> f64 {
    s.trim().parse().unwrap_or(0.0)
}

impl Var {
    /// `Var:new(name, value, nodup, delim)`.
    pub fn new(name: &str, value: Option<&str>, nodup: bool, delim: Option<&str>) -> Var {
        let mut o = Var {
            name: name.into(),
            value: value.map_or(VarValue::False, |v| VarValue::Str(v.into())),
            delim: delim.unwrap_or(":").into(),
            nodups: false,
            vtype: String::new(),
            func_name: String::new(),
            tbl: BTreeMap::new(),
            imin: 1,
            imax: 0,
            export: true,
        };
        let nodup = nodup || name == MODULE_PATH;
        o.extract(nodup);
        let v = o.value.as_str().map(str::to_string);
        setenv_posix(name, v.as_deref());
        o
    }

    pub fn my_name(&self) -> &str {
        &self.name
    }

    /// `l_extract_Lmod_var_table`: parse `__LMOD_Priority_X` style values.
    fn extract_lmod_var_table(&self, env_name: &str) -> BTreeMap<String, Vec<String>> {
        let mut t = BTreeMap::new();
        let Some(value) = getenv(&format!("{env_name}{}", self.name)) else { return t };
        for outer in split(&value, ";") {
            let mut parts = split(&outer, ":").into_iter();
            if let Some(k) = parts.next() {
                t.insert(k, parts.collect());
            }
        }
        t
    }

    /// `l_extract`: initialize from the environment as a path.
    fn extract(&mut self, nodups: bool) {
        let priority_t = self.extract_lmod_var_table(ENV_PRTY_NAME);
        let ref_count_t = self.extract_lmod_var_table(ENV_REF_COUNT_NAME);
        let clear_dbl_slash = self.name == MODULE_PATH;
        let mut path_tbl: BTreeMap<String, PathEntry> = BTreeMap::new();
        let mut imax = 0;

        let my_value = match &self.value {
            VarValue::Str(s) => Some(s.clone()),
            _ => {
                let env_name = PROTECTED_VARS.with(|p| p.borrow().get(&self.name).cloned());
                getenv(env_name.as_deref().unwrap_or(&self.name))
            }
        };

        if let Some(v) = my_value.as_deref().filter(|v| !v.is_empty()) {
            for (i, p) in path2path_a(Some(v), &self.delim, clear_dbl_slash).into_iter().enumerate() {
                let i = i as i64 + 1;
                let vv = path_tbl.entry(p.clone()).or_insert(PathEntry { num: -1, idx_a: vec![] });
                let mut num = vv.num;
                if num == -1 {
                    let ref_count = ref_count_t.get(&p).and_then(|a| a.first()).and_then(|s| s.parse::<f64>().ok());
                    num = ref_count.map_or(1, |r| r as i64) - 1;
                }
                let priority = priority_t.get(&p).and_then(|a| a.first()).map_or(0.0, |s| tonum(s));
                if nodups {
                    vv.num = num + 1;
                    if vv.idx_a.is_empty() {
                        vv.idx_a.push((i, priority));
                    }
                } else {
                    vv.idx_a.push((i, priority));
                    vv.num = num + 1;
                }
                imax = i;
            }
        }

        self.nodups = nodups;
        self.value = my_value.map_or(VarValue::False, VarValue::Str);
        self.vtype = "path".into();
        self.func_name = "set_path".into();
        self.tbl = path_tbl;
        self.imin = 1;
        self.imax = imax;
        self.export = true;
    }

    fn store_expanded(&mut self) -> Option<String> {
        let v = self.expand().0;
        self.value = v.clone();
        let v = v.as_str().map(str::to_string);
        setenv_posix(&self.name, v.as_deref());
        v
    }

    /// `Var:remove(value, where, priority, nodups, force)`.
    pub fn remove(&mut self, value: Option<&str>, where_: &str, priority: f64, nodups: bool, force: bool) {
        let Some(value) = value else { return };
        let mut priority = priority;
        if where_ == "first" {
            priority = -priority;
        }
        let where_ = if allow_dups(true) { where_ } else { "all" };
        let clear_dbl_slash = self.name == MODULE_PATH;
        let path_a = path2path_a(Some(value), &self.delim, clear_dbl_slash);

        if cosmic::yes("LMOD_TRACING") && self.name == MODULE_PATH {
            tracing_msg(&["Removing: ", value, " from MODULEPATH"]);
        }
        for path in &path_a {
            if let Some(vv) = self.tbl.remove(path) {
                if let Some(vv) = rem_func(vv, where_, priority, nodups, force) {
                    self.tbl.insert(path.clone(), vv);
                }
            }
        }
        let v = self.store_expanded();
        process_dynamic_vars(&self.name, Some(value), v.as_deref(), "remove_path");
    }

    /// `Var:prepend(value, nodups, priority)`.
    pub fn prepend(&mut self, value: Option<&str>, nodups: bool, priority: f64) {
        let Some(value) = value else { return };
        let mut nodups = nodups;
        if self.vtype != "path" {
            self.extract(nodups);
        }
        if self.name == MODULE_PATH {
            nodups = true;
        }
        self.vtype = "path".into();
        self.func_name = "set_path".into();
        let clear_dbl_slash = self.name == MODULE_PATH;
        let path_a = path2path_a(Some(value), &self.delim, clear_dbl_slash);
        let (is, ie, iskip) = prepend_order(path_a.len() as i64);

        if cosmic::yes("LMOD_TRACING") && self.name == MODULE_PATH {
            tracing_msg(&["Prepending: ", value, " to MODULEPATH"]);
        }
        let mut imin = self.imin.min(0);
        let mut i = is;
        while (iskip > 0 && i <= ie) || (iskip < 0 && i >= ie) {
            let path = &path_a[(i - 1) as usize];
            imin -= 1;
            let vv = self.tbl.remove(path).unwrap_or(PathEntry { num: 0, idx_a: vec![] });
            self.tbl.insert(path.clone(), insert_func(vv, imin, true, nodups, priority));
            i += iskip;
        }
        self.imin = imin;
        let v = self.store_expanded();
        process_dynamic_vars(&self.name, Some(value), v.as_deref(), "prepend_path");
    }

    /// `Var:append(value, nodups, priority)`.
    pub fn append(&mut self, value: Option<&str>, nodups: bool, priority: f64) {
        let nodups = !allow_dups(!nodups) || self.name == MODULE_PATH;
        let Some(value) = value else { return };
        if self.vtype != "path" {
            self.extract(nodups);
        }
        self.vtype = "path".into();
        self.func_name = "set_path".into();
        let is_mpath = self.name == MODULE_PATH;
        let path_a = path2path_a(Some(value), &self.delim, is_mpath);

        if cosmic::yes("LMOD_TRACING") && is_mpath {
            tracing_msg(&["Appending: ", value, " to MODULEPATH"]);
        }
        let mut imax = self.imax;
        for path in path_a {
            let path = if is_mpath { gsub(&gsub(&path, "//+", "/"), "/$", "") } else { path };
            imax += 1;
            let vv = self.tbl.remove(&path).unwrap_or(PathEntry { num: 0, idx_a: vec![] });
            self.tbl.insert(path, insert_func(vv, imax, false, nodups, priority));
        }
        self.imax = imax;
        let v = self.store_expanded();
        process_dynamic_vars(&self.name, Some(value), v.as_deref(), "append_path");
    }

    /// `Var:complete(args)`.
    pub fn complete(&mut self, args: Option<&str>) {
        self.vtype = "complete".into();
        self.func_name = "set_complete_delay".into();
        self.value = args.map_or(VarValue::False, |a| VarValue::Str(a.into()));
    }

    pub fn uncomplete(&mut self) {
        self.vtype = "complete".into();
        self.func_name = "set_complete_delay".into();
        self.value = VarValue::False;
    }

    pub fn export_shell_function(&mut self) {
        self.vtype = "export_shell_function".into();
        self.func_name = "set_export_shell_function_delay".into();
        self.value = VarValue::True;
    }

    pub fn unset_shell_function(&mut self) {
        self.vtype = "export_shell_function".into();
        self.func_name = "set_export_shell_function_delay".into();
        self.value = VarValue::False;
    }

    /// `Var:set(value)`.
    pub fn set(&mut self, value: Option<&str>) {
        self.value = value.map_or(VarValue::False, |v| VarValue::Str(v.into()));
        self.vtype = "var".into();
        self.func_name = "set_var".into();
        setenv_posix(&self.name, value);
        process_dynamic_vars(&self.name, value, value, "setenv");
    }

    /// `Var:pop()`: remove the top (first) entry and return it.
    pub fn pop(&mut self) -> Option<String> {
        dbg::start(&["Var.pop(self)"]);
        self.vtype = "path".into();
        self.func_name = "set_path".into();
        let imin = self.imin;
        let mut min2 = f64::INFINITY;
        let mut result = None;
        if dbg::active() {
            self.prt("(1) Var:pop()");
        }
        let keys: Vec<String> = self.tbl.keys().cloned().collect();
        for k in keys {
            let vv = self.tbl[&k].clone();
            let mut v = vv.idx_a[0].0 as f64;
            if vv.idx_a[0].0 == imin {
                result = Some(k.clone());
                match rem_func(vv, "first", 0.0, false, false) {
                    Some(vv) => {
                        v = vv.idx_a[0].0 as f64;
                        self.tbl.insert(k, vv);
                    }
                    None => {
                        self.tbl.remove(&k);
                        v = f64::INFINITY;
                    }
                }
            }
            if v < min2 {
                min2 = v;
            }
        }
        if min2 < f64::INFINITY {
            self.imin = min2 as i64;
        }
        let v = self.store_expanded();
        process_dynamic_vars(&self.name, v.as_deref(), v.as_deref(), "unsetenv");
        dbg::print(&["result: ", result.as_deref().unwrap_or("nil"), "\n"]);
        dbg::fini("Var.pop");
        result
    }

    /// `Var:prt(title)`: debug dump.
    pub fn prt(&self, title: &str) {
        if !dbg::active() {
            return;
        }
        dbg::start(&["Var:prt(\"", title, "\")"]);
        dbg::print(&["name:   \"", &self.name, "\"\n"]);
        dbg::print(&["nodups: ", &self.nodups.to_string(), "\n"]);
        dbg::print(&["imin:   ", &self.imin.to_string(), "\n"]);
        dbg::print(&["imax:   ", &self.imax.to_string(), "\n"]);
        let v = match &self.value {
            VarValue::Str(s) => format!("\"{s}\""),
            VarValue::False => "false".into(),
            VarValue::True => "true".into(),
            VarValue::ShellFunc(..) => "table".into(),
        };
        dbg::print(&["value: ", &v, "\n"]);
        if self.tbl.is_empty() {
            dbg::print(&["tbl is empty\n"]);
            dbg::fini("Var:prt");
            return;
        }
        dbg::print(&["tbl:\n"]);
        for (k, vv) in &self.tbl {
            dbg::print(&["   \"", k, "(", &vv.num.to_string(), ")\":"]);
            for (i, p) in &vv.idx_a {
                eprint!(" {{{}, {}}} ", i, fmt_num(*p));
            }
            dbg::print(&["\n"]);
        }
        dbg::print(&["\n"]);
        dbg::fini("Var:prt");
    }

    pub fn set_ref_count_t(&mut self, ref_count_t: &BTreeMap<String, i64>) {
        for (k, vv) in self.tbl.iter_mut() {
            vv.num = ref_count_t.get(k).copied().unwrap_or(1);
        }
    }

    pub fn ref_count_t(&self) -> BTreeMap<String, i64> {
        self.tbl.iter().map(|(k, vv)| (k.clone(), vv.num)).collect()
    }

    /// `Var:unset(cmdName)`.
    pub fn unset(&mut self, cmd_name: &str) {
        self.value = VarValue::False;
        self.vtype = "var".into();
        self.func_name = "set_var".into();
        if cmd_name == "unsetenv" {
            setenv_posix(&self.name, None);
        }
        process_dynamic_vars(&self.name, None, None, "unsetenv");
    }

    /// `Var:expand()`: the value string and the helper env vars.
    pub fn expand(&self) -> Expanded {
        if self.vtype != "path" {
            return (self.value.clone(), self.vtype.clone(), BTreeMap::new(), BTreeMap::new());
        }
        let delim = &self.delim;
        let max_v = (self.imin.abs().max(self.imax) + 1) as f64;
        let factor = 10f64.powf((max_v.ln() * (1.0 / 10f64.ln()) + 1.0).ceil());

        // Step 1: sparse array keyed by index + factor*priority.
        let mut t: Vec<(f64, &str)> = Vec::new();
        let mut pr_t: BTreeMap<&str, f64> = BTreeMap::new();
        for (k, vv) in &self.tbl {
            for (idx, priority) in &vv.idx_a {
                let key = *idx as f64 + factor * priority;
                match t.iter_mut().find(|(x, _)| *x == key) {
                    Some(slot) => slot.1 = k,
                    None => t.push((key, k)),
                }
                if priority.abs() > 0.0 {
                    pr_t.insert(k, *priority);
                }
            }
        }
        t.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Step 2: paths in order.
        let mut path_a: Vec<String> = t
            .iter()
            .map(|(_, p)| {
                let v = path_regularize(p, false);
                if v == " " {
                    String::new()
                } else {
                    v
                }
            })
            .collect();

        // Step 2.1: keep only one trailing empty string.
        let mut i = path_a.len();
        while i > 0 && path_a[i - 1].is_empty() {
            i -= 1;
        }
        path_a.truncate((i + 1).min(path_a.len()));
        let n = path_a.len();

        let mut s_aa = Vec::new();
        if self.nodups {
            for path in &path_a {
                if let Some(vv) = self.tbl.get(path) {
                    s_aa.push(format!("{path}:{}", vv.num));
                }
            }
        }

        // Step 3: join.
        let mut path_str = if n == 1 && path_a[0].is_empty() {
            format!("{delim}{delim}")
        } else {
            let mut s = path_a.join(delim);
            if path_a.last().is_some_and(|p| p.is_empty()) {
                s.push_str(delim);
            }
            s
        };

        // Step 4: only PATH loses leading/trailing/double colons.
        if self.name == "PATH" {
            path_str = gsub(&gsub(&path_str, "^:+", ""), ":+$", "");
            if path_str.contains("::") {
                path_str = gsub(&path_str, "::+", ":");
            }
        }

        let mut priority_str_t = BTreeMap::new();
        let env_name = format!("{ENV_PRTY_NAME}{}", self.name);
        let old_v = getenv(&env_name);
        if pr_t.is_empty() {
            if old_v.is_some() {
                priority_str_t.insert(env_name, None);
            }
        } else {
            let s = pr_t.iter().map(|(k, p)| format!("{k}:{}", fmt_num(*p))).collect::<Vec<_>>().join(";");
            if old_v.as_deref() != Some(&s) {
                priority_str_t.insert(env_name, Some(s));
            }
        }

        let mut ref_count_t = BTreeMap::new();
        if self.nodups {
            let env_name = format!("{ENV_REF_COUNT_NAME}{}", self.name);
            let old_v = getenv(&env_name);
            if s_aa.is_empty() {
                if old_v.is_some() {
                    ref_count_t.insert(env_name, None);
                }
            } else {
                let s = s_aa.join(";");
                if old_v.as_deref() != Some(&s) {
                    ref_count_t.insert(env_name, Some(s));
                }
            }
        }

        let value = if self.tbl.is_empty() { VarValue::False } else { VarValue::Str(path_str) };
        (value, "path".into(), priority_str_t, ref_count_t)
    }

    /// `Var:expandT()`.
    pub fn expand_t(&self) -> (Expanded, String) {
        (self.expand(), self.func_name.clone())
    }

    pub fn set_alias(&mut self, value: Option<&str>) {
        self.value = value.map_or(VarValue::False, |v| VarValue::Str(v.into()));
        self.vtype = "alias".into();
        self.func_name = "set_alias".into();
    }

    pub fn unset_alias(&mut self) {
        self.value = VarValue::False;
        self.vtype = "alias".into();
        self.func_name = "set_alias".into();
    }

    pub fn set_shell_function(&mut self, bash_func: Option<&str>, csh_func: Option<&str>) {
        self.value = VarValue::ShellFunc(bash_func.map(Into::into), csh_func.map(Into::into));
        self.vtype = "shell_function".into();
        self.func_name = "set_shell_function".into();
    }

    pub fn unset_shell_function_def(&mut self) {
        self.value = VarValue::False;
        self.vtype = "shell_function".into();
        self.func_name = "set_shell_function".into();
    }

    /// `Var.build_protected_varsT()`.
    pub fn build_protected_vars_t() {
        PROTECTED_VARS.with(|p| {
            let mut p = p.borrow_mut();
            p.insert("LD_LIBRARY_PATH".into(), "__LMOD_PROTECTED_LD_LIBRARY_PATH".into());
            p.insert("LD_PRELOAD".into(), "__LMOD_PROTECTED_LD_PRELOAD".into());
        });
    }
}

/// `l_remFunc`: returns `None` when the entry is gone.
fn rem_func(mut vv: PathEntry, where_: &str, priority: f64, nodups: bool, force: bool) -> Option<PathEntry> {
    let num = vv.num;
    if nodups {
        vv.num = if force { 0 } else { num - 1 };
        if vv.num < 1 {
            return None;
        }
    } else if where_ == "all" || priority.abs() > 0.0 {
        let old_priority = vv.idx_a.first().map_or(0.0, |d| d.1);
        if old_priority == priority {
            return None;
        }
    } else if where_ == "first" {
        if !vv.idx_a.is_empty() {
            vv.idx_a.remove(0);
        }
        vv.num = num - 1;
        if vv.idx_a.is_empty() {
            return None;
        }
    } else if where_ == "last" {
        vv.idx_a.pop();
        vv.num = num - 1;
        if vv.idx_a.is_empty() {
            return None;
        }
    }
    Some(vv)
}

/// `l_insertFunc`.
fn insert_func(mut vv: PathEntry, idx: i64, is_prepend: bool, nodups: bool, priority: f64) -> PathEntry {
    let num = vv.num;
    if nodups || priority.abs() > 0.0 {
        let old_priority = vv.idx_a.first().map_or(0.0, |d| d.1);
        let mut priority = priority;
        if priority < 0.0 {
            priority = priority.min(old_priority);
        } else if priority > 0.0 {
            priority = priority.max(old_priority);
        }
        if num == 0 {
            return PathEntry { num: 1, idx_a: vec![(idx, priority)] };
        }
        vv.num = num + 1;
        if cosmic::value("LMOD_TMOD_PATH_RULE").as_deref() == Some("no") {
            vv.idx_a = vec![(idx, priority)];
        }
        return vv;
    }
    if is_prepend {
        vv.idx_a.insert(0, (idx, priority));
    } else {
        vv.idx_a.push((idx, priority));
    }
    vv.num = num + 1;
    vv
}

thread_local! {
    static DEFER_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static PENDING: RefCell<Vec<(String, Option<String>, Option<String>, String)>> = const { RefCell::new(Vec::new()) };
}

/// Run `f` (which may hold a borrow of varT) and only then process the
/// MODULEPATH/modulerc changes it made: ModuleA:update reads varT, so it must
/// run after the caller's borrow is released. Lua runs them inline, in the same order.
pub fn defer_dynamic<R>(f: impl FnOnce() -> R) -> R {
    DEFER_DEPTH.with(|d| d.set(d.get() + 1));
    let r = f();
    let depth = DEFER_DEPTH.with(|d| {
        d.set(d.get() - 1);
        d.get()
    });
    if depth == 0 {
        loop {
            let next = PENDING.with(|p| {
                let mut p = p.borrow_mut();
                if p.is_empty() { None } else { Some(p.remove(0)) }
            });
            let Some((name, value, total, action)) = next else { break };
            run_dynamic_vars(&name, value.as_deref(), total.as_deref(), &action);
        }
    }
    r
}

/// `l_processDynamicVars`: MODULEPATH and modulerc changes notify Lmod.
fn process_dynamic_vars(name: &str, value: Option<&str>, total_value: Option<&str>, action: &str) {
    if DEFER_DEPTH.with(|d| d.get()) > 0 {
        let item = (name.to_string(), value.map(str::to_string), total_value.map(str::to_string), action.to_string());
        PENDING.with(|p| p.borrow_mut().push(item));
        return;
    }
    run_dynamic_vars(name, value, total_value, action);
}

fn run_dynamic_vars(name: &str, value: Option<&str>, total_value: Option<&str>, action: &str) {
    match name {
        MODULE_PATH => dynamic_mp(value, total_value, action),
        "LMOD_MODULERC" | "LMOD_MODULERCFILE" | "MODULERCFILE" => dynamic_mrc(total_value),
        _ => {}
    }
}

/// `l_dynamicMP`: tell the MT and ModuleA that MODULEPATH changed.
fn dynamic_mp(value: Option<&str>, total_value: Option<&str>, action: &str) {
    dbg::start(&["Var: l_dynamicMP(value: ", value.unwrap_or("nil"), ", totalValue: ", total_value.unwrap_or("nil"), ", action: ", action, ")"]);
    let (mt, sn) = {
        let fs = crate::frame_stk::FrameStk::singleton();
        let fs = fs.borrow();
        (fs.mt(), fs.sn())
    };
    let empty = {
        let mut mt = mt.borrow_mut();
        mt.set_mpath_change_flag();
        mt.update_mpath_a_str(total_value);
        mt.add_action_a(sn.as_deref().unwrap_or(""), action, value.unwrap_or(""));
        mt.empty()
    };
    if !empty {
        dbg::print(&["Updating moduleA\n"]);
        let spider_cache = cosmic::value("LMOD_CACHED_LOADS").as_deref() != Some("no");
        let module_a = crate::module_a::ModuleA::singleton(spider_cache);
        module_a.borrow_mut().update(spider_cache);
    }
    dbg::fini("Var: l_dynamicMP");
}

/// `l_dynamicMRC`: a modulerc env var changed, so rebuild MRC.
fn dynamic_mrc(total_value: Option<&str>) {
    cosmic::assign("LMOD_MODULERC", total_value.map(str::to_string));
    crate::mrc::MRC::clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec/Var/Var_spec.lua
    #[test]
    fn var_spec() {
        crate::my_globals::init_cosmic();
        let mut var = Var::new("FOO", None, false, None);
        var.set(Some("BAR"));
        assert_eq!(var.expand().0, VarValue::Str("BAR".into()));

        let my_path = "/a/b/c:/d/e/f";
        setenv_posix("MY_PATH", Some(my_path));
        let mut var = Var::new("MY_PATH", None, false, None);
        let s = |v: &Var| v.expand().0.as_str().unwrap().to_string();
        assert_eq!(s(&var), my_path);
        var.prepend(Some("/first/path:/second/path"), false, 0.0);
        assert_eq!(s(&var), format!("/first/path:/second/path:{my_path}"));
        var.append(Some("/last/path"), false, 0.0);
        assert_eq!(s(&var), format!("/first/path:/second/path:{my_path}:/last/path"));
        var.remove(Some("/second/path:/last/path"), "all", 0.0, false, false);
        assert_eq!(s(&var), format!("/first/path:{my_path}"));
    }

    #[test]
    fn priority_and_pop() {
        crate::my_globals::init_cosmic();
        std::env::remove_var("RMOD_T_P");
        std::env::remove_var("__LMOD_Priority_RMOD_T_P");
        let mut var = Var::new("RMOD_T_P", Some("/b"), false, None);
        var.prepend(Some("/hi"), false, 100.0);
        var.prepend(Some("/a"), false, 0.0);
        let (v, _, pr, _) = var.expand();
        assert_eq!(v, VarValue::Str("/a:/b:/hi".into()));
        assert_eq!(pr.get("__LMOD_Priority_RMOD_T_P"), Some(&Some("/hi:100".into())));
        let mut var = Var::new("RMOD_T_Q", Some("/x"), false, None);
        var.prepend(Some("/y"), false, 0.0);
        assert_eq!(var.pop().as_deref(), Some("/y"));
        assert_eq!(var.expand().0, VarValue::Str("/x".into()));
    }
}
