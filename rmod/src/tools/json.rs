//! Port of tools/json.lua (encode only; Lmod never decodes).
//! Object keys come out in sorted order; Lua uses `pairs` order, which is
//! not stable, so no gold file can depend on it.

use crate::lval::{fmt_num, LKey, LTbl, LVal};

fn encode_string(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '/' => o.push_str("\\/"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o
}

/// `isArray(t)`: all keys are positive integers -> (true, max index).
fn is_array(t: &LTbl) -> Option<i64> {
    let mut max = 0;
    for k in t.keys() {
        match k {
            LKey::Int(i) if *i >= 1 => max = max.max(*i),
            _ => return None,
        }
    }
    Some(max)
}

/// `json.encode(v)`.
pub fn encode(v: &LVal) -> String {
    match v {
        LVal::Str(s) => format!("\"{}\"", encode_string(s)),
        LVal::Bool(b) => b.to_string(),
        LVal::Int(i) => i.to_string(),
        LVal::Num(n) => fmt_num(*n),
        LVal::Tbl(t) => match is_array(t) {
            Some(max) => {
                let a: Vec<String> = (1..=max).map(|i| t.get(&LKey::Int(i)).map_or("null".into(), encode)).collect();
                format!("[{}]", a.join(","))
            }
            None => {
                let a: Vec<String> = t
                    .iter()
                    .map(|(k, v)| {
                        let k = match k {
                            LKey::Str(s) => s.clone(),
                            LKey::Int(i) => i.to_string(),
                            LKey::Bool(b) => b.to_string(),
                        };
                        format!("\"{}\":{}", encode_string(&k), encode(v))
                    })
                    .collect();
                format!("{{{}}}", a.join(","))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lval::array;

    #[test]
    fn encode_like_lua() {
        let mut t = LTbl::new();
        t.insert("a/b".into(), LVal::Tbl(array(["x\n".into(), LVal::Int(2)])));
        t.insert("e".into(), LVal::Tbl(LTbl::new()));
        assert_eq!(encode(&LVal::Tbl(t)), r#"{"a\/b":["x\n",2],"e":[]}"#);
    }
}
