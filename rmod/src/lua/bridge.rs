//! omnilua <-> `LVal` conversion and small helpers for Lua-facing Rust
//! functions.

use crate::lval::{LKey, LTbl, LVal};
use omnilua::{Lua, LuaError, Result, Table, Value, Variadic};

/// Lua value -> `LVal`. `None` for nil, functions, userdata and threads
/// (a table entry with such a value is dropped, like serializeTbl does).
pub fn to_lval(v: &Value) -> Option<LVal> {
    Some(match v {
        Value::Boolean(b) => LVal::Bool(*b),
        Value::Integer(i) => LVal::Int(*i),
        Value::Number(n) => LVal::Num(*n),
        Value::String(s) => LVal::Str(crate::tools::bytes::decode(&s.as_bytes().ok()?)),
        Value::Table(t) => LVal::Tbl(table_to_ltbl(t)),
        _ => return None,
    })
}

pub fn table_to_ltbl(t: &Table) -> LTbl {
    let mut out = LTbl::new();
    for (k, v) in t.raw_pairs().unwrap_or_default() {
        let key = match k {
            Value::Boolean(b) => LKey::Bool(b),
            Value::Integer(i) => LKey::Int(i),
            Value::Number(n) if n == n.trunc() => LKey::Int(n as i64),
            Value::String(s) => LKey::Str(crate::tools::bytes::decode(&s.as_bytes().unwrap_or_default())),
            _ => continue,
        };
        if let Some(v) = to_lval(&v) {
            out.insert(key, v);
        }
    }
    out
}

/// `LVal` -> Lua value.
pub fn from_lval(lua: &Lua, v: &LVal) -> Result<Value> {
    Ok(match v {
        LVal::Bool(b) => Value::Boolean(*b),
        LVal::Int(i) => Value::Integer(*i),
        // Integral floats go back as integers: Lmod's output is from Lua 5.1,
        // where tostring(5.0) is "5"; Lua 5.4 would print "5.0".
        LVal::Num(n) if *n == n.trunc() && n.abs() < 1e15 => Value::Integer(*n as i64),
        LVal::Num(n) => Value::Number(*n),
        LVal::Str(s) => Value::String(lua.create_string(crate::tools::bytes::encode(s))?),
        LVal::Tbl(t) => Value::Table(ltbl_to_table(lua, t)?),
    })
}

pub fn ltbl_to_table(lua: &Lua, t: &LTbl) -> Result<Table> {
    let out = lua.create_table()?;
    for (k, v) in t {
        let v = from_lval(lua, v)?;
        match k {
            LKey::Bool(b) => out.raw_set(*b, v)?,
            LKey::Int(i) => out.raw_set(*i, v)?,
            LKey::Str(s) => out.raw_set(lua.create_string(crate::tools::bytes::encode(s))?, v)?,
        }
    }
    Ok(out)
}

/// Lua `tostring` for scalars; `None` for nil.
pub fn to_string_opt(v: &Value) -> Option<String> {
    match v {
        Value::Nil => None,
        Value::Boolean(b) => Some(b.to_string()),
        Value::Integer(i) => Some(i.to_string()),
        Value::Number(n) => Some(crate::lval::fmt_num(*n)),
        Value::String(s) => Some(crate::tools::bytes::decode(&s.as_bytes().ok()?)),
        _ => None,
    }
}

/// Argument `i` (0-based) of a variadic call.
pub fn arg(args: &Variadic<Value>, i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Nil)
}

/// String argument or nil.
pub fn arg_str(args: &Variadic<Value>, i: usize) -> Option<String> {
    to_string_opt(&arg(args, i))
}

/// A Lua runtime error with a message (Lua `error(msg)`).
pub fn lua_error(msg: impl std::fmt::Display) -> omnilua::Error {
    LuaError::runtime(format_args!("{msg}")).into()
}

/// Return values of a Lua-facing function.
pub fn ret(values: Vec<Value>) -> Result<Variadic<Value>> {
    Ok(Variadic::from_iter(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let lua = Lua::new();
        let v: Value = lua.load(r#"return {a = 1, b = {"x", "y"}, c = true, d = 1.5, f = print}"#).eval().unwrap();
        let l = to_lval(&v).unwrap();
        let t = l.as_tbl().unwrap();
        assert_eq!(t.get(&"a".into()), Some(&LVal::Int(1)));
        assert_eq!(t.get(&"d".into()), Some(&LVal::Num(1.5)));
        assert!(t.get(&"f".into()).is_none());
        let back = from_lval(&lua, &l).unwrap();
        lua.globals().set("T", back).unwrap();
        let s: String = lua.load("return T.b[2] .. tostring(T.c)").eval().unwrap();
        assert_eq!(s, "ytrue");
    }
}
