//! Port of src/mrc_funcs.lua.
//!
//! Functions callable inside .modulerc.lua files. Each appends entries to
//! ModA (thread-local here; mrc_load resets and takes it).

use crate::lua::bridge::{arg, lua_error, ret, table_to_ltbl};
use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::modfuncs::ModFn;
use crate::tools::i18n::msg_args;
use omnilua::{Lua, Result, Value, Variadic};
use std::cell::RefCell;

thread_local! {
    static MOD_A: RefCell<Vec<LTbl>> = const { RefCell::new(Vec::new()) };
}

/// (name in mrc_sandbox_env, function).
pub const MRC_FUNCS: &[(&str, ModFn)] = &[
    ("module_version", module_version),
    ("module_alias", module_alias),
    ("module_virtual", module_virtual),
    ("hide_version", hide_version),
    ("hide_modulefile", hide_modulefile),
    ("hide", hide),
    ("hideRegex", hide_regex),
    ("forbid", forbid),
    ("forbidRegex", forbid_regex),
];

/// `ModA = {}` (start of mrc_load).
pub fn reset_mod_a() {
    MOD_A.with(|m| m.borrow_mut().clear());
}

/// Return ModA and leave it empty.
pub fn take_mod_a() -> Vec<LTbl> {
    MOD_A.with(|m| std::mem::take(&mut *m.borrow_mut()))
}

/// `ModA[#ModA+1] = entry`
pub(crate) fn push_mod_a(entry: LTbl) {
    MOD_A.with(|m| m.borrow_mut().push(entry));
}

fn tbl(kv: Vec<(&str, LVal)>) -> LTbl {
    kv.into_iter().map(|(k, v)| (LKey::from(k), v)).collect()
}

fn s(v: &Value) -> LVal {
    LVal::Str(crate::lua::bridge::to_string_opt(v).unwrap_or_default())
}

/// l_validateStringArgs(cmdName, ...)
fn validate_string_args(cmd_name: &str, args: &[Value]) -> bool {
    if args.iter().all(|v| matches!(v, Value::String(_))) {
        return true;
    }
    let fn_ = crate::mrc_load::my_mrc_file().map_or(LVal::Bool(false), LVal::Str);
    crate::main_control::mcp().report(&msg_args(&[("msg", "e_Args_Not_Strings".into()), ("fn", fn_), ("cmdName", cmd_name.into())]));
    false
}

/// module_version("module_name","v1","v2"...)
pub fn module_version(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    let mut all: Vec<Value> = args.iter().cloned().collect();
    if all.is_empty() {
        all.push(Value::Nil);
    }
    if validate_string_args("module_version", &all) {
        push_mod_a(tbl(vec![
            ("action", "module_version".into()),
            ("module_name", s(&all[0])),
            ("module_versionA", LVal::Tbl(array(all[1..].iter().map(s)))),
        ]));
    }
    ret(vec![])
}

/// module_alias / module_virtual: {action, name, mfile}
fn name_mfile(action: &str, cmd_name: &str, args: &Variadic<Value>) -> Result<Variadic<Value>> {
    let (name, mfile) = (arg(args, 0), arg(args, 1));
    if validate_string_args(cmd_name, &[name.clone(), mfile.clone()]) {
        push_mod_a(tbl(vec![("action", action.into()), ("name", s(&name)), ("mfile", s(&mfile))]));
    }
    ret(vec![])
}

/// module_alias("name","modulefile")
pub fn module_alias(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    // Lmod reports this one as "module_version".
    name_mfile("module_alias", "module_version", &args)
}

/// module_virtual("name","modulefile")
pub fn module_virtual(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    name_mfile("module_virtual", "module_virtual", &args)
}

fn mfile_only(action: &str, args: &Variadic<Value>) -> Result<Variadic<Value>> {
    let full = arg(args, 0);
    if validate_string_args(action, std::slice::from_ref(&full)) {
        push_mod_a(tbl(vec![("action", action.into()), ("mfile", s(&full))]));
    }
    ret(vec![])
}

/// hide_version("full_module_version")
pub fn hide_version(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    mfile_only("hide_version", &args)
}

/// hide_modulefile("/path/to/modulefile")
pub fn hide_modulefile(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    mfile_only("hide_modulefile", &args)
}

/// One rulesT entry: (key, kind, choiceT).
type Rule = (&'static str, &'static str, &'static [&'static str]);

const HIDE_RULES_T: &[Rule] = &[
    ("action", "string", &["hide", "hideRegex"]),
    ("nameA", "stringArray", &[]),
    ("userA", "stringArray", &[]),
    ("groupA", "stringArray", &[]),
    ("notUserA", "stringArray", &[]),
    ("notGroupA", "stringArray", &[]),
    ("after", "string", &[]),
    ("before", "string", &[]),
    ("kind", "string", &["hard", "soft", "hidden"]),
    ("hidden_loaded", "boolean", &[]),
];

const FORBID_RULES_T: &[Rule] = &[
    ("action", "string", &["forbid", "forbidRegex"]),
    ("nameA", "stringArray", &[]),
    ("userA", "stringArray", &[]),
    ("groupA", "stringArray", &[]),
    ("notUserA", "stringArray", &[]),
    ("notGroupA", "stringArray", &[]),
    ("after", "string", &[]),
    ("before", "string", &[]),
    ("message", "string", &[]),
    ("nearly_message", "string", &[]),
];

