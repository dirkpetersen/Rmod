//! Port of src/sandbox.lua: the one Lua VM and the `sandbox_env` table that
//! modulefiles run in.
//!
//! Site Lua (SitePackage.lua, lmodrc, hooks) runs in the VM's globals, where
//! lua/shims.rs installed the Lmod-internal shims. Modulefiles run with
//! `sandbox_env` as their _ENV: a safe subset of the std libs plus the
//! modulefile functions of modfuncs.rs.

use crate::lua::bridge::lua_error;
use crate::modfuncs::MODFUNCS;
use omnilua::{Lua, Result, Table, Value, Variadic};

const ENV_KEY: &str = "rmod.sandbox_env";

thread_local! {
    static LUA: Lua = new_vm();
}

/// Run `f` with the process-wide Lua VM.
pub fn with_lua<R>(f: impl FnOnce(&Lua) -> R) -> R {
    LUA.with(f)
}

fn new_vm() -> Lua {
    let lua = Lua::new();
    crate::lua::shims::install(&lua).expect("install Lua shims");
    let env = build_sandbox_env(&lua).expect("build sandbox_env");
    lua.set_named_registry_value(ENV_KEY, env).expect("store sandbox_env");
    let reg = lua.create_function(|lua, t: Value| sandbox_registration(lua, t)).expect("sandbox_registration");
    lua.globals().set("sandbox_registration", reg).expect("sandbox_registration");
    lua
}

/// The `sandbox_env` table.
pub fn sandbox_env(lua: &Lua) -> Table {
    lua.named_registry_value(ENV_KEY).expect("sandbox_env")
}

/// Copy `names` from global table `lib` into a new table.
fn subset(lua: &Lua, lib: &str, names: &[&str]) -> Result<Table> {
    let src: Table = lua.globals().get(lib)?;
    let t = lua.create_table()?;
    for n in names {
        let v: Value = src.get(*n)?;
        t.set(*n, v)?;
    }
    Ok(t)
}

fn build_sandbox_env(lua: &Lua) -> Result<Table> {
    let g = lua.globals();
    let env = lua.create_table()?;
    for n in ["assert", "loadfile", "require", "ipairs", "next", "pairs", "pcall", "tonumber", "tostring", "type", "print", "_VERSION"] {
        let v: Value = g.get(n)?;
        env.set(n, v)?;
    }
    let load: Value = g.get("load")?;
    env.set("loadstring", load)?;
    let table: Table = g.get("table")?;
    let unpack: Value = table.get("unpack")?;
    env.set("unpack", unpack)?;
    env.set(
        "dofile",
        lua.create_function(|_, _: Variadic<Value>| -> Result<()> { Err(lua_error("dofile is not supported in modulefiles")) })?,
    )?;
    env.set(
        "string",
        subset(lua, "string", &[
            "byte", "char", "find", "format", "gmatch", "gsub", "len", "lower", "match", "rep", "reverse", "sub", "upper", "split", "escape",
        ])?,
    )?;
    let t = subset(lua, "table", &["insert", "remove", "sort", "concat", "unpack"])?;
    // sandbox.lua puts these math functions in `table` (an Lmod quirk).
    let math: Table = g.get("math")?;
    for n in ["sqrt", "tan", "tanh"] {
        let v: Value = math.get(n)?;
        t.set(n, v)?;
    }
    env.set("table", t)?;
    env.set("os", subset(lua, "os", &["clock", "difftime", "time", "date", "getenv", "execute", "exit"])?)?;
    env.set("io", subset(lua, "io", &["stderr", "open", "close", "write", "stdout", "popen"])?)?;
    env.set("package", subset(lua, "package", &["cpath", "loaded", "loadlib", "path", "preload"])?)?;
    env.set("math", subset(lua, "math", &["floor", "ceil", "min", "max"])?)?;

    for (name, f) in MODFUNCS {
        let f = *f;
        env.set(*name, lua.create_function(move |lua, args: Variadic<Value>| f(lua, args))?)?;
    }
    // Helpers that sandbox.lua takes from fileOps/utils/posix/lfs/Dbg: the
    // shims installed them as globals with the same names.
    for n in [
        "pathJoin", "isDir", "isFile", "mkdir_recursive", "dirname", "extname", "removeExt", "barefilename", "splitFileName",
        "realpath", "path_regularize", "isDefined", "isNotDefined",
    ] {
        let v: Value = g.get(n)?;
        env.set(n, v)?;
    }
    let realpath: Value = g.get("realpath")?;
    env.set("abspath", realpath)?;
    let dbg: Table = lua.load("return require('Dbg'):dbg()").eval()?;
    env.set("dbg", dbg)?;
    let lfs: Value = lua.load("return require('lfs')").eval()?;
    env.set("lfs", lfs)?;
    let posix: Value = lua.load("return require('posix')").eval()?;
    env.set("posix", posix)?;
    Ok(env)
}

/// `sandbox_registration(t)`: add site functions to sandbox_env.
pub fn sandbox_registration(lua: &Lua, t: Value) -> Result<()> {
    let Value::Table(t) = t else {
        let kind = match t {
            Value::Nil => "nil",
            Value::String(_) => "string",
            Value::Function(_) => "function",
            Value::Boolean(_) => "boolean",
            _ => "number",
        };
        let msg = crate::tools::i18n::i18n("e_missing_table", &crate::tools::i18n::msg_args(&[("kind", kind.into())]));
        return Err(lua_error(msg.unwrap_or_default()));
    };
    let env = sandbox_env(lua);
    for (k, v) in t.raw_pairs()? {
        env.set(k, v)?;
    }
    Ok(())
}

/// `sandbox_set_os_exit(func)`.
pub fn sandbox_set_os_exit(lua: &Lua, func: Value) -> Result<()> {
    let os: Table = sandbox_env(lua).get("os")?;
    os.set("exit", func)
}

/// `sandbox_run(code)`: run modulefile text in sandbox_env. `Err` is the
/// Lua error (pcall false). Binary chunks are refused like Lmod does.
pub fn sandbox_run(lua: &Lua, code: &[u8]) -> Result<Variadic<Value>> {
    if code.first() == Some(&27) {
        return Err(lua_error("binary bytecode prohibited"));
    }
    // Lua names a chunk loaded from a string after the string itself
    // ([string "first line..."]); omnilua's default name is "chunk".
    lua.load(code).set_name(code).set_environment(sandbox_env(lua)).eval()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_env_has_modfuncs_and_subset() {
        with_lua(|lua| {
            let v: Variadic<Value> = sandbox_run(lua, b"return type(setenv), type(os.remove), type(table.sqrt), ('a:b'):split(':')()").unwrap();
            let s: Vec<String> = v.iter().map(|x| crate::lua::bridge::to_string_opt(x).unwrap_or_default()).collect();
            assert_eq!(s, ["function", "nil", "function", "a"]);
            let r = sandbox_run(lua, b"error({msg='x'})");
            assert!(r.is_err());
            let e = sandbox_run(lua, b"local x = 1\nfoo()").unwrap_err().to_string();
            assert!(e.starts_with("[string \"local x = 1...\"]:2:"), "{e}");
            lua.load("sandbox_registration{ myfunc = function() return 42 end }").exec().unwrap();
            let v: Variadic<Value> = sandbox_run(lua, b"return myfunc()").unwrap();
            assert_eq!(crate::lua::bridge::to_string_opt(&v[0]).as_deref(), Some("42"));
        });
    }
}
