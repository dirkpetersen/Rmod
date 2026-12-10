//! Port of src/mrc_sandbox.lua.

use crate::mrc_funcs::MRC_FUNCS;
use omnilua::{Lua, Result, Table, Value, Variadic};

const ENV_KEY: &str = "rmod.mrc_sandbox_env";

fn subset(lua: &Lua, lib: &str, names: &[&str]) -> Result<Table> {
    let src: Table = lua.globals().get(lib)?;
    let t = lua.create_table()?;
    for n in names {
        let v: Value = src.get(*n)?;
        t.set(*n, v)?;
    }
    Ok(t)
}

/// Build mrc_sandbox_env: crate::mrc_funcs::MRC_FUNCS plus loadfile,
/// require, myConfig, pathJoin, isDir, isFile and the os/io subsets.
/// Built once per VM and kept in the registry.
pub fn mrc_sandbox_env(lua: &Lua) -> Result<Table> {
    if let Ok(t) = lua.named_registry_value::<Table>(ENV_KEY) {
        return Ok(t);
    }
    let g = lua.globals();
    let env = lua.create_table()?;
    // myConfig, pathJoin, isDir, isFile: lua/shims.rs installs them as globals.
    for n in ["loadfile", "require", "myConfig", "pathJoin", "isDir", "isFile"] {
        let v: Value = g.get(n)?;
        env.set(n, v)?;
    }
    for (name, f) in MRC_FUNCS {
        let f = *f;
        let func = lua.create_function(move |lua, args: Variadic<Value>| f(lua, args))?;
        // mrc_funcs.lua defines them as globals too: a chunk run by loadfile() gets _G.
        g.set(*name, func.clone())?;
        env.set(*name, func)?;
    }
    env.set("os", subset(lua, "os", &["clock", "difftime", "time", "date", "getenv", "execute"])?)?;
    env.set("io", subset(lua, "io", &["stderr", "open", "close", "write"])?)?;
    lua.set_named_registry_value(ENV_KEY, env.clone())?;
    Ok(env)
}

/// mrc_sandbox_run(untrusted_code): Err(msg) on syntax or runtime error.
pub fn mrc_sandbox_run(code: &str) -> std::result::Result<(), String> {
    if code.as_bytes().first() == Some(&27) {
        return Err("binary bytecode prohibited".into());
    }
    crate::lua::sandbox::with_lua(|lua| {
        let env = mrc_sandbox_env(lua).map_err(|e| e.to_string())?;
        // Lua names a chunk loaded from a string after the string itself.
        lua.load(&*crate::tools::bytes::encode(code)).set_name(code).set_environment(env).exec().map_err(|e| e.to_string())
    })
}