/// Lua `type(v)`.
fn lua_type(v: &LVal) -> &'static str {
    match v {
        LVal::Bool(_) => "boolean",
        LVal::Int(_) | LVal::Num(_) => "number",
        LVal::Str(_) => "string",
        LVal::Tbl(_) => "table",
    }
}

fn key_str(k: &LKey) -> String {
    match k {
        LKey::Bool(b) => b.to_string(),
        LKey::Int(i) => i.to_string(),
        LKey::Str(s) => s.clone(),
    }
}

fn lmod_error(kv: &[(&str, LVal)]) {
    crate::main_control::mcp().error(&msg_args(kv));
}

/// l_hide_forbid(function_name, default_kind, argT, rulesT)
fn hide_forbid(function_name: &str, default_kind: Option<&str>, arg_t: Value, rules_t: &[Rule]) -> Result<Variadic<Value>> {
    let Value::Table(t) = arg_t else {
        // Lmod calls `mpc:report{...}` here (a typo), which is a Lua error.
        return Err(lua_error("attempt to index global 'mpc' (a nil value)"));
    };
    let mut arg_t = table_to_ltbl(&t);
    arg_t.insert("action".into(), function_name.into());
    if !arg_t.contains_key(&LKey::from("kind")) {
        if let Some(k) = default_kind {
            arg_t.insert("kind".into(), k.into());
        }
    }

    // Convert t.name to t.nameA if necessary
    match arg_t.remove(&LKey::from("name")) {
        Some(LVal::Str(v)) => {
            arg_t.insert("nameA".into(), LVal::Tbl(array([LVal::Str(v)])));
        }
        Some(LVal::Tbl(v)) => {
            arg_t.insert("nameA".into(), LVal::Tbl(v));
        }
        Some(LVal::Bool(false)) | None => (),
        Some(v) => lmod_error(&[
            ("msg", "e_Unknown_v_type".into()),
            ("func", function_name.into()),
            ("key", "name".into()),
            ("tkind", lua_type(&v).into()),
            ("value", v),
        ]),
    }

    // Check for valid table from site.
    for (k, v) in &arg_t {
        let entry = match k {
            LKey::Str(ks) => rules_t.iter().find(|r| r.0 == ks),
            _ => None,
        };
        let Some(&(_, kind, choice_t)) = entry else {
            lmod_error(&[("msg", "e_Unknown_key".into()), ("key", key_str(k).into()), ("func", function_name.into())]);
            continue;
        };
        let bad = |value: LVal, tkind: &str| {
            lmod_error(&[
                ("msg", "e_Unknown_v_type".into()),
                ("func", function_name.into()),
                ("key", key_str(k).into()),
                ("value", value),
                ("tkind", tkind.into()),
                ("kind", kind.into()),
            ])
        };
        match v {
            LVal::Tbl(a) if kind == "stringArray" => {
                for i in 1..=tbl_len(a) as i64 {
                    let vi = &a[&LKey::Int(i)];
                    if lua_type(vi) != "string" {
                        bad(vi.clone(), lua_type(vi));
                    }
                }
            }
            _ if lua_type(v) != kind => bad(v.clone(), lua_type(v)),
            _ => (),
        }
        if !choice_t.is_empty() && !v.as_str().is_some_and(|s| choice_t.contains(&s)) {
            lmod_error(&[("msg", "e_Unknown_value".into()), ("func", function_name.into()), ("key", key_str(k).into()), ("value", v.clone())]);
        }
    }

    // expand argT.nameA into separate entries in ModA
    // For each entry convert userA -> userT, groupA -> groupT etc.
    let Some(LVal::Tbl(name_a)) = arg_t.get(&LKey::from("nameA")) else {
        return Err(lua_error("attempt to get length of field 'nameA' (a nil value)"));
    };
    for i in 1..=tbl_len(name_a) as i64 {
        let mut entry = LTbl::new();
        entry.insert("name".into(), name_a[&LKey::Int(i)].clone());
        for (k, v) in &arg_t {
            match k {
                LKey::Str(ks) if ks == "nameA" => (),
                LKey::Str(ks) if ks.ends_with('A') => {
                    let mut t = LTbl::new();
                    if let LVal::Tbl(a) = v {
                        for j in 1..=tbl_len(a) as i64 {
                            if let Some(LVal::Str(x)) = a.get(&LKey::Int(j)) {
                                t.insert(LKey::Str(x.clone()), LVal::Bool(true));
                            }
                        }
                    }
                    entry.insert(LKey::Str(format!("{}T", &ks[..ks.len() - 1])), LVal::Tbl(t));
                }
                _ => {
                    entry.insert(k.clone(), v.clone());
                }
            }
        }
        push_mod_a(entry);
    }
    ret(vec![])
}

/// hide{name=..., kind=..., ...}
pub fn hide(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    hide_forbid("hide", Some("hidden"), arg(&args, 0), HIDE_RULES_T)
}

/// hideRegex{name=..., ...}
pub fn hide_regex(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    hide_forbid("hideRegex", None, arg(&args, 0), HIDE_RULES_T)
}

/// forbid{name=..., ...}
pub fn forbid(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    hide_forbid("forbid", None, arg(&args, 0), FORBID_RULES_T)
}

/// forbidRegex{name=..., ...}
pub fn forbid_regex(_lua: &Lua, args: Variadic<Value>) -> Result<Variadic<Value>> {
    hide_forbid("forbidRegex", None, arg(&args, 0), FORBID_RULES_T)
}
