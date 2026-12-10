//! Port of src/modfuncs.lua.
//!
//! Every modulefile function has the same Lua-facing signature, so
//! lua/sandbox.rs can register them in a loop (see `MODFUNCS`).
//! Each one validates its args (l_build_check_argT) into an `ArgT`,
//! picks the mcp (l_chose_mcp) and calls the MainControl action.
//!
//! Message tables for `mcp:error/warning/message/msg_raw`: a single table
//! argument (`LmodError{msg=..., ...}`) is passed as that table; string
//! arguments (`LmodError("a", "b")`) are passed as an array `LTbl` {1="a", 2="b"}.

use crate::lua::bridge::{arg, ltbl_to_table, table_to_ltbl, to_lval, to_string_opt};
use crate::lua::shims::{mname_userdata, LuaMName};
use crate::lval::{array, LKey, LTbl, LVal};
use crate::main_control::{self, mcp, mcp_stack_pop, mcp_stack_push, set_mcp, MainControl, MRef, MCP, MCPQ};
use crate::mname::{MName, MNameArg};
use crate::tools::dbg;
use crate::tools::lua_pattern::{find, gsub};
use crate::tools::string_utils::{split, trim};
use omnilua::{Lua, Result, Value, Variadic};
use std::cell::RefCell;
use std::rc::Rc;

/// Validated argument table of a modulefile call (argT in modfuncs.lua).
/// `pos` are the positional args (`argT[1..n]`, `None` = nil), `named` the
/// string keys (`priority`, `delim`, `kind`, `respect`, `modeA`, ...).
#[derive(Debug, Clone, Default)]
pub struct ArgT {
    pub cmd_name: String,
    pub pos: Vec<Option<LVal>>,
    pub named: LTbl,
}

impl ArgT {
    /// `argT[i]` as a string (1-based like Lua); numbers/bools via tostring.
    pub fn str(&self, i: usize) -> Option<String> {
        self.pos.get(i - 1).cloned().flatten().map(|v| v.to_lua_string())
    }
    pub fn get(&self, key: &str) -> Option<&LVal> {
        self.named.get(&key.into())
    }
    /// The whole argT as a Lua-like table (`n`, `__cmdName`, positions, named keys).
    pub fn to_ltbl(&self) -> LTbl {
        let mut t = self.named.clone();
        for (i, v) in self.pos.iter().enumerate() {
            if let Some(v) = v {
                t.insert(LKey::Int(i as i64 + 1), v.clone());
            }
        }
        t.insert("n".into(), LVal::Int(self.pos.len() as i64));
        t.insert("__cmdName".into(), LVal::Str(self.cmd_name.clone()));
        t
    }
    fn mode_a(&self) -> Vec<String> {
        match self.get("modeA") {
            Some(LVal::Tbl(t)) => (1..=crate::lval::tbl_len(t) as i64).filter_map(|i| t.get(&LKey::Int(i)).map(LVal::to_lua_string)).collect(),
            _ => Vec::new(),
        }
    }
}

pub type ModFn = fn(&Lua, Variadic<Value>) -> Result<Variadic<Value>>;
type Args = Variadic<Value>;

fn none() -> Result<Args> {
    Ok(Args::new())
}

fn one(v: Value) -> Result<Args> {
    Ok(Variadic::from_iter([v]))
}

fn lstr(lua: &Lua, s: &str) -> Result<Value> {
    Ok(Value::String(lua.create_string(crate::tools::bytes::encode(s))?))
}

fn opt_str(lua: &Lua, s: Option<String>) -> Result<Value> {
    s.map_or(Ok(Value::Nil), |s| lstr(lua, &s))
}

fn bool_table(lua: &Lua, b: Vec<bool>) -> Result<Args> {
    one(Value::Table(ltbl_to_table(lua, &array(b.into_iter().map(LVal::Bool)))?))
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Nil => "nil",
        Value::Boolean(_) => "boolean",
        Value::Integer(_) | Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Table(_) => "table",
        Value::Function(_) => "function",
        _ => "userdata",
    }
}

/// The MName inside a `t.mname`-style userdata (atleast(), between(), ...).
fn as_mname(v: &Value) -> Option<MName> {
    match v {
        Value::UserData(ud) => ud.borrow::<LuaMName>().ok().map(|m| m.0.borrow().clone()),
        _ => None,
    }
}

/// `dbg.start{...}` with tostring'ed parts (l_concatTbl).
fn dbg_args(name: &str, args: &Args) {
    if dbg::active() {
        let a: Vec<String> = args.iter().map(|v| to_string_opt(v).unwrap_or_else(|| type_name(v).to_string())).collect();
        dbg::start(&[name, "(", &a.join(", "), ")"]);
    }
}

/// `mcp:report{msg=..., fn=myFileName(), cmdName=..., ...}`.
fn report(cmd_name: Option<&str>, kv: &[(&str, LVal)]) {
    let mc = mcp();
    let mut t = crate::tools::i18n::msg_args(kv);
    if let Some(f) = mc.my_file_name() {
        t.insert("fn".into(), LVal::Str(f));
    }
    if let Some(c) = cmd_name {
        t.insert("cmdName".into(), LVal::Str(c.into()));
    }
    mc.report(&t);
}

// ---- argument checks (l_*Ck) ----

