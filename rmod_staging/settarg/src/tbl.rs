//! Lua-like data values plus private copies of the tools/ helpers settarg needs:
//! serializeTbl, BeautifulTbl, TermWidth and string.split("%s+").
//! (to be deduplicated with the main rmod crate at merge.)

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Table key. Derived Ord puts numbers before strings, like pairsByKeys.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum K {
    N(i64),
    S(String),
}

#[derive(Clone, Debug)]
pub enum V {
    B(bool),
    N(f64),
    S(String),
    T(BTreeMap<K, V>),
}

pub type Tbl = BTreeMap<K, V>;

impl V {
    /// tostring() for strings and numbers, None for anything else.
    pub fn str(&self) -> Option<String> {
        match self {
            V::S(s) => Some(s.clone()),
            V::N(n) => Some(num(*n)),
            _ => None,
        }
    }
    pub fn tbl(&self) -> Option<&Tbl> {
        match self {
            V::T(t) => Some(t),
            _ => None,
        }
    }
}

/// ipairs(t): values at 1, 2, ... until the first hole.
pub fn ipairs(t: &Tbl) -> Vec<&V> {
    (1..).map_while(|i| t.get(&K::N(i))).collect()
}

pub fn arr(items: impl IntoIterator<Item = String>) -> V {
    V::T(items.into_iter().enumerate().map(|(i, s)| (K::N(i as i64 + 1), V::S(s))).collect())
}

/// Lua 5.1 tostring(number).
/// shortcut: plain Rust float format for non-integers, not %.14g; upgrade if configs use fractions.
pub fn num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Convert a Lua value to V. Functions, userdata and nil give None.
pub fn from_lua(v: &omnilua::Value, depth: u32) -> Option<V> {
    use omnilua::Value as L;
    Some(match v {
        L::Boolean(b) => V::B(*b),
        L::Integer(i) => V::N(*i as f64),
        L::Number(n) => V::N(*n),
        L::String(s) => V::S(String::from_utf8_lossy(&s.as_bytes().ok()?).into_owned()),
        L::Table(t) if depth < 32 => {
            let mut m = Tbl::new();
            for (k, v) in t.raw_pairs().ok()? {
                let key = match from_lua(&k, depth + 1)? {
                    V::N(n) if n.fract() == 0.0 => K::N(n as i64),
                    V::N(n) => K::S(num(n)),
                    V::S(s) => K::S(s),
                    _ => continue,
                };
                if let Some(v) = from_lua(&v, depth + 1) {
                    m.insert(key, v);
                }
            }
            V::T(m)
        }
        _ => return None,
    })
}

/// Lua "%s" class.
pub fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// string.split(s, "%s+") from tools/string_utils.lua: keeps a leading and a trailing "".
pub fn split_ws(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_ws = false;
    for (i, c) in s.char_indices() {
        if is_ws(c) {
            if !in_ws {
                out.push(&s[start..i]);
                in_ws = true;
            }
        } else if in_ws {
            start = i;
            in_ws = false;
        }
    }
    out.push(if in_ws { "" } else { &s[start..] });
    out
}

/// tools/TermWidth.lua
pub fn term_width() -> usize {
    static W: OnceLock<usize> = OnceLock::new();
    *W.get_or_init(|| {
        let env_num = |k: &str| std::env::var(k).ok().and_then(|v| v.trim().parse::<f64>().ok());
        if let Some(w) = env_num("LMOD_TERM_WIDTH") {
            return w.max(0.0) as usize;
        }
        let w = env_num("COLUMNS").map(|c| c.max(0.0) as usize).unwrap_or_else(ask_system);
        w.max(30)
    })
}

fn ask_system() -> usize {
    let cap = |cmd: &str| {
        std::process::Command::new("sh")
            .args(["-c", cmd])
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    if let Some(s) = cap("stty size 2> /dev/null") {
        let n: Vec<usize> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if n.len() >= 2 {
            return n[1];
        }
    }
    if std::env::var_os("TERM").is_some() {
        if let Some(n) = cap("tput cols 2> /dev/null").and_then(|s| s.trim().parse().ok()) {
            return n;
        }
    }
    80
}

// ---------------------------------------------------------------- serializeTbl

const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while", "", " ",
];

fn wrap_name(indent: &str, name: &str) -> String {
    let odd = name.chars().any(|c| !(c.is_ascii_alphanumeric() || c == '_'))
        || KEYWORDS.contains(&name)
        || name.starts_with(|c: char| c.is_ascii_digit());
    if odd {
        format!("{indent}[\"{name}\"]")
    } else {
        format!("{indent}{name}")
    }
}

fn nsformat(v: &V) -> String {
    match v {
        V::S(s) => {
            let brackets = s.contains('[') || s.contains(']');
            if brackets || s.contains('\n') || s.contains('"') {
                let (l, r) = (if brackets { 1 } else { 0 }..9)
                    .map(|n| (format!("[{}[", "=".repeat(n)), format!("]{}]", "=".repeat(n))))
                    .find(|(l, r)| !s.contains(l.as_str()) && !s.contains(r.as_str()))
                    .unwrap_or(("[[".into(), "]]".into()));
                format!("{l}{s}{r}")
            } else {
                format!("\"{}\"", s.replace('\\', "\\\\"))
            }
        }
        V::B(b) => b.to_string(),
        V::N(n) => num(*n),
        V::T(_) => String::new(),
    }
}

