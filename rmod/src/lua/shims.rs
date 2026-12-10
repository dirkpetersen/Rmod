//! Lua-visible shims for Lmod internals, used by site Lua (SitePackage.lua,
//! lmodrc.lua, hook files) and modulefiles: `require("Hook")`,
//! `require("Dbg")`, `require("Cosmic")`, `require("FrameStk")`,
//! `require("MName")`, `require("posix")`, `require("lfs")`, ... plus the
//! global helper functions that Lmod defines (`pathJoin`, `masterTbl`,
//! `i18n`, the modulefile functions, ...).
//!
//! Each shim is a `package.preload` entry backed by Rust; no Lmod Lua source
//! is embedded.

use crate::frame_stk::FrameStk;
use crate::lua::bridge::{arg_str, from_lval, lua_error, ltbl_to_table, to_lval, to_string_opt};
use crate::lval::{LTbl, LVal};
use crate::mname::MName;
use crate::modfuncs::MODFUNCS;
use crate::tools::{cosmic, dbg, file_ops, i18n, string_utils};
use omnilua::{AnyUserData, Function, Lua, Result, Table, UserData, UserDataMethods, Value, Variadic};
use std::cell::RefCell;
use std::rc::Rc;

type Args = Variadic<Value>;

fn func<F>(lua: &Lua, f: F) -> Result<Function>
where
    F: Fn(&Lua, Args) -> Result<Args> + 'static,
{
    lua.create_function(f)
}

fn none() -> Result<Args> {
    Ok(Args::new())
}

fn one(v: Value) -> Result<Args> {
    Ok(Variadic::from_iter([v]))
}

fn s(lua: &Lua, v: &str) -> Result<Value> {
    Ok(Value::String(lua.create_string(crate::tools::bytes::encode(v))?))
}

/// Args that are strings (nil and non-strings skipped), for pathJoin & co.
fn str_args(args: &Args) -> Vec<String> {
    args.iter().filter_map(to_string_opt).collect()
}

/// The first table argument (Lua `dbg.print{...}` or `dbg:print{...}`).
fn table_arg(args: &Args) -> Option<Table> {
    args.iter().find_map(|v| if let Value::Table(t) = v { Some(t.clone()) } else { None })
}

