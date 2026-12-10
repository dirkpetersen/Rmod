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
    let lua = crate::lua::host::new_lua();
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
        // dofile_not_supported() in modfuncs.lua
        lua.create_function(|_, _: Variadic<Value>| -> Result<()> {
            let mc = crate::main_control::mcp();
            mc.report(&crate::main_control::msg_tbl(&[("msg", "e_Dofile_not_supported".into())]));
            Ok(())
        })?,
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

extern "C" {
    fn dup(fd: i32) -> i32;
    fn dup2(oldfd: i32, newfd: i32) -> i32;
}

thread_local! {
    /// Saved stdout/stderr while turn_off_stdio is active.
    static SAVED_STDIO: std::cell::RefCell<Option<(std::fs::File, std::fs::File)>> = const { std::cell::RefCell::new(None) };
}

/// `turn_off_stdio()`: drop all writes to stdout and stderr (spider walks).
// Lua silences io.stdout/io.stderr:write; Rmod points fd 1 and 2 at /dev/null.
pub fn turn_off_stdio() {
    use std::io::Write;
    use std::os::fd::{AsRawFd, FromRawFd};
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    let Ok(null) = std::fs::OpenOptions::new().write(true).open("/dev/null") else { return };
    SAVED_STDIO.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_some() {
            return;
        }
        // SAFETY: plain fd syscalls; the dup'ed fds are owned by the Files.
        unsafe {
            let (o, e) = (dup(1), dup(2));
            if o < 0 || e < 0 {
                return;
            }
            dup2(null.as_raw_fd(), 1);
            dup2(null.as_raw_fd(), 2);
            *s = Some((std::fs::File::from_raw_fd(o), std::fs::File::from_raw_fd(e)));
        }
    });
}

/// `turn_on_stdio()`: undo turn_off_stdio.
pub fn turn_on_stdio() {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    SAVED_STDIO.with(|s| {
        if let Some((o, e)) = s.borrow_mut().take() {
            // SAFETY: restores the fds saved by turn_off_stdio.
            unsafe {
                dup2(o.as_raw_fd(), 1);
                dup2(e.as_raw_fd(), 2);
            }
        }
    });
}

/// `sandbox_run(code)`: run modulefile text in sandbox_env. `Err` is the
/// Lua error (pcall false). Binary chunks are refused like Lmod does.
pub fn sandbox_run(lua: &Lua, code: &[u8]) -> Result<Variadic<Value>> {
    if code.first() == Some(&27) {
        return Err(lua_error("binary bytecode prohibited"));
    }
    // Lua names a chunk loaded from a string after the string itself
    // ([string "first line..."]); omnilua's default name is "chunk".
    lua.load(guard_hash_lines(code)).set_name(code).set_environment(sandbox_env(lua)).eval()
}

/// omnilua's lexer skips any line that starts with '#' as a comment; PUC Lua
/// (load of a string) does not ("unexpected symbol near '#'"). Put a blank
/// before such a '#' in code, but never inside strings or comments, so line
/// numbers and string contents stay the same.
pub fn guard_hash_lines(code: &[u8]) -> Vec<u8> {
    // `]=*]` closer of a long bracket that starts at code[i] ('['), if any.
    fn long_open(code: &[u8], i: usize) -> Option<Vec<u8>> {
        let mut j = i + 1;
        while code.get(j) == Some(&b'=') {
            j += 1;
        }
        (code.get(j) == Some(&b'[')).then(|| {
            let mut close = vec![b']'];
            close.extend(std::iter::repeat_n(b'=', j - i - 1));
            close.push(b']');
            close
        })
    }
    let mut out = Vec::with_capacity(code.len() + 8);
    let mut i = 0;
    let n = code.len();
    while i < n {
        let c = code[i];
        if c == b'#' && i > 0 && matches!(code[i - 1], b'\n' | b'\r') {
            out.push(b' ');
        }
        // end of the token, string or comment that starts at i
        let end = if c == b'-' && code.get(i + 1) == Some(&b'-') {
            match (code.get(i + 2) == Some(&b'[')).then(|| long_open(code, i + 2)).flatten() {
                Some(close) => find(code, i + 2, &close).map_or(n, |k| k + close.len()),
                None => code[i..].iter().position(|&b| b == b'\n' || b == b'\r').map_or(n, |k| i + k),
            }
        } else if c == b'[' {
            match long_open(code, i) {
                Some(close) => find(code, i, &close).map_or(n, |k| k + close.len()),
                None => i + 1,
            }
        } else if c == b'"' || c == b'\'' {
            let mut k = i + 1;
            while k < n && code[k] != c && code[k] != b'\n' {
                k += if code[k] == b'\\' { 2 } else { 1 };
            }
            (k + 1).min(n)
        } else {
            i + 1
        };
        out.extend_from_slice(&code[i..end]);
        i = end;
    }
    out
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|k| from + k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_line_is_syntax_error() {
        with_lua(|lua| {
            let e = sandbox_run(lua, b"x = 1\n# bad comment\n").unwrap_err().to_string();
            assert!(e.contains("unexpected symbol near '#'"), "{e}");
        });
        let src = b"x = [[\n#keep]] -- c\n#t\ny = '#' --[==[\n#k]==]\n";
        assert_eq!(guard_hash_lines(src), b"x = [[\n#keep]] -- c\n #t\ny = '#' --[==[\n#k]==]\n");
    }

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