type CheckFn = fn(Option<&LVal>) -> (bool, &'static str);

fn l_string_ck(v: Option<&LVal>) -> (bool, &'static str) {
    (matches!(v, Some(LVal::Str(_))), "string")
}

fn l_string_value_ck(v: Option<&LVal>) -> (bool, &'static str) {
    (matches!(v, Some(LVal::Str(_) | LVal::Int(_) | LVal::Num(_) | LVal::Bool(_))), "string_or_value")
}

fn l_valid_name_ck(v: Option<&LVal>) -> (bool, &'static str) {
    let Some(LVal::Str(name)) = v else { return (false, "string") };
    match find(name, "^[a-zA-Z_][a-zA-Z0-9_]*", 1, false) {
        Some((_, j, _)) if j == name.len() => (true, ""),
        _ => (false, "valid_name"),
    }
}

fn l_trim_first_arg(a: &mut ArgT) {
    if let Some(Some(LVal::Str(s))) = a.pos.first_mut() {
        *s = trim(s);
    }
}

fn l_trim_all_strings_args(a: &mut ArgT) {
    for v in a.pos.iter_mut().flatten() {
        if let LVal::Str(s) = v {
            *s = trim(s);
        }
    }
}

/// l_cleanupPathArgs: only argT[2] of PATH-like vars is changed (argT[1] is not trimmed).
fn l_cleanup_path_args(a: &mut ArgT) {
    let trimmed = |i: usize| match a.pos.get(i) {
        Some(Some(LVal::Str(s))) => Some(trim(s)),
        _ => None,
    };
    let name = trimmed(0);
    let path = trimmed(1);
    if let (Some(path), Some("PATH" | "LD_LIBRARY_PATH" | "LIBRARY_PATH" | "MODULEPATH")) = (path, name.as_deref()) {
        let path = gsub(&gsub(&gsub(&path, ":+$", ""), "^:+", ""), ":+", ":");
        a.pos[1] = Some(if path.is_empty() { LVal::Bool(false) } else { LVal::Str(path) });
    }
}

fn l_priority_ck(a: &mut ArgT) -> bool {
    match a.get("priority") {
        None | Some(LVal::Int(_) | LVal::Num(_)) => true,
        Some(LVal::Str(s)) if s.trim().parse::<f64>().is_ok() => {
            let n: f64 = s.trim().parse().unwrap();
            let v = if n == n.trunc() { LVal::Int(n as i64) } else { LVal::Num(n) };
            a.named.insert("priority".into(), v);
            true
        }
        Some(p) => {
            let p = p.clone();
            report(Some(&a.cmd_name), &[("msg", "e_Prioity".into()), ("priority", p)]);
            false
        }
    }
}

fn l_delim_ck(a: &mut ArgT) -> bool {
    if a.pos.len() == 3 {
        let d = a.pos.pop().flatten();
        match d {
            Some(d) => a.named.insert("delim".into(), d),
            None => a.named.remove(&"delim".into()),
        };
        a.named.insert("kind".into(), "Table".into());
    }
    match a.get("delim") {
        None | Some(LVal::Str(_)) => true,
        Some(d) => {
            let d = d.clone();
            report(Some(&a.cmd_name), &[("msg", "e_Delim".into()), ("delim", d)]);
            false
        }
    }
}

fn l_mode_ck(a: &mut ArgT) -> bool {
    let mode_a = a.mode_a();
    if mode_a.is_empty() {
        report(Some(&a.cmd_name), &[("msg", "e_Mode_Not_Set".into())]);
        return false;
    }
    for m in mode_a {
        if !matches!(m.as_str(), "normal" | "load" | "unload") {
            report(Some(&a.cmd_name), &[("msg", "e_Invalid_Mode".into()), ("mode", m.into())]);
            return false;
        }
    }
    true
}

fn l_check_forbidden_env(a: &ArgT) {
    let mode_a = a.mode_a();
    if mode_a.is_empty() || (mode_a.len() == 1 && mode_a[0] == "normal") {
        return;
    }
    if let Some(Some(v)) = a.pos.first() {
        let up = v.to_lua_string().to_uppercase();
        if up == "MODULEPATH" {
            let detail = format!("{} operation on {up} is forbidden in load mode.", a.cmd_name);
            report(Some(&a.cmd_name), &[("msg", "e_Forbidden_Env".into()), ("detail", detail.into())]);
        }
    }
}

fn l_check_invalid_func_key(a: &ArgT) {
    for k in a.named.keys() {
        if let LKey::Str(k) = k {
            if !k.starts_with('_') && !matches!(k.as_str(), "n" | "delim" | "modeA" | "priority" | "kind") {
                let detail = format!("Invalid key: {k}");
                report(Some(&a.cmd_name), &[("msg", "e_Invalid_Func_Key".into()), ("detail", detail.into())]);
                return;
            }
        }
    }
}

/// One `s_*_rulesT` table.
struct Rules {
    min: usize,
    max: usize,
    trim_arg: fn(&mut ArgT),
    check_a: &'static [CheckFn],
    check_tbl_args: &'static [fn(&mut ArgT) -> bool],
    forbidden_env: bool,
}

const SETENV_RULES: Rules = Rules {
    min: 2,
    max: 3,
    trim_arg: l_trim_first_arg,
    check_a: &[l_valid_name_ck, l_string_value_ck, l_string_value_ck],
    check_tbl_args: &[l_mode_ck],
    forbidden_env: true,
};
const PUSHENV_RULES: Rules = Rules { min: 2, max: 2, check_a: &[l_valid_name_ck, l_string_value_ck], ..SETENV_RULES };
const UNSETENV_RULES: Rules = Rules { min: 1, max: 2, check_a: &[l_valid_name_ck, l_string_value_ck], ..SETENV_RULES };
const PREPEND_RULES: Rules = Rules {
    min: 2,
    max: 3,
    trim_arg: l_cleanup_path_args,
    check_a: &[l_valid_name_ck, l_string_ck, l_string_ck],
    check_tbl_args: &[l_mode_ck, l_priority_ck, l_delim_ck],
    forbidden_env: true,
};
const REMOVE_RULES: Rules = Rules { check_tbl_args: &[l_mode_ck], ..PREPEND_RULES };
const LOAD_RULES: Rules = Rules {
    min: 1,
    max: usize::MAX,
    trim_arg: l_trim_all_strings_args,
    check_a: &[],
    check_tbl_args: &[l_mode_ck],
    forbidden_env: false,
};

/// Positional values that are MName objects (atleast(), ...), by index.
type MNameSlots = Vec<Option<MName>>;

/// l_build_argTable(cmdName, first_elem, ...)
fn l_build_arg_table(cmd_name: &str, args: &Args) -> (ArgT, MNameSlots) {
    let mut a = ArgT { cmd_name: cmd_name.to_string(), ..Default::default() };
    let first = arg(args, 0);
    let normal = || LVal::Tbl(array([LVal::Str("normal".into())]));
    let vals: Vec<Value> = match &first {
        Value::Table(t) => {
            for (k, v) in t.raw_pairs().unwrap_or_default() {
                if let (Value::String(k), Some(v)) = (k, to_lval(&v)) {
                    a.named.insert(LKey::Str(crate::tools::bytes::decode(&k.as_bytes().unwrap_or_default())), v);
                }
            }
            let n = t.len().unwrap_or(0) as i64;
            (1..=n).map(|i| t.raw_get::<_, Value>(i).unwrap_or(Value::Nil)).collect()
        }
        // pack(first_elem, ...) counts first_elem even when nil: n is at least 1.
        _ if args.is_empty() => vec![Value::Nil],
        _ => args.iter().cloned().collect(),
    };
    let is_tbl = matches!(first, Value::Table(_)) || as_mname(&first).is_some();
    let mut slots = Vec::new();
    for v in &vals {
        a.pos.push(to_lval(v));
        slots.push(as_mname(v));
    }
    if is_tbl {
        if as_mname(&first).is_some() {
            // pack(first_elem, ...) then n = #argT: stop at the first nil
            let n = a.pos.iter().zip(&slots).position(|(p, s)| p.is_none() && s.is_none()).unwrap_or(a.pos.len());
            a.pos.truncate(n);
            slots.truncate(n);
        }
        a.named.insert("kind".into(), "Table".into());
        let has_mode_a = matches!(a.get("modeA"), Some(LVal::Tbl(t)) if crate::lval::tbl_len(t) > 0);
        if !has_mode_a {
            match a.named.get(&"mode".into()) {
                Some(LVal::Tbl(t)) if crate::lval::tbl_len(t) > 0 => {
                    let m = a.named.remove(&"mode".into()).unwrap();
                    a.named.insert("modeA".into(), m);
                }
                _ => {
                    a.named.insert("modeA".into(), normal());
                }
            }
        }
    } else {
        a.named.insert("modeA".into(), normal());
        a.named.insert("kind".into(), "Array".into());
    }
    if dbg::active() {
        let s = crate::tools::serialize_tbl::serialize_tbl(&Default::default(), &LVal::Tbl(a.to_ltbl()));
        let s = gsub(&gsub(&s, "\n", " "), ", *}", " }");
        dbg::start(&[cmd_name, &s]);
    }
    (a, slots)
}

/// l_check_argT(argT, rulesT)
fn l_check_arg_t(a: &mut ArgT, r: &Rules) -> bool {
    let n = a.pos.len();
    if n < r.min || n > r.max {
        report(Some(&a.cmd_name), &[("msg", "e_wrong_num_args".into()), ("n", LVal::Int(n as i64))]);
        return false;
    }
    (r.trim_arg)(a);
    for (i, ck) in r.check_a.iter().enumerate().take(a.pos.len()) {
        let v = a.pos[i].clone();
        let (ok, expected) = ck(v.as_ref());
        if !ok {
            let mut kv = vec![("msg", LVal::from("e_bad_arg")), ("expected", expected.into())];
            if let Some(v) = v {
                kv.push(("arg", v));
            }
            report(Some(&a.cmd_name), &kv);
            return false;
        }
    }
    for f in r.check_tbl_args {
        if !f(a) {
            return false;
        }
    }
    if r.forbidden_env {
        l_check_forbidden_env(a);
    }
    l_check_invalid_func_key(a);
    true
}

/// l_build_check_argT(cmdName, rulesT, ...)
fn l_build_check_arg_t(cmd_name: &str, r: &Rules, args: &Args) -> Option<(ArgT, MNameSlots)> {
    let (mut a, slots) = l_build_arg_table(cmd_name, args);
    l_check_arg_t(&mut a, r).then_some((a, slots))
}

/// l_chose_mcp(argT)
fn l_chose_mcp(a: &ArgT) -> Rc<dyn MainControl> {
    let my_mode = mcp().mode();
    if my_mode == "show" {
        return mcp();
    }
    let mode_a = a.mode_a();
    if my_mode == "spider" && mode_a.iter().any(|m| m == "load") {
        return mcp();
    }
    if mode_a.iter().any(|m| m == "normal") {
        return mcp();
    }
    if mode_a.iter().any(|m| *m == my_mode) {
        return MCP();
    }
    MCPQ()
}

/// Run `f` with mcp = l_chose_mcp(argT), then restore mcp (mcpStack push/pop).
fn with_chosen<R>(a: &ArgT, f: impl FnOnce(&dyn MainControl) -> R) -> R {
    mcp_stack_push(mcp());
    set_mcp(l_chose_mcp(a));
    let r = f(&*mcp());
    set_mcp(mcp_stack_pop());
    r
}

/// MName:buildA(sType, argT): strings (trimmed) and MName objects.
fn build_a(s_type: &str, a: &ArgT, slots: &MNameSlots) -> Vec<MRef> {
    let arg_a = a
        .pos
        .iter()
        .zip(slots)
        .filter_map(|(p, m)| match (p, m) {
            (Some(LVal::Str(s)), _) => Some(MNameArg::Name(s.clone())),
            (_, Some(m)) => Some(MNameArg::MName(m.clone())),
            _ => None,
        })
        .collect();
    MName::build_a(s_type, arg_a).into_iter().map(|m| Rc::new(RefCell::new(m))).collect()
}

/// Positional args of a call as (ArgT without checks, MName slots): `pack(...)`.
fn pack(cmd_name: &str, args: &Args) -> (ArgT, MNameSlots) {
    let a = ArgT { cmd_name: cmd_name.into(), pos: args.iter().map(to_lval).collect(), named: LTbl::new() };
    (a, args.iter().map(as_mname).collect())
}

/// l_validateStringArgs(cmdName, ...)
fn l_validate_string_args(cmd_name: &str, args: &[Value]) -> bool {
    if args.iter().all(|v| matches!(v, Value::String(_))) {
        return true;
    }
    report(Some(cmd_name), &[("msg", "e_Args_Not_Strings".into())]);
    false
}

/// l_validateArgsWithValue(cmdName, table): last arg may be a number or boolean.
fn l_validate_args_with_value(cmd_name: &str, args: &Args) -> bool {
    let n = args.len();
    let ok = n > 0
        && args[..n - 1].iter().all(|v| matches!(v, Value::String(_)))
        && matches!(args[n - 1], Value::String(_) | Value::Integer(_) | Value::Number(_) | Value::Boolean(_));
    if !ok {
        report(Some(cmd_name), &[("msg", "e_Args_Not_Strings".into())]);
    }
    ok
}

/// l_validateModules(cmdName, ...)
fn l_validate_modules(cmd_name: &str, args: &Args) -> bool {
    let ok = args.iter().all(|v| matches!(v, Value::String(_)) || as_mname(v).is_some());
    if !ok {
        report(Some(cmd_name), &[("msg", "e_Args_Not_Strings".into())]);
    }
    ok
}

fn strs(args: &Args) -> Vec<String> {
    args.iter().map(|v| to_string_opt(v).unwrap_or_default()).collect()
}

fn s_at(args: &Args, i: usize) -> String {
    to_string_opt(&arg(args, i)).unwrap_or_default()
}

// ---- the modulefile functions ----

/// load_module(...) (sandbox name `load`)
pub fn load_module(lua: &Lua, args: Args) -> Result<Args> {
    let Some((a, slots)) = l_build_check_arg_t("load_module", &LOAD_RULES, &args) else {
        dbg::print(&["empty argT\n"]);
        dbg::fini("load_module");
        return one(Value::Table(lua.create_table()?));
    };
    let b = with_chosen(&a, |mc| mc.load_usr(&build_a(mc.mname_type(), &a, &slots)));
    dbg::fini("load_module");
    bool_table(lua, b)
}

pub fn mgrload(lua: &Lua, args: Args) -> Result<Args> {
    let required = !matches!(arg(&args, 0), Value::Nil | Value::Boolean(false));
    let active = match arg(&args, 1) {
        Value::Table(t) => table_to_ltbl(&t),
        _ => LTbl::new(),
    };
    dbg::start(&["mgrload(", &required.to_string(), ", activeA)"]);
    let status = mcp().mgrload(required, &active);
    dbg::fini("mgrload");
    bool_table(lua, status)
}

pub fn load_any(lua: &Lua, args: Args) -> Result<Args> {
    let Some((a, slots)) = l_build_check_arg_t("load_any", &LOAD_RULES, &args) else {
        dbg::fini("load_any");
        return one(Value::Table(lua.create_table()?));
    };
    let mc = mcp();
    let b = mc.load_any(&build_a(mc.mname_type(), &a, &slots));
    dbg::fini("load_any");
    bool_table(lua, b)
}

pub fn try_load(lua: &Lua, args: Args) -> Result<Args> {
    let Some((a, slots)) = l_build_check_arg_t("try_load", &LOAD_RULES, &args) else {
        dbg::fini("try_load");
        return one(Value::Table(lua.create_table()?));
    };
    let b = with_chosen(&a, |mc| mc.try_load(&build_a(mc.mname_type(), &a, &slots)));
    dbg::fini("try_load");
    bool_table(lua, b)
}

/// try_add = try_load (sandbox.lua)
pub fn try_add(lua: &Lua, args: Args) -> Result<Args> {
    try_load(lua, args)
}

/// unload_usr_internal(mA, force)
pub fn unload_usr_internal(m_a: &[MRef], force: bool) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["unload_usr_internal(mA={", &main_control::m_a_list(m_a), "},force=", &force.to_string(), ")"]);
    }
    crate::mrc::MRC::set_display_mode("all");
    mcp_stack_push(mcp());
    set_mcp(main_control::build("unload", None));
    let mc = mcp();
    let b = main_control::unload_usr(&*mc, m_a, force);
    set_mcp(mcp_stack_pop());
    dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
    dbg::fini("unload_usr_internal");
    b
}