/// Install all shims into the VM globals.
pub fn install(lua: &Lua) -> Result<()> {
    let g = lua.globals();
    install_string_utils(lua)?;

    // Global helpers from tools/fileOps.lua and utils.lua.
    g.set("pathJoin", func(lua, |lua, a| one(s(lua, &file_ops::path_join_w_spaces(&str_args(&a).iter().map(String::as_str).collect::<Vec<_>>()))?))?)?;
    g.set("path_regularize", func(lua, |lua, a| match arg_str(&a, 0) {
        Some(p) => one(s(lua, &file_ops::path_regularize(&p, a.get(1).is_some_and(|v| !matches!(v, Value::Nil | Value::Boolean(false)))))?),
        None => none(),
    })?)?;
    g.set("isDir", func(lua, |_, a| one(Value::Boolean(arg_str(&a, 0).is_some_and(|p| file_ops::is_dir(&p)))))?)?;
    g.set("isFile", func(lua, |_, a| one(Value::Boolean(arg_str(&a, 0).is_some_and(|p| file_ops::is_file(&p)))))?)?;
    g.set("mkdir_recursive", func(lua, |_, a| {
        if let Some(p) = arg_str(&a, 0) {
            file_ops::mkdir_recursive(&p);
        }
        none()
    })?)?;
    for (name, f) in [
        ("dirname", file_ops::dirname as fn(&str) -> String),
        ("extname", file_ops::extname),
        ("removeExt", file_ops::remove_ext),
        ("barefilename", file_ops::barefilename),
    ] {
        g.set(name, func(lua, move |lua, a| one(s(lua, &f(&arg_str(&a, 0).unwrap_or_default()))?))?)?;
    }
    g.set("splitFileName", func(lua, |lua, a| {
        let (d, f) = file_ops::split_file_name(&arg_str(&a, 0).unwrap_or_default());
        Ok(Variadic::from_iter([s(lua, &d)?, s(lua, &f)?]))
    })?)?;
    g.set("realpath", func(lua, |lua, a| match arg_str(&a, 0).and_then(|p| std::fs::canonicalize(crate::tools::bytes::path(p)).ok()) {
        Some(p) => one(s(lua, &crate::tools::bytes::decode_os(&p))?),
        None => none(),
    })?)?;
    g.set("extractVersion", func(lua, |lua, a| {
        match crate::utils::extract_version(&arg_str(&a, 0).unwrap_or_default(), &arg_str(&a, 1).unwrap_or_default()) {
            Some(v) => one(s(lua, &v)?),
            None => one(Value::Boolean(false)),
        }
    })?)?;
    g.set("isDefined", func(lua, |lua, a| {
        let v: Value = lua.globals().raw_get(arg_str(&a, 0).unwrap_or_default())?;
        one(Value::Boolean(!matches!(v, Value::Nil)))
    })?)?;
    g.set("isNotDefined", func(lua, |lua, a| {
        let v: Value = lua.globals().raw_get(arg_str(&a, 0).unwrap_or_default())?;
        one(Value::Boolean(matches!(v, Value::Nil)))
    })?)?;
    g.set("declare", func(lua, |lua, a| {
        let name = arg_str(&a, 0).unwrap_or_default();
        let v = a.get(1).cloned().unwrap_or(Value::Boolean(false));
        lua.globals().raw_set(name, if matches!(v, Value::Nil) { Value::Boolean(false) } else { v })?;
        none()
    })?)?;
    g.set("masterTbl", func(lua, |lua, _| {
        let t = crate::options::master_tbl().borrow().to_ltbl();
        one(Value::Table(ltbl_to_table(lua, &t)?))
    })?)?;
    g.set("serializeTbl", func(lua, |lua, a| serialize_tbl(lua, a))?)?;
    let i18n_f = func(lua, |lua, a| {
        let key = arg_str(&a, 0).unwrap_or_default();
        let data = match a.get(1) {
            Some(Value::Table(t)) => crate::lua::bridge::table_to_ltbl(t),
            _ => LTbl::new(),
        };
        match i18n::i18n(&key, &data) {
            Some(t) => one(s(lua, &t)?),
            None => none(),
        }
    })?;
    g.set("i18n", i18n_f.clone())?;
    g.set("lmod_system_execute", func(lua, |_, a| {
        crate::tools::lmod_system_execute::lmod_system_execute(&arg_str(&a, 0).unwrap_or_default());
        none()
    })?)?;
    // The modulefile functions are globals in Lmod too (SitePackage uses them).
    for (name, f) in MODFUNCS {
        let f = *f;
        // Global `load` stays Lua's builtin; the modfunc is the global `load_module`.
        let name = if *name == "load" { "load_module" } else { *name };
        g.set(name, lua.create_function(move |lua, args: Args| f(lua, args))?)?;
    }

    let preload: Table = lua.globals().get::<_, Table>("package")?.get("preload")?;
    let module = |t: Value| -> Result<Function> { lua.create_function(move |_, _: Args| Ok(t.clone())) };
    let tru = Value::Boolean(true);
    for n in ["strict", "declare", "string_utils", "fileOps", "utils", "myGlobals", "sandbox", "serializeTbl", "pairsByKeys", "capture"] {
        preload.set(n, module(tru.clone())?)?;
    }
    preload.set("i18n", module(Value::Function(i18n_f))?)?;
    preload.set("lmod_system_execute", module(g.get("lmod_system_execute")?)?)?;
    preload.set("Dbg", module(Value::Table(dbg_module(lua)?))?)?;
    preload.set("Cosmic", module(Value::Table(cosmic_module(lua)?))?)?;
    preload.set("Hook", module(Value::Table(hook_module(lua)?))?)?;
    preload.set("FrameStk", module(Value::Table(frame_stk_module(lua)?))?)?;
    preload.set("MName", module(Value::Table(mname_module(lua)?))?)?;
    let posix = posix_module(lua)?;
    preload.set("posix", module(Value::Table(posix.clone()))?)?;
    preload.set("posix.stdlib", module(Value::Table(posix))?)?;
    preload.set("lfs", module(Value::Table(lfs_module(lua)?))?)?;
    preload.set("Pkg", lua.create_function(|lua, _: Args| crate::pkg::lua_module(lua))?)?;
    preload.set("StandardPackage", lua.create_function(|lua, _: Args| crate::pkg::standard_package(lua).map(|_| true))?)?;
    crate::lua::site_api::install(lua)

}

