//! Port of tools/BeautifulTbl.lua.

use crate::tools::column_table::{blanks, length, lua_len, rstrip, LenFn};
use crate::tools::string_utils::split;

/// Ctor table of `BeautifulTbl:new{...}`.
#[derive(Debug, Clone, Default)]
pub struct BeautifulTblArgs {
    pub tbl: Vec<Vec<String>>,
    /// `justifyT`: one letter per column, concatenated like Lua (only "R"/"r" means right).
    pub justify_t: Vec<String>,
    /// `column`: wrap width (0 = no wrap).
    pub column: usize,
    pub wrapped: bool,
    /// `len = length`: measure without color codes.
    pub color_len: bool,
}

/// BeautifulTbl: aligned columns.
#[derive(Debug, Clone)]
pub struct BeautifulTbl {
    pub args: BeautifulTblArgs,
}

impl BeautifulTbl {
    /// BeautifulTbl:new(t)
    pub fn new(t: BeautifulTblArgs) -> BeautifulTbl {
        BeautifulTbl { args: t }
    }
    /// BeautifulTbl:build_tbl(); an empty table gives "" (Lua returns nil).
    pub fn build_tbl(&self) -> String {
        let a = &self.args;
        let len: LenFn = if a.color_len { length } else { lua_len };
        beautiful_tbl(&a.tbl, &a.justify_t.concat(), a.column as i64, a.wrapped, len).unwrap_or_default()
    }
}

/// `BeautifulTbl:new{tbl=rows, justify=justify, column=column, wrapped=wrapped, len=len}:build_tbl()`.
/// `justify` is the `justify` string or the concatenation of `justifyT` (only 'r'/'R' means right).
/// Returns None for an empty table, as the Lua code does.
pub fn beautiful_tbl(rows: &[Vec<String>], justify: &str, column: i64, wrapped: bool, len: LenFn) -> Option<String> {
    const GAP: i64 = 2;
    let mut colw: Vec<i64> = Vec::new();
    for r in rows.iter().filter(|r| r.len() > 1) {
        colw.resize(colw.len().max(r.len()), 0);
        for (c, v) in r.iter().enumerate() {
            colw[c] = colw[c].max(len(v) as i64);
        }
    }
    let maxnc = colw.len();
    let jb = justify.to_ascii_lowercase().into_bytes();
    let right: Vec<bool> = (0..maxnc).map(|c| jb.get(c) == Some(&b'r')).collect();
    let tbl: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.iter()
                .enumerate()
                .map(|(c, v)| {
                    if r.len() == 1 {
                        return v.clone();
                    }
                    let ns = colw[c] - len(v) as i64;
                    if right[c] {
                        format!("{}{}{}", blanks(ns), v, blanks(GAP))
                    } else {
                        format!("{}{}", v, blanks(ns + GAP))
                    }
                })
                .collect()
        })
        .collect();
    if tbl.is_empty() {
        return None;
    }
    let mut width = 0;
    let mut simple = true;
    if wrapped && column > 0 && maxnc > 0 {
        width = colw[..maxnc - 1].iter().map(|w| w + GAP).sum();
        simple = width > column - 20 || width + colw[maxnc - 1] < column;
    }
    if simple {
        let lines: Vec<String> = tbl
            .iter()
            .map(|t| {
                let n = t.len();
                let mut s: String = t[..n.saturating_sub(1)].concat();
                s += t.last().map_or("", |x| rstrip(x));
                s
            })
            .collect();
        return Some(lines.join("\n"));
    }

    // Wrap the last column so it fits in `column - 1` characters.
    let column = column - 1;
    let gap = column - width;
    let fill = blanks(width);
    let last_right = right.last() == Some(&true);
    let mut out = String::new();
    let flush = |out: &mut String, aa: &mut String, aaa: &mut Vec<String>| {
        if let Some(l) = aaa.last_mut() {
            *l = rstrip(l).to_string();
        }
        let line = aaa.concat();
        if last_right {
            *aa += &blanks(gap - len(&line) as i64);
        }
        *out += aa;
        *out += &line;
        *out += "\n";
    };
    for t in &tbl {
        let nc = t.len();
        let mut aa: String = t[..nc.min(maxnc - 1)].concat();
        let mut aaa: Vec<String> = Vec::new();
        if nc == maxnc {
            let mut icnt = width;
            for word in split(t.last().map_or("", String::as_str), "%s+") {
                let word = word.as_str();
                let mut wlen = len(word) as i64 + 1;
                if word.is_empty() {
                    wlen = 0;
                } else if icnt + wlen < column || wlen > gap {
                    aaa.push(format!("{word} "));
                } else {
                    flush(&mut out, &mut aa, &mut aaa);
                    aa = fill.clone();
                    aaa = vec![format!("{word} ")];
                    icnt = width;
                }
                icnt += wlen;
            }
        }
        flush(&mut out, &mut aa, &mut aaa);
    }
    Some(out)
}