/// unload_internal(mA)
pub fn unload_internal(m_a: &[MRef]) -> Vec<bool> {
    if dbg::active() {
        dbg::start(&["unload_internal(mA={", &main_control::m_a_list(m_a), "})"]);
    }
    crate::mrc::MRC::set_display_mode("all");
    let cur = mcp();
    mcp_stack_push(cur.clone());
    set_mcp(cur.build_unload().unwrap_or(cur));
    let b = mcp().unload(m_a);
    set_mcp(mcp_stack_pop());
    dbg::print(&["Setting mcp to ", mcp().name(), "\n"]);
    dbg::fini("unload_internal");
    b
}

pub fn unload(lua: &Lua, args: Args) -> Result<Args> {
    let Some((a, slots)) = l_build_check_arg_t("unload", &LOAD_RULES, &args) else {
        dbg::fini("unload");
        return one(Value::Table(lua.create_table()?));
    };
    let b = unload_internal(&build_a("mt", &a, &slots));
    dbg::fini("unload");
    bool_table(lua, b)
}

pub fn always_load(lua: &Lua, args: Args) -> Result<Args> {
    let Some((a, slots)) = l_build_check_arg_t("always_load", &LOAD_RULES, &args) else {
        dbg::fini("always_load");
        return one(Value::Table(lua.create_table()?));
    };
    let b = mcp().always_load(&build_a("load", &a, &slots));
    dbg::fini("always_load");
    bool_table(lua, b)
}