/// `serializeTbl{name=, value=, indent=, tight=, fn=, ...}`.
fn serialize_tbl(lua: &Lua, a: Args) -> Result<Args> {
    use crate::tools::serialize_tbl::{serialize_tbl, serialize_tbl_to_file, Opts};
    let t = table_arg(&a).ok_or_else(|| lua_error("serializeTbl: table expected"))?;
    let value = to_lval(&t.get::<_, Value>("value")?).unwrap_or(LVal::Bool(false));
    let indent = match t.get::<_, Value>("indent")? {
        Value::Nil | Value::Boolean(false) => None,
        Value::String(s) => Some(s.to_str()?),
        _ => Some(String::new()),
    };
    let o = Opts {
        name: t.get::<_, Option<String>>("name")?,
        indent,
        tight: t.get::<_, Option<String>>("tight")?.as_deref() == Some("tight"),
        dsply_num_string: t.get::<_, Option<String>>("dsplyNum")?.as_deref() == Some("string"),
        keep_double_underscore: t.get::<_, Option<bool>>("keep_double_underscore")?.unwrap_or(false),
        ignore_keys: match t.get::<_, Value>("ignoreKeysT")? {
            Value::Table(k) => k.raw_pairs()?.into_iter().filter_map(|(k, _)| to_string_opt(&k)).collect(),
            _ => Default::default(),
        },
    };
    match t.get::<_, Option<String>>("fn")? {
        Some(path) => {
            serialize_tbl_to_file(&o, &value, &path).map_err(lua_error)?;
            none()
        }
        None => one(s(lua, &serialize_tbl(&o, &value))?),
    }
}

/// string.split / escape / trim / ... (tools/string_utils.lua).
fn install_string_utils(lua: &Lua) -> Result<()> {
    let string: Table = lua.globals().get("string")?;
    string.set("split", func(lua, |lua, a| {
        let str_ = arg_str(&a, 0).unwrap_or_default();
        let pat = arg_str(&a, 1).unwrap_or_else(|| "%s+".into());
        let parts = string_utils::split(&str_, &pat);
        let idx = RefCell::new(0usize);
        let it = lua.create_function(move |lua, _: Args| {
            let mut i = idx.borrow_mut();
            *i += 1;
            match parts.get(*i - 1) {
                Some(p) => one(s(lua, p)?),
                None => none(),
            }
        })?;
        one(Value::Function(it))
    })?)?;
    let one_str = |f: fn(&str) -> String| {
        func(lua, move |lua, a| match &a.first() {
            Some(Value::Nil) | None => none(),
            _ => one(s(lua, &f(&arg_str(&a, 0).unwrap_or_default()))?),
        })
    };
    string.set("escape", one_str(string_utils::escape)?)?;
    string.set("trim", one_str(string_utils::trim)?)?;
    string.set("caseIndependent", one_str(string_utils::case_independent)?)?;
    string.set("multiEscaped", one_str(string_utils::multi_escaped)?)?;
    string.set("doubleQuoteString", one_str(string_utils::double_quote_string)?)?;
    string.set("atSymbolEscaped", one_str(string_utils::at_symbol_escaped)?)?;
    string.set("fillWords", func(lua, |lua, a| {
        let w: f64 = match a.get(2) {
            Some(Value::Integer(i)) => *i as f64,
            Some(Value::Number(n)) => *n,
            _ => 80.0,
        };
        let r = string_utils::fill_words(&arg_str(&a, 0).unwrap_or_default(), &arg_str(&a, 1).unwrap_or_default(), w as usize);
        one(s(lua, &r)?)
    })?)?;
    Ok(())
}

