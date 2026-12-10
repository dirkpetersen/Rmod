//! Port of tools/serializeTbl.lua: write a value as Lua source.

use crate::lval::{fmt_num, tbl_len, LKey, LTbl, LVal};
use crate::tools::lua_pattern::gsub;
use crate::tools::term_width::term_width;
use std::collections::BTreeSet;

/// Options of `serializeTbl{...}` (the value is passed separately).
/// `indent`: `None` = no indent (one value per line, no leading blanks),
/// `Some(s)` = indent; `s` of only blanks sets the start width.
#[derive(Debug, Clone, Default)]
pub struct Opts {
    pub name: Option<String>,
    pub indent: Option<String>,
    pub tight: bool,
    /// `tight = "tight"` (any other value means normal spacing).
    /// dsplyNum = "string": quote numbers.
    pub dsply_num_string: bool,
    pub keep_double_underscore: bool,
    pub ignore_keys: BTreeSet<String>,
}

const QUOTE_A: [(&str, &str); 9] = [
    ("[[", "]]"),
    ("[=[", "]=]"),
    ("[==[", "]==]"),
    ("[===[", "]===]"),
    ("[====[", "]====]"),
    ("[=====[", "]=====]"),
    ("[======[", "]======]"),
    ("[=======[", "]=======]"),
    ("[========[", "]========]"),
];

const KEYWORDS: [&str; 23] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil",
    "not", "or", "repeat", "return", "then", "true", "until", "while", "", " ",
];

struct K {
    equal: &'static str,
    nl: &'static str,
    comma: &'static str,
}

fn quote_value(value: &str, has_brackets: bool) -> (&'static str, &'static str) {
    let istart = if has_brackets { 1 } else { 0 };
    for (l, r) in &QUOTE_A[istart..] {
        if !(value.contains(l) || value.contains(r)) {
            return (l, r);
        }
    }
    QUOTE_A[0]
}

fn nsformat(v: &LVal, dsply_num_string: bool) -> String {
    match v {
        LVal::Str(s) => {
            let has_brackets = s.contains('[') || s.contains(']');
            if has_brackets || s.contains('\n') || s.contains('"') {
                let (l, r) = quote_value(s, has_brackets);
                format!("{l}{s}{r}")
            } else {
                format!("\"{}\"", s.replace('\\', "\\\\"))
            }
        }
        LVal::Bool(b) => b.to_string(),
        LVal::Int(_) | LVal::Num(_) => {
            let s = match v {
                LVal::Int(i) => i.to_string(),
                LVal::Num(n) => fmt_num(*n),
                _ => unreachable!(),
            };
            if dsply_num_string {
                format!("\"{s}\"")
            } else {
                s
            }
        }
        LVal::Tbl(_) => "table".into(),
    }
}

fn wrap_name(indent: &str, name: &str) -> String {
    let first_digit = name.bytes().next().is_some_and(|c| c.is_ascii_digit());
    if name.bytes().any(|c| !(c.is_ascii_alphanumeric() || c == b'_')) || KEYWORDS.contains(&name) || first_digit {
        format!("{indent}[\"{name}\"]")
    } else {
        format!("{indent}{name}")
    }
}