pub fn always_unload(lua: &Lua, args: Args) -> Result<Args> {
    dbg_args("always_unload", &args);
    let b = unload(lua, args);
    dbg::fini("always_unload");
    b
}

/// depends_on / depends_on_any / prereq / prereq_any / conflict: no return value.
fn module_list_call(lua: &Lua, args: &Args, name: &str, s_type: impl Fn(&dyn MainControl) -> String, f: impl Fn(&dyn MainControl, &[MRef]) -> Vec<bool>, empty_on_fail: bool) -> Result<Args> {
    dbg_args(name, args);
    if !l_validate_modules(name, args) {
        return if empty_on_fail { one(Value::Table(lua.create_table()?)) } else { none() };
    }
    let mc = mcp();
    let (a, slots) = pack(name, args);
    f(&*mc, &build_a(&s_type(&*mc), &a, &slots));
    dbg::fini(name);
    none()
}

pub fn depends_on(lua: &Lua, args: Args) -> Result<Args> {
    module_list_call(lua, &args, "depends_on", |mc| mc.mname_type().into(), |mc, m| mc.depends_on(m), true)
}

pub fn depends_on_any(lua: &Lua, args: Args) -> Result<Args> {
    module_list_call(lua, &args, "depends_on_any", |mc| mc.mname_type().into(), |mc, m| mc.depends_on_any(m), true)
}

pub fn prereq(lua: &Lua, args: Args) -> Result<Args> {
    module_list_call(lua, &args, "prereq", |mc| mc.mname_prereq_type().into(), |mc, m| mc.prereq(m), false)
}

pub fn prereq_any(lua: &Lua, args: Args) -> Result<Args> {
    module_list_call(lua, &args, "prereq_any", |mc| mc.mname_prereq_type().into(), |mc, m| mc.prereq_any(m), false)
}

pub fn conflict(lua: &Lua, args: Args) -> Result<Args> {
    module_list_call(lua, &args, "conflict", |_| "mt".into(), |mc, m| mc.conflict(m), false)
}

fn new_mname(lua: &Lua, m: MName) -> Result<Args> {
    one(Value::UserData(mname_userdata(lua, Rc::new(RefCell::new(m)))?))
}

pub fn atleast(lua: &Lua, args: Args) -> Result<Args> {
    let (m, is) = (s_at(&args, 0), to_string_opt(&arg(&args, 1)));
    dbg::start(&["atleast(", &m, ", ", is.as_deref().unwrap_or("nil"), ")"]);
    let mname = MName::new("load", &m, Some("atleast"), is.as_deref(), None);
    dbg::fini("atleast");
    new_mname(lua, mname)
}

pub fn atmost(lua: &Lua, args: Args) -> Result<Args> {
    let (m, ie) = (s_at(&args, 0), to_string_opt(&arg(&args, 1)));
    dbg::start(&["atmost(", &m, ", ", ie.as_deref().unwrap_or("nil"), ")"]);
    let mname = MName::new("load", &m, Some("atmost"), None, ie.as_deref());
    dbg::fini("atmost");
    new_mname(lua, mname)
}

pub fn between(lua: &Lua, args: Args) -> Result<Args> {
    let (m, is, ie) = (s_at(&args, 0), to_string_opt(&arg(&args, 1)), to_string_opt(&arg(&args, 2)));
    dbg::start(&["between(\"", &m, "\",\"", is.as_deref().unwrap_or("nil"), "\",\"", ie.as_deref().unwrap_or("nil"), "\")"]);
    let mname = MName::new("load", &m, Some("between"), is.as_deref(), ie.as_deref());
    dbg::fini("between");
    new_mname(lua, mname)
}

pub fn latest(lua: &Lua, args: Args) -> Result<Args> {
    let m = s_at(&args, 0);
    dbg::start(&["latest(", &m, ")"]);
    let mname = MName::new("load", &m, Some("latest"), None, None);
    dbg::fini("latest");
    new_mname(lua, mname)
}

/// prepend_path / append_path / remove_path: act only when argT[2] is set.
fn path_call(args: &Args, name: &str, r: &Rules, f: fn(&dyn MainControl, &ArgT)) -> Result<Args> {
    let Some((a, _)) = l_build_check_arg_t(name, r, args) else {
        dbg::fini(name);
        return none();
    };
    with_chosen(&a, |mc| {
        if a.pos.get(1).cloned().flatten().is_some_and(|v| v.truthy()) {
            f(mc, &a);
        }
    });
    dbg::fini(name);
    none()
}

pub fn prepend_path(_lua: &Lua, args: Args) -> Result<Args> {
    path_call(&args, "prepend_path", &PREPEND_RULES, |mc, a| mc.prepend_path(a))
}

pub fn append_path(_lua: &Lua, args: Args) -> Result<Args> {
    path_call(&args, "append_path", &PREPEND_RULES, |mc, a| mc.append_path(a))
}