/// Strings of a `dbg.print{...}` table: tables are dumped like l_rPrint.
fn dbg_parts(args: &Args) -> Vec<String> {
    let Some(t) = table_arg(args) else { return args.iter().filter_map(to_string_opt).collect() };
    let n = t.len().unwrap_or(0);
    (1..=n).map(|i| t.get::<_, Value>(i).ok().and_then(|v| to_string_opt(&v)).unwrap_or_else(|| "nil".into())).collect()
}

/// `require("Dbg")`: the module is also the dbg object (`Dbg:dbg()` returns it).
fn dbg_module(lua: &Lua) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("start", func(lua, |_, a| {
        dbg::start(&dbg_parts(&a).iter().map(String::as_str).collect::<Vec<_>>());
        none()
    })?)?;
    t.set("print", func(lua, |_, a| {
        dbg::print(&dbg_parts(&a).iter().map(String::as_str).collect::<Vec<_>>());
        none()
    })?)?;
    t.set("fini", func(lua, |_, a| {
        dbg::fini(&a.iter().rev().find_map(to_string_opt).unwrap_or_default());
        none()
    })?)?;
    t.set("active", func(lua, |_, _| one(Value::Boolean(dbg::active())))?)?;
    t.set("printT", func(lua, |_, a| {
        let strs: Vec<&Value> = a.iter().filter(|v| !matches!(v, Value::Table(_)) || a.len() == 1).collect();
        let name = strs.first().and_then(|v| to_string_opt(v)).unwrap_or_default();
        if let Some(v) = a.last().and_then(to_lval) {
            dbg::print_t(&name, &v);
        }
        none()
    })?)?;
    for n in ["printA", "print2D", "textA", "flush", "quiet"] {
        t.set(n, func(lua, |_, _| none())?)?;
    }
    t.set("warning", func(lua, |_, a| {
        dbg::warning(&str_args(&a).iter().map(String::as_str).collect::<Vec<_>>());
        none()
    })?)?;
    t.set("error", func(lua, |_, a| dbg::error(&str_args(&a).iter().map(String::as_str).collect::<Vec<_>>()))?)?;
    t.set("indent", func(lua, |lua, _| one(s(lua, &dbg::indent())?))?)?;
    let me = t.clone();
    t.set("dbg", lua.create_function(move |_, _: Args| Ok(me.clone()))?)?;
    Ok(t)
}

/// `require("Cosmic"):singleton()` with assign/value/get/default/changed.
fn cosmic_module(lua: &Lua) -> Result<Table> {
    let obj = lua.create_table()?;
    obj.set("assign", func(lua, |_, a| {
        let name = arg_str(&a, 1).unwrap_or_default();
        let v = a.get(2).and_then(to_lval).filter(|v| *v != LVal::Bool(false));
        cosmic::with(|c| c.assign(&name, v));
        none()
    })?)?;
    obj.set("value", func(lua, |lua, a| {
        let name = arg_str(&a, 1).unwrap_or_default();
        let v = cosmic::with(|c| c.entry(&name).map(cosmic::to_lval));
        match v {
            Some(v) => one(from_lval(lua, &v)?),
            None => Err(lua_error(format!("cosmic:value(): unknown name {name}"))),
        }
    })?)?;
    obj.set("get", func(lua, |lua, a| {
        let name = arg_str(&a, 1).unwrap_or_default();
        let v = cosmic::with(|c| c.entry(&name).filter(|e| e.value.is_some()).map(cosmic::to_lval));
        match v {
            Some(v) => one(from_lval(lua, &v)?),
            None => one(a.get(2).cloned().unwrap_or(Value::Nil)),
        }
    })?)?;
    obj.set("default", func(lua, |lua, a| {
        let name = arg_str(&a, 1).unwrap_or_default();
        match cosmic::with(|c| c.entry(&name).map(|e| e.default.clone())).flatten() {
            Some(v) => one(from_lval(lua, &v)?),
            None => one(Value::Boolean(false)),
        }
    })?)?;
    obj.set("changed", func(lua, |lua, a| one(s(lua, cosmic::with(|c| c.changed(&arg_str(&a, 1).unwrap_or_default())))?))?)?;
    let m = lua.create_table()?;
    let o = obj.clone();
    m.set("singleton", lua.create_function(move |_, _: Args| Ok(o.clone()))?)?;
    Ok(m)
}