#[allow(clippy::too_many_arguments)]
fn helper(indent_idx: i64, name: Option<&LKey>, big_t: &LTbl, o: &Opts, k: &K, a: &mut Vec<String>, level: usize) {
    let t: LTbl = big_t
        .iter()
        .filter(|(key, _)| match key {
            LKey::Str(s) => !o.ignore_keys.contains(s) && (o.keep_double_underscore || !s.starts_with("__")),
            _ => true,
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let indent = if indent_idx > 0 { " ".repeat(indent_idx as usize) } else { String::new() };
    let s = match name {
        Some(LKey::Str(n)) => format!("{}{}{{", wrap_name(&indent, n), k.equal),
        _ => format!("{indent}{{"),
    };
    a.push(s);
    if big_t.is_empty() {
        a.push(if level == 0 { format!("}}{}", k.nl) } else { format!("}},{}", k.nl) });
        return;
    }
    let last = a.len() - 1;
    a[last].push_str(k.nl);

    let (indent_idx2, indent2) =
        if indent_idx >= 0 { (indent_idx + 2, " ".repeat(indent_idx as usize + 2)) } else { (indent_idx, indent.clone()) };

    let is_array = t.iter().all(|(key, v)| !matches!(v, LVal::Tbl(_)) && !matches!(key, LKey::Str(_)));

    if is_array {
        let twidth = term_width();
        let n = tbl_len(&t);
        let mut w = 0;
        a.push(indent2.clone());
        w += indent2.len();
        for i in 1..n {
            a.push(nsformat(&t[&LKey::Int(i as i64)], o.dsply_num_string));
            w += a[a.len() - 1].len();
            a.push(k.comma.into());
            w += k.comma.len();
            if w > twidth {
                let pos = a.len() - 3;
                a.insert(pos, format!("{}{}", k.nl, indent2));
                w = a[a.len() - 2].len() + 2 + indent2.len();
            }
        }
        if n > 0 {
            a.push(nsformat(&t[&LKey::Int(n as i64)], o.dsply_num_string));
            a.push(format!(",{}", k.nl));
        }
    } else {
        for (key, value) in &t {
            if let LVal::Tbl(sub) = value {
                helper(indent_idx2, Some(key), sub, o, k, a, level + 1);
            } else {
                a.push(match key {
                    LKey::Str(s) => format!("{}{}", wrap_name(&indent2, s), k.equal),
                    _ => indent2.clone(),
                });
                a.push(nsformat(value, o.dsply_num_string));
                a.push(format!(",{}", k.nl));
            }
        }
    }
    a.push(if level == 0 { format!("{indent}}}{}", k.nl) } else { format!("{indent}}},{}", k.nl) });
}

/// `serializeTbl{...}` returning the string.
pub fn serialize_tbl(o: &Opts, value: &LVal) -> String {
    let k = if o.tight { K { equal: "=", nl: "", comma: "," } } else { K { equal: " = ", nl: "\n", comma: ", " } };
    let indent_idx = match &o.indent {
        None => -1,
        Some(s) if !s.is_empty() && s.bytes().all(|c| c == b' ') => s.len() as i64,
        Some(_) => 0,
    };
    let mut a = Vec::new();
    match value {
        LVal::Tbl(t) => {
            let name = o.name.clone().map(LKey::Str);
            helper(indent_idx, name.as_ref(), t, o, &k, &mut a, 0);
        }
        v => {
            a.push(wrap_name("", o.name.as_deref().unwrap_or("")));
            a.push(k.equal.into());
            a.push(nsformat(v, o.dsply_num_string));
            a.push(k.nl.into());
        }
    }
    gsub(&a.concat(), ", *}", "}")
}

/// `serializeTbl{..., fn = path}`: write with the two header lines.
pub fn serialize_tbl_to_file(o: &Opts, value: &LVal, path: &str) -> std::io::Result<()> {
    let p = crate::tools::bytes::path(path);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let s = serialize_tbl(o, value);
    let date = crate::tools::file_ops::os_date();
    std::fs::write(p, crate::tools::bytes::encode(&format!("-- -*- lua -*-\n-- created: {date} --\n{s}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lval::array;

    fn sample() -> LVal {
        let mut inner = LTbl::new();
        inner.insert("fn".into(), "/a/b.lua".into());
        inner.insert("__x".into(), LVal::Int(1));
        inner.insert("propT".into(), LVal::Tbl(LTbl::new()));
        let mut t = LTbl::new();
        t.insert("mT".into(), LVal::Tbl(inner));
        t.insert("mpathA".into(), LVal::Tbl(array(["/x".into(), "/y".into()])));
        t.insert("version".into(), LVal::Int(3));
        t.insert("a-b".into(), "q\"s".into());
        t.insert("end".into(), LVal::Num(1.5));
        t.insert("b".into(), LVal::Bool(true));
        LVal::Tbl(t)
    }

    #[test]
    fn matches_lua_output() {
        // Expected strings come from tools/serializeTbl.lua run on the same table.
        let s = serialize_tbl(&Opts { name: Some("_ModuleTable_".into()), indent: Some(String::new()), ..Default::default() }, &sample());
        assert_eq!(
            s,
            "_ModuleTable_ = {\n  [\"a-b\"] = [[q\"s]],\n  b = true,\n  [\"end\"] = 1.5,\n  mT = {\n    fn = \"/a/b.lua\",\n    propT = {},\n  },\n  mpathA = {\n    \"/x\", \"/y\",\n  },\n  version = 3,\n}\n"
        );
        let s = serialize_tbl(&Opts { name: Some("_ModuleTable_".into()), tight: true, ..Default::default() }, &sample());
        assert_eq!(s, "_ModuleTable_={[\"a-b\"]=[[q\"s]],b=true,[\"end\"]=1.5,mT={fn=\"/a/b.lua\",propT={}},mpathA={\"/x\",\"/y\"},version=3}");
        let s = serialize_tbl(&Opts { name: Some("x".into()), ..Default::default() }, &"a\\b".into());
        assert_eq!(s, "x = \"a\\\\b\"\n");
    }

    #[test]
    fn long_array_wraps_like_lua() {
        crate::tools::bytes::set_var("LMOD_TERM_WIDTH", "80");
        let a = array((1..=7).map(|i| LVal::Str(format!("/some/long/path/{i}"))));
        let mut t = LTbl::new();
        t.insert("a".into(), LVal::Tbl(a));
        let s = serialize_tbl(&Opts { name: Some("w".into()), indent: Some(String::new()), ..Default::default() }, &LVal::Tbl(t));
        assert_eq!(
            s,
            "w = {\n  a = {\n    \"/some/long/path/1\", \"/some/long/path/2\", \"/some/long/path/3\"\n    , \"/some/long/path/4\", \"/some/long/path/5\", \"/some/long/path/6\", \"/some/long/path/7\",\n  },\n}\n"
        );
    }
}