pub fn remove_path(_lua: &Lua, args: Args) -> Result<Args> {
    path_call(&args, "remove_path", &REMOVE_RULES, |mc, a| mc.remove_path(a))
}

fn env_call(args: &Args, name: &str, r: &Rules, f: fn(&dyn MainControl, &ArgT)) -> Result<Args> {
    let Some((a, _)) = l_build_check_arg_t(name, r, args) else {
        dbg::fini(name);
        return none();
    };
    // Lua MC_Spider:setenv/pushenv call posix.setenv(name, value), which raises for a
    // boolean value between mcpStack:push and :pop. The pop is skipped, so mcp stays
    // MC_Spider (later reports become warnings, as in Lmod).
    if matches!(a.pos.get(1), Some(Some(LVal::Bool(_)))) && l_chose_mcp(&a).name() == "MC_Spider" {
        mcp_stack_push(mcp());
        set_mcp(l_chose_mcp(&a));
        return Err(crate::lua::bridge::lua_error("bad argument #2 to 'setenv' (string expected, got boolean)"));
    }
    with_chosen(&a, |mc| f(mc, &a));
    dbg::fini(name);
    none()
}

pub fn pushenv(_lua: &Lua, args: Args) -> Result<Args> {
    env_call(&args, "pushenv", &PUSHENV_RULES, |mc, a| mc.pushenv(a))
}

pub fn setenv(_lua: &Lua, args: Args) -> Result<Args> {
    env_call(&args, "setenv", &SETENV_RULES, |mc, a| mc.setenv(a))
}

pub fn unsetenv(_lua: &Lua, args: Args) -> Result<Args> {
    env_call(&args, "unsetenv", &UNSETENV_RULES, |mc, a| mc.unsetenv(a))
}

pub fn execute(_lua: &Lua, args: Args) -> Result<Args> {
    dbg::start(&["execute(...)"]);
    let ok = match arg(&args, 0) {
        Value::Table(t) => !matches!(t.get::<_, Value>("cmd")?, Value::Nil | Value::Boolean(false)) && matches!(t.get::<_, Value>("modeA")?, Value::Table(_)),
        _ => false,
    };
    if !ok {
        report(None, &[("msg", "e_Execute_Msg".into())]);
        return none();
    }
    let (a, _) = l_build_arg_table_raw("execute", &args);
    mcp().execute(&a);
    dbg::fini("execute");
    none()
}

/// The table argument as an ArgT, without the modeA/kind defaults.
fn l_build_arg_table_raw(cmd_name: &str, args: &Args) -> (ArgT, MNameSlots) {
    let mut a = ArgT { cmd_name: cmd_name.into(), ..Default::default() };
    if let Value::Table(t) = arg(args, 0) {
        for (k, v) in table_to_ltbl(&t) {
            match k {
                LKey::Int(i) if i >= 1 => {
                    let i = i as usize;
                    if a.pos.len() < i {
                        a.pos.resize(i, None);
                    }
                    a.pos[i - 1] = Some(v);
                }
                k => {
                    a.named.insert(k, v);
                }
            }
        }
    }
    (a, Vec::new())
}

pub fn family(_lua: &Lua, args: Args) -> Result<Args> {
    let name = arg(&args, 0);
    dbg::start(&["family(", &to_string_opt(&name).unwrap_or_default(), ")"]);
    if !l_validate_string_args("family", &[name]) {
        return none();
    }
    mcp().family(&s_at(&args, 0));
    dbg::fini("family");
    none()
}

pub fn loaded_modules(lua: &Lua, _args: Args) -> Result<Args> {
    dbg::start(&["loaded_modules()"]);
    let a = main_control::loaded_modules(&*mcp());
    dbg::fini("loaded_modules");
    one(Value::Table(ltbl_to_table(lua, &array(a.iter().map(|e| LVal::Tbl(e.to_ltbl()))))?))
}

pub fn inherit(_lua: &Lua, args: Args) -> Result<Args> {
    dbg_args("inherit", &args);
    mcp().inherit();
    dbg::fini("inherit");
    none()
}

pub fn mode(lua: &Lua, _args: Args) -> Result<Args> {
    one(lstr(lua, &mcp().mode())?)
}

pub fn have_dynamic_mpath(_lua: &Lua, _args: Args) -> Result<Args> {
    dbg::start(&["haveDynamicMPATH()"]);
    mcp().have_dynamic_mpath();
    dbg::fini("haveDynamicMPATH");
    none()
}

pub fn is_spider(_lua: &Lua, _args: Args) -> Result<Args> {
    dbg::start(&["is_spider()"]);
    let b = mcp().is_spider();
    dbg::fini("is_spider");
    one(Value::Boolean(b))
}

pub fn isloaded(_lua: &Lua, args: Args) -> Result<Args> {
    let m = arg(&args, 0);
    dbg::start(&["isloaded(", &to_string_opt(&m).unwrap_or_default(), ")"]);
    if !l_validate_string_args("isloaded", &[m]) {
        return one(Value::Boolean(false));
    }
    let mut mname = MName::new("mt", &s_at(&args, 0), None, None, None);
    dbg::fini("isloaded");
    one(Value::Boolean(mname.isloaded()))
}

pub fn is_avail(lua: &Lua, args: Args) -> Result<Args> {
    let m = arg(&args, 0);
    dbg::start(&["isAvail(", &to_string_opt(&m).unwrap_or_default(), ")"]);
    if !l_validate_string_args("isAvail", &[m]) {
        return one(Value::Boolean(false));
    }
    let mut mname = MName::new("load", &s_at(&args, 0), None, None, None);
    dbg::fini("isAvail");
    match mname.valid() {
        Some(f) => one(lstr(lua, &f)?),
        None => one(Value::Boolean(false)),
    }
}

pub fn export_shell_function(_lua: &Lua, args: Args) -> Result<Args> {
    let f = arg(&args, 0);
    dbg::start(&["export_shell_function(", &to_string_opt(&f).unwrap_or_default(), ")"]);
    if !l_validate_string_args("export_shell_function", &[f]) {
        return one(Value::Boolean(false));
    }
    mcp().export_shell_function(&s_at(&args, 0));
    dbg::fini("export_shell_function");
    none()
}

pub fn my_file_name(lua: &Lua, _args: Args) -> Result<Args> {
    one(opt_str(lua, mcp().my_file_name())?)
}

pub fn my_module_full_name(lua: &Lua, _args: Args) -> Result<Args> {
    one(opt_str(lua, mcp().my_module_full_name())?)
}

pub fn my_module_name(lua: &Lua, _args: Args) -> Result<Args> {
    one(opt_str(lua, mcp().my_module_name())?)
}

pub fn my_module_usr_name(lua: &Lua, _args: Args) -> Result<Args> {
    one(opt_str(lua, mcp().my_module_usr_name())?)
}

pub fn my_module_usr_and_alias_name(lua: &Lua, _args: Args) -> Result<Args> {
    let (a, b) = mcp().my_module_usr_and_alias_name();
    Ok(Variadic::from_iter([opt_str(lua, a)?, opt_str(lua, b)?]))
}