/// `require("Hook")`: register / apply / exists.
fn hook_module(lua: &Lua) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("register", func(lua, |_, a| {
        let name = arg_str(&a, 0).unwrap_or_default();
        let Some(Value::Function(f)) = a.get(1).cloned() else { return Err(lua_error("hook.register: function expected")) };
        crate::hook::register(&name, crate::hook::HookFn::Lua(f), arg_str(&a, 2).as_deref());
        none()
    })?)?;
    t.set("apply", func(lua, |_, a| {
        let name = arg_str(&a, 0).unwrap_or_default();
        Ok(Variadic::from_iter(crate::hook::apply(&name, &a[1..])))
    })?)?;
    t.set("exists", func(lua, |_, a| one(Value::Boolean(crate::hook::exists(&arg_str(&a, 0).unwrap_or_default()))))?)?;
    Ok(t)
}

/// Lua handle for a FrameStk (`FrameStk:singleton()`).
struct LuaFrameStk(Rc<RefCell<FrameStk>>);

impl UserData for LuaFrameStk {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("sn", |_, me, _: Args| Ok(me.0.borrow().sn()));
        m.add_method("fullName", |_, me, _: Args| Ok(me.0.borrow().full_name()));
        m.add_method("userName", |_, me, _: Args| Ok(me.0.borrow().user_name()));
        m.add_method("version", |_, me, _: Args| Ok(me.0.borrow().version()));
        m.add_method("stackDepth", |_, me, _: Args| Ok(me.0.borrow().stack_depth()));
        m.add_method("fn", |_, me, _: Args| Ok(me.0.borrow().fn_()));
        m.add_method("count", |_, me, _: Args| Ok(me.0.borrow().count() as i64));
        m.add_method("atTop", |_, me, _: Args| Ok(me.0.borrow().at_top()));
        m.add_method("empty", |_, me, _: Args| Ok(me.0.borrow().empty()));
        m.add_method("mt", |lua, me, _: Args| {
            let mt = me.0.borrow().mt();
            lua.create_userdata(LuaMT(mt))
        });
    }
}

/// Lua handle for the module table (`frameStk:mt()`).
pub struct LuaMT(pub Rc<RefCell<crate::mt::MT>>);

impl UserData for LuaMT {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("status", |_, me, sn: String| Ok(me.0.borrow().status(&sn)));
        m.add_method("fullName", |_, me, sn: String| Ok(me.0.borrow().full_name(&sn)));
        m.add_method("userName", |_, me, sn: String| Ok(me.0.borrow().user_name(&sn)));
        m.add_method("exists", |_, me, (sn, full_name): (String, Option<String>)| Ok(me.0.borrow().exists(&sn, full_name.as_deref())));
        m.add_method("have", |_, me, (sn, status): (String, String)| Ok(me.0.borrow().have(&sn, &status)));
        m.add_method("haveProperty", |_, me, (sn, name, value): (String, String, String)| Ok(me.0.borrow().have_property(&sn, &name, &value).then_some(true)));
        m.add_method("version", |_, me, sn: String| Ok(me.0.borrow().version(&sn)));
        m.add_method("fn", |_, me, sn: String| Ok(me.0.borrow().fn_(&sn)));
        m.add_method("stackDepth", |_, me, sn: String| Ok(me.0.borrow().stack_depth(&sn)));
        m.add_method("empty", |_, me, _: Args| Ok(me.0.borrow().empty()));
        m.add_method("getfamily", |_, me, name: String| Ok(me.0.borrow().getfamily(&name)));
        // MT:list(kind, status): names, or entry tables for userName/fullName/fullName_Meta.
        m.add_method("list", |lua, me, (kind, status): (String, Option<String>)| {
            let r = me.0.borrow().list(&kind, status.as_deref().unwrap_or(""));
            let out = lua.create_table()?;
            match r {
                crate::mt::ListResult::Names(a) => {
                    for (i, n) in a.into_iter().enumerate() {
                        out.raw_set(i as i64 + 1, n)?;
                    }
                }
                crate::mt::ListResult::Entries(a) => {
                    for (i, e) in a.into_iter().enumerate() {
                        out.raw_set(i as i64 + 1, ltbl_to_table(lua, &e.to_ltbl())?)?;
                    }
                }
            }
            Ok(out)
        });
    }
}