fn helper(indent_idx: i32, name: Option<&K>, tt: &Tbl, a: &mut Vec<String>, level: u32) {
    let t: Vec<(&K, &V)> =
        tt.iter().filter(|(k, _)| !matches!(k, K::S(s) if s.starts_with("__"))).collect();
    let mut indent = " ".repeat(indent_idx.max(0) as usize);
    let close = if level == 0 { "}\n" } else { "},\n" };
    a.push(match name {
        Some(K::S(n)) => format!("{} = {{", wrap_name(&indent, n)),
        _ => format!("{indent}{{"),
    });
    if tt.is_empty() {
        a.push(close.into());
        return;
    }
    a.last_mut().unwrap().push('\n');
    let orig_indent = indent.clone();
    if indent_idx >= 0 {
        indent = " ".repeat(indent_idx as usize + 2);
    }
    let child_idx = if indent_idx >= 0 { indent_idx + 2 } else { indent_idx };

    let is_array = t.iter().all(|(k, v)| matches!(k, K::N(_)) && !matches!(v, V::T(_)));
    if is_array {
        let items = ipairs(tt);
        let tw = term_width();
        a.push(indent.clone());
        let mut w = indent.len();
        for v in items.iter().take(items.len().saturating_sub(1)) {
            a.push(nsformat(v));
            w += a.last().unwrap().len();
            a.push(", ".into());
            w += 2;
            if w > tw {
                let n = a.len();
                a.insert(n - 3, format!("\n{indent}"));
                w = a[a.len() - 2].len() + 2 + indent.len();
            }
        }
        if let Some(v) = items.last() {
            a.push(nsformat(v));
            a.push(",\n".into());
        }
    } else {
        for (k, v) in t {
            if let V::T(sub) = v {
                helper(child_idx, Some(k), sub, a, level + 1);
            } else {
                a.push(match k {
                    K::S(s) => format!("{} = ", wrap_name(&indent, s)),
                    K::N(_) => indent.clone(),
                });
                a.push(nsformat(v));
                a.push(",\n".into());
            }
        }
    }
    a.push(format!("{orig_indent}{close}"));
}

/// serializeTbl{name=name, value=value, indent=indent} (tight="normal").
pub fn serialize_tbl(name: &str, value: &V, indent: bool) -> String {
    let mut a = Vec::new();
    match value {
        V::T(t) => helper(if indent { 0 } else { -1 }, Some(&K::S(name.into())), t, &mut a, 0),
        v => a.push(format!("{} = {}\n", wrap_name("", name), nsformat(v))),
    }
    // s:gsub(", *}","}")
    let s = a.concat();
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find(',') {
        let after = rest[i + 1..].trim_start_matches(' ');
        out.push_str(&rest[..i]);
        if after.starts_with('}') {
            out.push('}');
            rest = &after[1..];
        } else {
            out.push(',');
            rest = &rest[i + 1..];
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------- BeautifulTbl

/// BeautifulTbl (left justified, gap 2). `column` > 0 turns on wrapping of the last column.
pub fn beautiful_tbl(rows: &[Vec<String>], column: usize) -> String {
    const GAP: usize = 2;
    let mut cnt: Vec<usize> = Vec::new();
    for r in rows.iter().filter(|r| r.len() > 1) {
        for (i, v) in r.iter().enumerate() {
            if cnt.len() <= i {
                cnt.push(0);
            }
            cnt[i] = cnt[i].max(v.len());
        }
    }
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.iter()
                .enumerate()
                .map(|(i, v)| if r.len() == 1 { v.clone() } else { format!("{v:<w$}", w = cnt[i] + GAP) })
                .collect()
        })
        .collect();

    let maxnc = cnt.len();
    let mut width = 0;
    let mut simple = true;
    if column > 0 && maxnc > 0 {
        width = cnt[..maxnc - 1].iter().map(|c| c + GAP).sum();
        simple = width + 20 > column || width + cnt[maxnc - 1] < column;
    }
    if simple {
        let lines: Vec<String> = cells
            .into_iter()
            .map(|mut r| {
                if let Some(l) = r.last_mut() {
                    *l = l.trim_end_matches(is_ws).to_string();
                }
                r.concat()
            })
            .collect();
        return lines.join("\n");
    }

    let column = column - 1;
    let gap = column - width;
    let fill = " ".repeat(width);
    let mut a = String::new();
    for t in &cells {
        let mut aa: Vec<String> = t[..t.len().min(maxnc - 1)].to_vec();
        let mut aaa: Vec<String> = Vec::new();
        if t.len() == maxnc {
            let mut icnt = width;
            for word in split_ws(t.last().unwrap()) {
                let mut wlen = word.len() + 1;
                if word.is_empty() {
                    wlen = 0;
                } else if icnt + wlen < column || wlen > gap {
                    aaa.push(format!("{word} "));
                } else {
                    if let Some(l) = aaa.last_mut() {
                        *l = l.trim_end_matches(is_ws).to_string();
                    }
                    aa.push(aaa.concat());
                    aa.push("\n".into());
                    a.push_str(&aa.concat());
                    aa = vec![fill.clone()];
                    aaa = vec![format!("{word} ")];
                    icnt = width;
                }
                icnt += wlen;
            }
        }
        if let Some(l) = aaa.last_mut() {
            *l = l.trim_end_matches(is_ws).to_string();
        }
        aa.push(aaa.concat());
        aa.push("\n".into());
        a.push_str(&aa.concat());
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_serialize() {
        assert_eq!(split_ws(" a  b "), vec!["", "a", "b", ""]);
        assert_eq!(split_ws(""), vec![""]);
        let mut t = Tbl::new();
        t.insert(K::S("x y".into()), V::B(true));
        t.insert(K::S("a".into()), arr(vec!["p".into(), "q[1]".into()]));
        t.insert(K::S("e".into()), V::T(Tbl::new()));
        assert_eq!(
            serialize_tbl("T", &V::T(t), true),
            "T = {\n  a = {\n    \"p\", [=[q[1]]=],\n  },\n  e = {},\n  [\"x y\"] = true,\n}\n"
        );
    }
}