pub fn my_module_full_name_and_alias(lua: &Lua, _args: Args) -> Result<Args> {
    let (a, b) = mcp().my_module_full_name_and_alias();
    Ok(Variadic::from_iter([opt_str(lua, a)?, opt_str(lua, b)?]))
}

pub fn my_module_version(lua: &Lua, _args: Args) -> Result<Args> {
    // FrameStk:version() returns false (not nil) when there is no version.
    match mcp().my_module_version() {
        Some(v) => one(lstr(lua, &v)?),
        None => one(Value::Boolean(false)),
    }
}

pub fn is_pending(_lua: &Lua, args: Args) -> Result<Args> {
    if !l_validate_string_args("isPending", &[arg(&args, 0)]) {
        return one(Value::Boolean(false));
    }
    let mut mname = MName::new("mt", &s_at(&args, 0), None, None, None);
    one(Value::Boolean(mname.is_pending()))
}

/// The message table of LmodError/LmodWarning/... (see the module doc).
fn msg_tbl(args: &Args) -> LTbl {
    match (args.len(), arg(args, 0)) {
        (1, Value::Table(t)) => table_to_ltbl(&t),
        _ => array(args.iter().map(|v| LVal::Str(to_string_opt(v).unwrap_or_else(|| "nil".into())))),
    }
}

pub fn lmod_error(_lua: &Lua, args: Args) -> Result<Args> {
    mcp().error(&msg_tbl(&args));
    none()
}

pub fn lmod_warning(_lua: &Lua, args: Args) -> Result<Args> {
    mcp().warning(&msg_tbl(&args));
    none()
}

pub fn lmod_message(_lua: &Lua, args: Args) -> Result<Args> {
    mcp().message(&msg_tbl(&args));
    none()
}

pub fn lmod_msg_raw(_lua: &Lua, args: Args) -> Result<Args> {
    mcp().msg_raw(&msg_tbl(&args));
    none()
}

/// LmodSystemError(...) = MainControl:error(...) (the base, not the mode's).
pub fn lmod_system_error(_lua: &Lua, args: Args) -> Result<Args> {
    main_control::error(&*mcp(), &msg_tbl(&args));
    none()
}

pub fn lmod_version(lua: &Lua, _args: Args) -> Result<Args> {
    one(lstr(lua, crate::version::tag())?)
}

pub fn my_shell_name(lua: &Lua, _args: Args) -> Result<Args> {
    one(lstr(lua, &main_control::my_shell_name(&*mcp()))?)
}

pub fn my_shell_type(lua: &Lua, _args: Args) -> Result<Args> {
    one(lstr(lua, &main_control::my_shell_type(&*mcp()))?)
}

fn str_args_call(args: &Args, name: &str, f: impl FnOnce(&dyn MainControl, Vec<String>)) -> Result<Args> {
    dbg_args(name, args);
    if !l_validate_string_args(name, args) {
        return none();
    }
    f(&*mcp(), strs(args));
    dbg::fini(name);
    none()
}

pub fn whatis(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "whatis", |mc, a| mc.whatis(a.first().map(String::as_str).unwrap_or_default()))
}

pub fn help(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "help", |mc, a| mc.help(&a))
}

pub fn extensions(lua: &Lua, args: Args) -> Result<Args> {
    dbg_args("extensions", &args);
    if !l_validate_string_args("extensions", &args) {
        return one(Value::Table(lua.create_table()?));
    }
    mcp().extensions(&strs(&args));
    dbg::fini("extensions");
    none()
}

pub fn user_in_groups(_lua: &Lua, args: Args) -> Result<Args> {
    dbg::start(&["userInGroups(...)"]);
    if !l_validate_string_args("userInGroups", &args) {
        return none();
    }
    let b = mcp().user_in_groups(&strs(&args));
    dbg::fini("userInGroups");
    one(Value::Boolean(b))
}

/// userInGroup = userInGroups
pub fn user_in_group(lua: &Lua, args: Args) -> Result<Args> {
    user_in_groups(lua, args)
}

pub fn convert_to_canonical(lua: &Lua, args: Args) -> Result<Args> {
    if !l_validate_string_args("convertToCanonical", &[arg(&args, 0)]) {
        return none();
    }
    one(lstr(lua, &crate::parse_version::parse_version(&s_at(&args, 0)))?)
}

pub fn set_alias(_lua: &Lua, args: Args) -> Result<Args> {
    dbg_args("set_alias", &args);
    if !l_validate_args_with_value("set_alias", &args) {
        return none();
    }
    mcp().set_alias(&s_at(&args, 0), &s_at(&args, 1));
    dbg::fini("set_alias");
    none()
}

pub fn unset_alias(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "unset_alias", |mc, a| mc.unset_alias(a.first().map(String::as_str).unwrap_or_default(), a.get(1).map(String::as_str).unwrap_or_default()))
}

fn a3(a: &[String], i: usize) -> &str {
    a.get(i).map(String::as_str).unwrap_or_default()
}

pub fn set_shell_function(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "set_shell_function", |mc, a| mc.set_shell_function(a3(&a, 0), a3(&a, 1), a3(&a, 2)))
}

pub fn unset_shell_function(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "unset_shell_function", |mc, a| mc.unset_shell_function(a3(&a, 0), a3(&a, 1), a3(&a, 2)))
}

pub fn add_property(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "add_property", |mc, a| mc.add_property(a3(&a, 0), a3(&a, 1)))
}

pub fn remove_property(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "remove_property", |mc, a| mc.remove_property(a3(&a, 0), a3(&a, 1)))
}

/// hierarchyA(pkgName, levels)
pub fn hierarchy_a_vec(pkg_name: &str, levels: i64) -> Vec<String> {
    use crate::tools::file_ops::path_regularize;
    let mut fname = gsub(&mcp().my_file_name().unwrap_or_default(), "%.lua$", "");
    if levels < 1 {
        return Vec::new();
    }
    // Lua passes gsub's count as path_regularize's `full` arg (0 is true).
    let pkg_name = path_regularize(&gsub(pkg_name, "%.lua$", ""), true);
    if let Some((i, j, _)) = find(&fname, &pkg_name, 1, true) {
        if j == fname.len() {
            fname = fname[..i - 1].to_string();
        }
    }
    let fname = path_regularize(&fname, false);
    let num_entries = pkg_name.matches('/').count() + 1;
    let a = split(&fname, "/");
    let mut n = a.len() as i64;
    let mut b = Vec::new();
    for _ in 0..levels {
        let bb: Vec<&str> = (1..=num_entries as i64).filter_map(|ja| usize::try_from(n - num_entries as i64 + ja - 1).ok().and_then(|i| a.get(i)).map(String::as_str)).collect();
        b.push(bb.join("/"));
        n -= num_entries as i64;
    }
    b
}

pub fn hierarchy_a(lua: &Lua, args: Args) -> Result<Args> {
    let levels = match arg(&args, 1) {
        Value::Integer(i) => i,
        Value::Number(n) => n as i64,
        v => to_string_opt(&v).and_then(|s| s.parse().ok()).unwrap_or(0),
    };
    let b = hierarchy_a_vec(&s_at(&args, 0), levels);
    one(Value::Table(ltbl_to_table(lua, &array(b.into_iter().map(LVal::Str)))?))
}