fn frame_stk_module(lua: &Lua) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("singleton", lua.create_function(|lua, _: Args| lua.create_userdata(LuaFrameStk(FrameStk::singleton())))?)?;
    Ok(t)
}

/// Lua handle for an MName (`MName:new("mt", name)`, `t.mname` in hooks).
pub struct LuaMName(pub Rc<RefCell<MName>>);

impl UserData for LuaMName {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("sn", |_, me, _: Args| Ok(me.0.borrow_mut().sn()));
        m.add_method("version", |_, me, _: Args| Ok(me.0.borrow_mut().version()));
        m.add_method("fullName", |_, me, _: Args| Ok(me.0.borrow_mut().full_name()));
        m.add_method("userName", |_, me, _: Args| Ok(me.0.borrow().user_name()));
        m.add_method("defaultKind", |_, me, _: Args| Ok(me.0.borrow_mut().default_kind()));
        m.add_method("isVisible", |_, me, _: Args| Ok(me.0.borrow().is_visible()));
        // Lua MName.__fn starts as false: a name that is not found gives false, not nil.
        let fn_or_false = |lua: &Lua, f: Option<String>| -> Result<Value> {
            Ok(match f {
                Some(f) => Value::String(lua.create_string(crate::tools::bytes::encode(&f))?),
                None => Value::Boolean(false),
            })
        };
        m.add_method("fn", move |lua, me, _: Args| fn_or_false(lua, me.0.borrow_mut().fn_()));
        m.add_method("isloaded", |_, me, _: Args| Ok(me.0.borrow_mut().isloaded()));
        m.add_method("valid", move |lua, me, _: Args| fn_or_false(lua, me.0.borrow_mut().valid()));
        m.add_method("stackDepth", |_, me, _: Args| Ok(me.0.borrow_mut().stack_depth()));
    }
}

/// Wrap an MName for Lua (hook args).
pub fn mname_userdata(lua: &Lua, m: Rc<RefCell<MName>>) -> Result<AnyUserData> {
    lua.create_userdata(LuaMName(m))
}

fn mname_module(lua: &Lua) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("new", func(lua, |lua, a| {
        let s_type = arg_str(&a, 1).unwrap_or_default();
        let name = arg_str(&a, 2).unwrap_or_default();
        let m = MName::new(&s_type, &name, arg_str(&a, 3).as_deref(), None, None);
        one(Value::UserData(mname_userdata(lua, Rc::new(RefCell::new(m)))?))
    })?)?;
    Ok(t)
}

/// `posix.uname(fmt)`: %s %n %r %v %m.
fn uname(fmt: &str) -> String {
    let rd = |f: &str| std::fs::read_to_string(crate::tools::bytes::path(format!("/proc/sys/kernel/{f}"))).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut o = String::new();
    let mut it = fmt.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            o.push(c);
            continue;
        }
        match it.next() {
            Some('s') => o.push_str(&rd("ostype")),
            Some('n') => o.push_str(&rd("hostname")),
            Some('r') => o.push_str(&rd("osrelease")),
            Some('v') => o.push_str(&rd("version")),
            Some('m') => o.push_str(std::env::consts::ARCH),
            Some(x) => o.push(x),
            None => {}
        }
    }
    o
}

