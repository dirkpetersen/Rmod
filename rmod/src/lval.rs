//! A plain Lua-like value tree, owned by Rust.
//!
//! Lmod keeps most data in Lua tables (moduleT, spiderT, dbT, the module
//! table, option tables). Rust code that must reproduce Lua behavior
//! byte for byte (serializeTbl, json, cache files, the `_ModuleTable_`
//! env var) uses `LVal`. Typed structs are preferred where the shape is
//! fixed; `LVal` is the interchange form at the Lua boundary.
//!
//! `LTbl` is a `BTreeMap`, so iteration order is the order of
//! tools/pairsByKeys.lua: booleans, then numbers, then strings (byte order,
//! which is what Lua `<` gives with LC_ALL=C).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LKey {
    Bool(bool),
    // shortcut: float keys are not supported (Lmod never uses them).
    Int(i64),
    Str(String),
}

pub type LTbl = BTreeMap<LKey, LVal>;

#[derive(Debug, Clone, PartialEq)]
pub enum LVal {
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Tbl(LTbl),
}

impl From<&str> for LKey {
    fn from(s: &str) -> Self {
        LKey::Str(s.to_string())
    }
}
impl From<String> for LKey {
    fn from(s: String) -> Self {
        LKey::Str(s)
    }
}
impl From<i64> for LKey {
    fn from(i: i64) -> Self {
        LKey::Int(i)
    }
}
impl From<&str> for LVal {
    fn from(s: &str) -> Self {
        LVal::Str(s.to_string())
    }
}
impl From<String> for LVal {
    fn from(s: String) -> Self {
        LVal::Str(s)
    }
}
impl From<bool> for LVal {
    fn from(b: bool) -> Self {
        LVal::Bool(b)
    }
}
impl From<i64> for LVal {
    fn from(i: i64) -> Self {
        LVal::Int(i)
    }
}
impl From<f64> for LVal {
    fn from(n: f64) -> Self {
        LVal::Num(n)
    }
}
impl From<LTbl> for LVal {
    fn from(t: LTbl) -> Self {
        LVal::Tbl(t)
    }
}

impl LVal {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            LVal::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_tbl(&self) -> Option<&LTbl> {
        match self {
            LVal::Tbl(t) => Some(t),
            _ => None,
        }
    }
    pub fn as_tbl_mut(&mut self) -> Option<&mut LTbl> {
        match self {
            LVal::Tbl(t) => Some(t),
            _ => None,
        }
    }
    /// Lua truthiness (there is no nil in an `LVal`).
    pub fn truthy(&self) -> bool {
        !matches!(self, LVal::Bool(false))
    }
    /// Lua `tostring` for non-table values.
    pub fn to_lua_string(&self) -> String {
        match self {
            LVal::Bool(b) => b.to_string(),
            LVal::Int(i) => i.to_string(),
            LVal::Num(n) => fmt_num(*n),
            LVal::Str(s) => s.clone(),
            LVal::Tbl(_) => "table".to_string(),
        }
    }
}

/// Lua `#t`: the border of the array part (keys 1..n all present).
pub fn tbl_len(t: &LTbl) -> usize {
    let mut n = 0;
    while t.contains_key(&LKey::Int(n as i64 + 1)) {
        n += 1;
    }
    n
}

/// Build an array-like `LTbl` from values (keys 1..n).
pub fn array<I: IntoIterator<Item = LVal>>(it: I) -> LTbl {
    it.into_iter()
        .enumerate()
        .map(|(i, v)| (LKey::Int(i as i64 + 1), v))
        .collect()
}

/// Lua 5.1 `tostring(number)`, which is C `printf("%.14g")`.
/// Lmod's gold files come from that format.
pub fn fmt_num(n: f64) -> String {
    if n.is_nan() {
        return if n.is_sign_negative() { "-nan" } else { "nan" }.into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "inf" } else { "-inf" }.into();
    }
    if n == n.trunc() && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    fmt_g(n, 14)
}

/// C `%.<prec>g` formatting.
pub fn fmt_g(n: f64, prec: usize) -> String {
    if n == 0.0 {
        return if n.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let p = prec.max(1);
    let e = format!("{:.*e}", p - 1, n);
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    if exp < -4 || exp >= p as i32 {
        let mant = strip_zeros(mant);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{mant}e{sign}{:02}", exp.abs())
    } else {
        let decimals = (p as i32 - 1 - exp).max(0) as usize;
        strip_zeros(&format!("{:.*}", decimals, n)).to_string()
    }
}

fn strip_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_format_matches_lua51() {
        assert_eq!(fmt_num(1.0), "1");
        assert_eq!(fmt_num(1.5), "1.5");
        assert_eq!(fmt_num(-100.0), "-100");
        assert_eq!(fmt_num(0.1), "0.1");
        assert_eq!(fmt_num(1e20), "1e+20");
        assert_eq!(fmt_num(1.0 / 3.0), "0.33333333333333");
        assert_eq!(fmt_num(1e-5), "1e-05");
        assert_eq!(fmt_g(123456.0, 3), "1.23e+05");
    }

    #[test]
    fn key_order_is_pairs_by_keys() {
        let mut t = LTbl::new();
        t.insert("b".into(), LVal::Int(1));
        t.insert(LKey::Int(2), LVal::Int(1));
        t.insert("a".into(), LVal::Int(1));
        t.insert(LKey::Bool(true), LVal::Int(1));
        let k: Vec<_> = t.keys().cloned().collect();
        assert_eq!(k, vec![LKey::Bool(true), LKey::Int(2), "a".into(), "b".into()]);
        assert_eq!(tbl_len(&t), 0);
    }
}