/// moduleStackTraceBack(msg)
pub fn module_stack_trace_back(msg: Option<&str>) -> String {
    use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
    let frame_stk = crate::frame_stk::FrameStk::singleton();
    if frame_stk.borrow().empty() {
        return String::new();
    }
    let msg = msg.unwrap_or("While processing the following module(s):\n");
    let mut aa = vec![
        vec!["  ".to_string(), "Module fullname".into(), "Module Filename".into()],
        vec!["  ".to_string(), "---------------".into(), "---------------".into()],
    ];
    let trace = frame_stk.borrow().trace_back();
    for m in trace {
        let mut m = m.borrow_mut();
        aa.push(vec!["  ".into(), m.full_name().unwrap_or_default(), m.fn_().unwrap_or_default()]);
    }
    let bt = BeautifulTbl::new(BeautifulTblArgs { tbl: aa, ..Default::default() });
    format!("{msg}{}", bt.build_tbl())
}

pub fn module_stack_trace_back_lua(lua: &Lua, args: Args) -> Result<Args> {
    one(lstr(lua, &module_stack_trace_back(to_string_opt(&arg(&args, 0)).as_deref()))?)
}

pub fn require_full_name(_lua: &Lua, _args: Args) -> Result<Args> {
    let mc = mcp();
    if mc.my_module_usr_name() != mc.my_module_full_name() {
        let t = crate::tools::i18n::msg_args(&[
            ("msg", "e_RequireFullName".into()),
            ("sn", mc.my_module_name().unwrap_or_default().into()),
            ("fullName", mc.my_module_full_name().unwrap_or_default().into()),
        ]);
        mc.error(&t);
    }
    none()
}

/// LmodErrorExit(msg): write msg (unless quiet), store it base64 in
/// __LMOD_LAST_ERROR through the shell, report failure and exit 1.
pub fn lmod_error_exit(msg: Option<&str>) -> ! {
    use std::io::Write;
    let sh = crate::shells::base_shell::shell();
    if let Some(msg) = msg {
        let b64 = crate::tools::base64::encode64(msg);
        if !crate::utils::quiet() {
            let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(msg));
        }
        let n = crate::utils::last_error_var_name();
        let mut v = crate::var::Var::new(n, None, false, None);
        v.set(Some(&b64));
        let mut var_t = crate::shells::base_shell::VarT::new();
        var_t.insert(n.to_string(), Rc::new(RefCell::new(v)));
        sh.expand(&var_t);
    }
    sh.report_failure();
    crate::utils::os_exit(1)
}

pub fn color_banner(_lua: &Lua, args: Args) -> Result<Args> {
    mcp().color_banner(to_string_opt(&arg(&args, 0)).as_deref());
    none()
}

pub fn source_sh(_lua: &Lua, args: Args) -> Result<Args> {
    str_args_call(&args, "source_sh", |mc, a| mc.source_sh(a3(&a, 0), a3(&a, 1)))
}

pub fn complete(_lua: &Lua, args: Args) -> Result<Args> {
    dbg::start(&["complete(shellName, cmd, args)"]);
    let a3v = [arg(&args, 0), arg(&args, 1), arg(&args, 2)];
    if !l_validate_string_args("complete", &a3v) {
        return none();
    }
    mcp().complete(&trim(&s_at(&args, 0)).to_lowercase(), &trim(&s_at(&args, 1)).to_lowercase(), &s_at(&args, 2));
    dbg::fini("complete");
    none()
}

pub fn uncomplete(_lua: &Lua, args: Args) -> Result<Args> {
    dbg::start(&["uncomplete(shellName, cmd, args)"]);
    let a3v = [arg(&args, 0), arg(&args, 1), arg(&args, 2)];
    if !l_validate_string_args("uncomplete", &a3v) {
        return none();
    }
    mcp().uncomplete(&s_at(&args, 0).to_lowercase(), &s_at(&args, 1), &s_at(&args, 2));
    dbg::fini("uncomplete");
    none()
}

/// LmodBreak(msg): MC_Load and MC_MgrLoad use MainControl.LmodBreak, which
/// ends with `error({code="LmodBreak"})`; the other modes are quiet.
pub fn lmod_break(_lua: &Lua, args: Args) -> Result<Args> {
    let msg = arg(&args, 0);
    dbg::start(&["LmodBreak(", &to_string_opt(&msg).unwrap_or_default(), ")"]);
    if !(matches!(msg, Value::Nil) || l_validate_string_args("LmodBreak", &[msg.clone()])) {
        return none();
    }
    let mc = mcp();
    mc.lmod_break(to_string_opt(&msg).as_deref());
    if matches!(mc.name(), "MC_Load" | "MC_MgrLoad") {
        crate::load_module_file::set_lmod_break();
        return Err(crate::lua::bridge::lua_error("LmodBreak"));
    }
    dbg::fini("LmodBreak");
    none()
}

pub fn purge(_lua: &Lua, args: Args) -> Result<Args> {
    let force = match arg(&args, 0) {
        Value::Table(t) => !matches!(t.get::<_, Value>("force")?, Value::Nil | Value::Boolean(false)),
        _ => false,
    };
    dbg::start(&["purge{force=", &force.to_string(), "}"]);
    mcp().purge(force);
    dbg::fini("purge");
    none()
}

pub fn protected_getenv(lua: &Lua, args: Args) -> Result<Args> {
    let Value::Table(t) = arg(&args, 0) else { return Err(crate::lua::bridge::lua_error("protected_getenv: table expected")) };
    let name = to_string_opt(&t.get::<_, Value>(1)?).unwrap_or_default();
    if let Ok(r) = crate::tools::bytes::var(&name) {
        return one(lstr(lua, &r)?);
    }
    let default_v = to_string_opt(&t.get::<_, Value>(2)?).unwrap_or_else(|| format!("${name}"));
    let mut mode_a: Vec<String> = match t.get::<_, Value>("modeA")? {
        Value::Table(m) => table_to_ltbl(&m).values().map(LVal::to_lua_string).collect(),
        _ => Vec::new(),
    };
    if mode_a.is_empty() {
        mode_a = vec!["show".into(), "checkSyntax".into()];
    }
    let my_mode = mcp().mode();
    if mode_a.contains(&my_mode) {
        return one(lstr(lua, &default_v)?);
    }
    one(Value::Nil)
}

pub fn subprocess(lua: &Lua, args: Args) -> Result<Args> {
    let cmd = s_at(&args, 0);
    dbg::start(&["subprocess(", &cmd, ")"]);
    match std::process::Command::new("/bin/sh").arg("-c").arg(&cmd).stderr(std::process::Stdio::inherit()).output() {
        Ok(o) => one(lstr(lua, &crate::tools::bytes::decode(&o.stdout))?),
        Err(_) => one(Value::Nil),
    }
}