/// Minimal luaposix: getenv, setenv, uname, realpath, access.
fn posix_module(lua: &Lua) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("getenv", func(lua, |lua, a| match arg_str(&a, 0).and_then(|n| crate::tools::bytes::var(n).ok()) {
        Some(v) => one(s(lua, &v)?),
        None => none(),
    })?)?;
    t.set("setenv", func(lua, |_, a| {
        let name = arg_str(&a, 0).unwrap_or_default();
        crate::var::setenv_posix(&name, arg_str(&a, 1).as_deref());
        one(Value::Integer(0))
    })?)?;
    t.set("uname", func(lua, |lua, a| one(s(lua, &uname(&arg_str(&a, 0).unwrap_or_else(|| "%s %n %r %v %m".into())))?))?)?;
    let realpath: Value = lua.globals().get("realpath")?;
    t.set("realpath", realpath)?;
    t.set("access", func(lua, |_, a| {
        let ok = arg_str(&a, 0).is_some_and(|p| crate::tools::bytes::path(&p).exists());
        one(if ok { Value::Integer(0) } else { Value::Nil })
    })?)?;
    Ok(t)
}

/// Minimal LuaFileSystem: attributes, dir, currentdir, mkdir.
fn lfs_module(lua: &Lua) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("attributes", func(lua, |lua, a| {
        let Some(md) = arg_str(&a, 0).and_then(|p| std::fs::metadata(crate::tools::bytes::path(p)).ok()) else { return none() };
        use std::os::unix::fs::MetadataExt;
        let mode = if md.is_dir() { "directory" } else if md.is_file() { "file" } else { "other" };
        let at = lua.create_table()?;
        at.set("mode", mode)?;
        at.set("size", md.len() as i64)?;
        at.set("modification", md.mtime())?;
        at.set("access", md.atime())?;
        at.set("change", md.ctime())?;
        at.set("uid", md.uid() as i64)?;
        at.set("gid", md.gid() as i64)?;
        match arg_str(&a, 1) {
            Some(field) => one(at.get(field)?),
            None => one(Value::Table(at)),
        }
    })?)?;
    t.set("dir", func(lua, |lua, a| {
        let path = arg_str(&a, 0).unwrap_or_default();
        let mut names = vec![".".to_string(), "..".to_string()];
        match std::fs::read_dir(crate::tools::bytes::path(&path)) {
            Ok(rd) => names.extend(rd.filter_map(|e| e.ok()).map(|e| crate::tools::bytes::decode_os(&e.file_name()))),
            Err(e) => return Err(lua_error(format!("cannot open {path}: {e}"))),
        }
        let idx = RefCell::new(0usize);
        let it = lua.create_function(move |lua, _: Args| {
            let mut i = idx.borrow_mut();
            *i += 1;
            match names.get(*i - 1) {
                Some(n) => one(s(lua, n)?),
                None => none(),
            }
        })?;
        one(Value::Function(it))
    })?)?;
    t.set("currentdir", func(lua, |lua, _| one(s(lua, &std::env::current_dir().map(crate::tools::bytes::decode_os).unwrap_or_default())?))?)?;
    t.set("mkdir", func(lua, |_, a| one(Value::Boolean(arg_str(&a, 0).is_some_and(|p| std::fs::create_dir(crate::tools::bytes::path(p)).is_ok()))))?)?;
    t.set("_VERSION", "LuaFileSystem 1.8.0")?;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use crate::lua::sandbox::with_lua;

    #[test]
    fn shims_answer_like_lmod() {
        crate::my_globals::init_cosmic();
        with_lua(|lua| {
            let r: String = lua
                .load(
                    r#"
                    require("strict")
                    local dbg = require("Dbg"):dbg()
                    dbg.start{"x"}; dbg.fini("x")
                    local cosmic = require("Cosmic"):singleton()
                    cosmic:assign("LMOD_SITE_NAME", "XYZZY")
                    local a = {}
                    for p in ("a:b"):split(":") do a[#a+1] = p end
                    return table.concat(a, ",") .. "|" .. cosmic:value("LMOD_SITE_NAME") .. "|" ..
                           pathJoin("/a/", "b") .. "|" .. tostring(cosmic:value("LMOD_ANCIENT_TIME")) .. "|" ..
                           i18n("warnTitle") .. "|" .. serializeTbl{name="x", value={1,2}}
                    "#,
                )
                .eval()
                .unwrap();
            assert_eq!(r, "a,b|XYZZY|/a/b|86400|Lmod Warning: |x = {\n1, 2,\n}\n");
        });
    }
}