pub fn capture(lua: &Lua, args: Args) -> Result<Args> {
    let env_t = match arg(&args, 1) {
        Value::Table(t) => Some(
            t.raw_pairs()?
                .into_iter()
                .filter_map(|(k, v)| Some((to_string_opt(&k)?, if matches!(v, Value::Boolean(false)) { None } else { to_string_opt(&v) })))
                .collect(),
        ),
        _ => None,
    };
    let (out, ok) = crate::tools::capture::capture(&s_at(&args, 0), env_t.as_ref());
    Ok(Variadic::from_iter([lstr(lua, &out)?, Value::Boolean(ok)]))
}

pub fn uuid_string(lua: &Lua, args: Args) -> Result<Args> {
    let e = match arg(&args, 0) {
        Value::Integer(i) => i as f64,
        Value::Number(n) => n,
        _ => crate::utils::epoch(),
    };
    one(lstr(lua, &crate::utils::uuid_string(e))?)
}

pub fn my_config(lua: &Lua, args: Args) -> Result<Args> {
    match crate::my_config::my_config(&s_at(&args, 0)) {
        Some(v) => one(crate::lua::bridge::from_lval(lua, &v)?),
        None => one(Value::Nil),
    }
}

pub fn colorize(lua: &Lua, args: Args) -> Result<Args> {
    let color = to_string_opt(&arg(&args, 0));
    let s: String = args.iter().skip(1).filter_map(to_string_opt).collect();
    one(lstr(lua, &crate::colorize::colorize(color.as_deref(), &s))?)
}

// Names on the left are the sandbox_env keys from src/sandbox.lua.
/// (name in sandbox_env, function). Order follows src/sandbox.lua.
pub const MODFUNCS: &[(&str, ModFn)] = &[
    ("load", load_module), ("load_any", load_any), ("try_load", try_load),
    ("try_add", try_add), ("mgrload", mgrload), ("unload", unload),
    ("always_load", always_load), ("depends_on", depends_on),
    ("depends_on_any", depends_on_any), ("atleast", atleast), ("atmost", atmost),
    ("between", between), ("latest", latest), ("prepend_path", prepend_path),
    ("append_path", append_path), ("remove_path", remove_path), ("setenv", setenv),
    ("pushenv", pushenv), ("unsetenv", unsetenv), ("add_property", add_property),
    ("remove_property", remove_property), ("set_alias", set_alias),
    ("unset_alias", unset_alias), ("set_shell_function", set_shell_function),
    ("unset_shell_function", unset_shell_function), ("prereq", prereq),
    ("prereq_any", prereq_any), ("conflict", conflict), ("family", family),
    ("inherit", inherit), ("whatis", whatis), ("help", help),
    ("extensions", extensions), ("source_sh", source_sh), ("complete", complete),
    ("uncomplete", uncomplete), ("export_shell_function", export_shell_function),
    ("purge", purge), ("haveDynamicMPATH", have_dynamic_mpath),
    ("LmodBreak", lmod_break), ("LmodMsgRaw", lmod_msg_raw), ("LmodError", lmod_error),
    ("LmodMessage", lmod_message), ("LmodVersion", lmod_version),
    ("LmodWarning", lmod_warning), ("LmodSystemError", lmod_system_error),
    ("convertToCanonical", convert_to_canonical), ("hierarchyA", hierarchy_a),
    ("isPending", is_pending), ("isloaded", isloaded), ("isAvail", is_avail),
    ("loaded_modules", loaded_modules), ("mode", mode),
    ("moduleStackTraceBack", module_stack_trace_back_lua), ("myConfig", my_config),
    ("myFileName", my_file_name), ("myModuleFullName", my_module_full_name),
    ("myModuleName", my_module_name), ("myModuleUsrName", my_module_usr_name),
    ("myModuleUsrAndAliasName", my_module_usr_and_alias_name),
    ("myModuleFullNameAndAlias", my_module_full_name_and_alias),
    ("myModuleVersion", my_module_version), ("myShellName", my_shell_name),
    ("myShellType", my_shell_type), ("protected_getenv", protected_getenv),
    ("requireFullName", require_full_name), ("userInGroup", user_in_group),
    ("userInGroups", user_in_groups), ("colorize", colorize),
    ("color_banner", color_banner), ("is_spider", is_spider),
    ("always_unload", always_unload), ("subprocess", subprocess),
    ("capture", capture), ("UUIDString", uuid_string), ("execute", execute),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn args(lua: &Lua, code: &str) -> Args {
        lua.load(code).eval::<Args>().unwrap()
    }

    #[test]
    fn name_check_matches_lua() {
        // Lua: find("^[a-zA-Z_][a-zA-Z0-9_]*") end == len for FOO,_a1,1A,A-B,"" -> true true false false false
        let ok: Vec<bool> = ["FOO", "_a1", "1A", "A-B", ""].iter().map(|n| l_valid_name_ck(Some(&LVal::from(*n))).0).collect();
        assert_eq!(ok, [true, true, false, false, false]);
        assert_eq!(l_valid_name_ck(Some(&LVal::Int(1))), (false, "string"));
        assert!(l_string_value_ck(Some(&LVal::Bool(true))).0 && !l_string_ck(Some(&LVal::Int(1))).0);
    }

    #[test]
    fn build_arg_table_like_lua() {
        let lua = Lua::new();
        // Array form: modeA = {"normal"}, kind = "Array", n counts trailing nils.
        let (a, _) = l_build_arg_table("setenv", &args(&lua, r#"return " FOO ", "1", nil"#));
        assert_eq!(a.pos.len(), 3);
        assert_eq!(a.get("kind"), Some(&LVal::from("Array")));
        assert_eq!(a.mode_a(), ["normal"]);
        // Table form: mode -> modeA, extra keys kept, n = #t.
        let (mut t, _) = l_build_arg_table("prepend_path", &args(&lua, r#"return {"PATH", "::/a::/b::", ":", mode={"load"}, priority="10"}"#));
        assert_eq!(t.mode_a(), ["load"]);
        assert!(t.get("mode").is_none() && t.get("kind") == Some(&LVal::from("Table")));
        // l_cleanupPathArgs: Lua gives "/a:/b"
        l_cleanup_path_args(&mut t);
        assert_eq!(t.str(2).as_deref(), Some("/a:/b"));
        assert!(l_priority_ck(&mut t) && t.get("priority") == Some(&LVal::Int(10)));
        // l_delimCk moves argT[3] to delim
        assert!(l_delim_ck(&mut t) && t.pos.len() == 2 && t.get("delim") == Some(&LVal::from(":")));
        assert!(l_mode_ck(&mut t));
        let s = crate::utils::show_cmd_tbl("prepend_path", &t);
        assert!(s.starts_with("prepend_path{\"PATH\",\"/a:/b\""), "{s}");
    }

    #[test]
    fn hierarchy_helpers() {
        // trim keeps argT[1] untrimmed in l_cleanupPathArgs (only the path changes)
        let mut a = ArgT { pos: vec![Some(" PATH ".into()), Some(" /x ".into())], ..Default::default() };
        l_cleanup_path_args(&mut a);
        assert_eq!(a.str(1).as_deref(), Some(" PATH "));
        assert_eq!(a.str(2).as_deref(), Some("/x"));
    }
}
